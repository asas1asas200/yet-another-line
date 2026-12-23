//! Fonts. The application asks Windows for fonts by name, and a Prefix has none of
//! Windows' own: ya-line names, in the Prefix's registry, the font that stands in for each Windows
//! font of Chinese, Japanese, Korean and Thai, and for Windows' emoji fonts, chosen from the fonts
//! Wine's processes see. Wine reads every font of the directories fontconfig names to it, whatever
//! fontconfig's rules reject, and it gives a Qt application no outline metrics for a bitmap-only
//! colour emoji font, on which the application crashes (Wine bug 53795). So ya-line's configuration
//! for Wine's processes (`<environment>/fonts.conf`) keeps the Host's rules and preferences but
//! names one directory only, `<environment>/wine-fonts/`: links to each font file of the Host's and
//! of the Environment's own folder that has no colour face and no face without outlines. For a
//! language no font covers, and for emoji, ya-line offers an open-licence font to download into the
//! Environment. One colour font is shown to Wine as well, the colour emoji font ya-line offers, and
//! only on a Runtime that draws colour glyphs as Windows does (the `colour-emoji` capability).
//! See `docs/fonts.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::codes;
use crate::environment::Environment;
use crate::out::{Failure, Out};
use crate::paths::Paths;
use crate::records::Record;

/// A language the application shows text in, with the Windows fonts it asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Its tag, as fontconfig names it.
    pub id: &'static str,
    /// Its name in English.
    pub name: &'static str,
    /// Windows' sans-serif fonts for it, those of its user interface first.
    pub sans: &'static [&'static str],
    /// Windows' serif fonts for it.
    pub serif: &'static [&'static str],
    /// The font ya-line offers to download when no font covers it: an [`Offer`]'s identifier.
    pub offer: &'static str,
}

/// The languages ya-line sees to, with Windows' fonts for each.
pub const LANGUAGES: &[Language] = &[
    Language {
        id: "zh-tw",
        name: "Chinese (Traditional)",
        sans: &["Microsoft JhengHei UI", "Microsoft JhengHei"],
        serif: &["PMingLiU", "MingLiU"],
        offer: "noto-sans-cjk",
    },
    Language {
        id: "zh-cn",
        name: "Chinese (Simplified)",
        sans: &[
            "Microsoft YaHei UI",
            "Microsoft YaHei",
            "SimHei",
            "DengXian",
        ],
        serif: &["SimSun", "NSimSun"],
        offer: "noto-sans-cjk",
    },
    Language {
        id: "ja",
        name: "Japanese",
        sans: &[
            "Yu Gothic UI",
            "Yu Gothic",
            "Meiryo UI",
            "Meiryo",
            "MS UI Gothic",
            "MS Gothic",
            "MS PGothic",
        ],
        serif: &["Yu Mincho", "MS Mincho", "MS PMincho"],
        offer: "noto-sans-cjk",
    },
    Language {
        id: "ko",
        name: "Korean",
        sans: &["Malgun Gothic", "Gulim", "GulimChe", "Dotum", "DotumChe"],
        serif: &["Batang", "BatangChe", "Gungsuh"],
        offer: "noto-sans-cjk",
    },
    Language {
        id: "th",
        name: "Thai",
        sans: &["Leelawadee UI", "Leelawadee", "Cordia New", "Browallia New"],
        serif: &["Angsana New"],
        offer: "noto-sans-thai",
    },
];

/// The language with this tag.
pub fn language(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.id == id)
}

/// Windows' emoji font. The colour emoji font stands in for it when Wine is shown one, else the
/// monochrome emoji font.
pub const EMOJI_FONT: &str = "Segoe UI Emoji";

/// Windows' symbol font, the font Qt tries after [`EMOJI_FONT`] for a character that one lacks:
/// the monochrome emoji font stands in for it, so that an emoji the colour font lacks shows in one
/// colour rather than as a box; the colour one when there is no monochrome one.
pub const SYMBOL_FONT: &str = "Segoe UI Symbol";

/// Windows' emoji and symbol fonts.
pub const EMOJI_FONTS: &[&str] = &[EMOJI_FONT, SYMBOL_FONT];

/// What emoji are called beside the languages: in `ya-line fonts`, and among what an offer covers.
pub const EMOJI: &str = "emoji";

/// The font ya-line offers for emoji when no monochrome emoji font is seen: a monochrome one, which
/// the application draws under any Wine (`docs/fonts.md`).
pub const EMOJI_OFFER: &str = "noto-emoji";

/// What the colour emoji font is called beside the languages, in `ya-line fonts`.
pub const COLOUR_EMOJI: &str = "emoji-colour";

/// The colour emoji font ya-line offers, for a Runtime that draws colour glyphs.
pub const COLOUR_EMOJI_OFFER: &str = "twemoji";

/// Windows' fonts for the Latin text of user interfaces: the Segoe UI family, which Wine has none
/// of. For a face it lacks, Wine takes the first it has of Arial, Liberation Sans and Bitstream Vera
/// Sans, and only without them the family fontconfig prefers; at the sizes of a user interface those
/// set the application's Latin text far tighter or far wider than Segoe UI.
pub const LATIN_UI_FONTS: &[&str] = &[
    "Segoe UI",
    "Segoe UI Semibold",
    "Segoe UI Semilight",
    "Segoe UI Light",
    "Segoe UI Black",
    "Segoe UI Variable",
];

/// The families that may replace [`LATIN_UI_FONTS`], best first: each set the application's
/// Latin text evenly where Wine's own choices did not, seen with the application itself. A family
/// joins only after such a comparison; without one of them Wine's own choice stands.
pub const LATIN_UI_REPLACEMENTS: &[&str] = &["Noto Sans"];

/// The language a replacement for [`LATIN_UI_FONTS`] must cover.
const LATIN_UI_LANGUAGE: &str = "en";

/// The code points a font needs to count as an emoji font: a face, a hand, a party popper, a
/// fire and a heart, from four blocks. A text font with a few emoticons has not all of them.
pub const EMOJI_CODE_POINTS: [u32; 5] = [0x1F600, 0x1F44D, 0x1F389, 0x1F525, 0x2764];

/// An open-licence font ya-line offers to download into the Environment, pinned by address and
/// checksum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    /// Its identifier, in records and commands.
    pub id: &'static str,
    /// The font's name.
    pub name: &'static str,
    /// Where it is downloaded from: a file at a fixed commit.
    pub url: &'static str,
    /// Its SHA-256, lowercase hexadecimal.
    pub sha256: &'static str,
    /// Its size in bytes.
    pub size: u64,
    /// The name of its licence.
    pub licence: &'static str,
    /// Where the licence can be read.
    pub licence_url: &'static str,
    /// Whether it is an emoji font.
    pub emoji: bool,
    /// Whether it is a colour font (COLR version 0 with outlines), which only a Runtime with the
    /// `colour-emoji` capability draws.
    pub colour: bool,
    /// The file ya-line keeps when it is not the one downloaded: what [`crate::colr`] makes of it,
    /// pinned as the download is.
    pub kept: Option<Kept>,
    /// The attribution its licence asks for, with what ya-line changed: shown wherever the font is
    /// named for the user, and by `ya-line about`.
    pub attribution: Option<&'static str>,
}

/// The file ya-line keeps of an [`Offer`] it processes after the download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    /// Its SHA-256, lowercase hexadecimal.
    pub sha256: &'static str,
    /// Its size in bytes.
    pub size: u64,
}

impl Offer {
    /// Its file in the Environment's font folder: its identifier with its address's extension.
    pub fn file_name(&self) -> String {
        let extension = self.url.rsplit_once('.').map_or("ttf", |(_, e)| e);
        format!("{}.{extension}", self.id)
    }

    /// The languages it covers, of [`LANGUAGES`].
    pub fn languages(&self) -> impl Iterator<Item = &'static Language> + '_ {
        LANGUAGES.iter().filter(move |l| l.offer == self.id)
    }

    /// What it covers, as `ya-line fonts` names it: the tags of its languages, [`EMOJI`] for the
    /// monochrome emoji font, and [`COLOUR_EMOJI`] for the colour one.
    pub fn covers(&self) -> impl Iterator<Item = &'static str> + '_ {
        let emoji = match (self.emoji, self.colour) {
            (true, false) => Some(EMOJI),
            (true, true) => Some(COLOUR_EMOJI),
            (false, _) => None,
        };
        self.languages().map(|l| l.id).chain(emoji)
    }

    /// The size of the file ya-line keeps of it.
    pub fn kept_size(&self) -> u64 {
        self.kept.map_or(self.size, |kept| kept.size)
    }
}

/// The fonts ya-line offers.
pub const OFFERS: &[Offer] = &[
    Offer {
        id: "noto-sans-cjk",
        name: "Noto Sans CJK",
        url: "https://raw.githubusercontent.com/notofonts/noto-cjk/523d033d6cb47f4a80c58a35753646f5c3608a78/Sans/OTC/NotoSansCJK-Regular.ttc",
        sha256: "b76b0433203017ca80401b2ee0dd69350349871c4b19d504c34dbdd80541690a",
        size: 19_484_784,
        licence: "SIL Open Font License 1.1",
        licence_url: "https://openfontlicense.org/open-font-license-official-text/",
        emoji: false,
        colour: false,
        kept: None,
        attribution: None,
    },
    Offer {
        id: "noto-sans-thai",
        name: "Noto Sans Thai",
        url: "https://raw.githubusercontent.com/notofonts/notofonts.github.io/0e03236297f1d4827976821753e93efc2bce365a/fonts/NotoSansThai/hinted/ttf/NotoSansThai-Regular.ttf",
        sha256: "61cf814eec46b294d6ea4401ac295d0cecd5207bd2331dcc5a15e7301d30ee44",
        size: 37_780,
        licence: "SIL Open Font License 1.1",
        licence_url: "https://openfontlicense.org/open-font-license-official-text/",
        emoji: false,
        colour: false,
        kept: None,
        attribution: None,
    },
    // Monochrome, with outlines: what any Runtime draws, and what an emoji the colour font lacks
    // shows in (`docs/fonts.md`).
    Offer {
        id: EMOJI_OFFER,
        name: "Noto Emoji",
        url: "https://raw.githubusercontent.com/google/fonts/b979dba422e445492b0eb9951ac52ee0b4d648c3/ofl/notoemoji/NotoEmoji%5Bwght%5D.ttf",
        sha256: "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551",
        size: 1_982_596,
        licence: "SIL Open Font License 1.1",
        licence_url: "https://openfontlicense.org/open-font-license-official-text/",
        emoji: true,
        colour: false,
        kept: None,
        attribution: None,
    },
    // In colour: COLR version 0, the only colour format Wine 11.21 draws for the application, whose
    // empty base glyphs ya-line outlines after the download (`crate::colr`). Another
    // COLR font with TrueType outlines takes this entry's place by its data alone.
    Offer {
        id: COLOUR_EMOJI_OFFER,
        name: "Twemoji Mozilla",
        url: "https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf",
        sha256: "6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e",
        size: 1_474_284,
        licence: "CC BY 4.0 and Apache License 2.0",
        licence_url: "https://creativecommons.org/licenses/by/4.0/",
        emoji: true,
        colour: true,
        kept: Some(Kept {
            sha256: "3778f4cec2088cc8c40819269975deec653d198f547aca3251c3b4abda5638f4",
            size: 1_783_512,
        }),
        attribution: Some(
            "Twemoji Mozilla 0.7.0. Emoji art from Twemoji (https://twitter.github.io/twemoji/), \
             copyright Twitter, Inc and other contributors, under CC BY 4.0 \
             (https://creativecommons.org/licenses/by/4.0/); the font's code copyright Mozilla \
             Foundation, under the Apache License 2.0. Changed by ya-line: each emoji's base glyph is \
             given an outline made of its colour layers.",
        ),
    },
];

/// The offer with this identifier.
pub fn offer(id: &str) -> Option<&'static Offer> {
    OFFERS.iter().find(|o| o.id == id)
}

/// The setting that has Provisioning download, while it makes an Environment ready for the first
/// time, each font ya-line offers for what no font covers (`docs/fonts.md`).
pub const DOWNLOAD_SETTING: &str = "fonts.download";

/// The lock a font's download holds, in the download cache.
const LOCK: &str = ".fonts.lock";

/// The offers for what no font among those `seen` covers, each once, in the order of [`OFFERS`]:
/// an offer is needed when a language it covers has no font, when emoji have no font in one colour,
/// and, with `colour`, the selected Runtime drawing colour emoji, when they have none in colour.
pub fn needed(seen: &Seen, colour: bool) -> Vec<&'static Offer> {
    OFFERS
        .iter()
        .filter(|offer| {
            offer.covers().any(|what| match what {
                EMOJI => seen.monochrome_emoji().is_none(),
                COLOUR_EMOJI => colour && seen.colour_emoji().is_none(),
                language => !seen.covered(language),
            })
        })
        .collect()
}

/// The Environment's font folder, in the Environment's directory `environment_dir`: the fonts
/// ya-line downloaded, and nothing else, as fontconfig takes every file in it for a font.
pub fn folder(environment_dir: &Path) -> PathBuf {
    environment_dir.join("fonts")
}

/// The font configuration of Wine's processes, in the Environment's directory `environment_dir`.
pub fn scope_file(environment_dir: &Path) -> PathBuf {
    environment_dir.join("fonts.conf")
}

/// The directory of links to every font Wine's processes are shown, in the Environment's directory
/// `environment_dir`: a folder for each directory the fonts are in.
pub fn wine_fonts(environment_dir: &Path) -> PathBuf {
    environment_dir.join("wine-fonts")
}

/// The font configuration Wine's processes in the Prefix `prefix` get, `FONTCONFIG_FILE`, once
/// Provisioning has written it; before, they see the fonts the Host's programs see. A Prefix lies
/// in its Environment's directory, so does a Prefix still being made.
pub fn scope_for(prefix: &Path) -> Option<PathBuf> {
    let file = scope_file(prefix.parent()?);
    file.is_file().then_some(file)
}

/// fontconfig's own configuration file, which it reads when `FONTCONFIG_FILE` names none.
const DEFAULT_CONFIGURATION: &str = "/etc/fonts/fonts.conf";

/// The Host's font configuration, which ya-line's includes: the file `FONTCONFIG_FILE` names in the
/// launch environment, `lookup`, when it names one, else fontconfig's default.
pub fn host_configuration(lookup: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    match lookup("FONTCONFIG_FILE").filter(|v| !v.is_empty()) {
        Some(file) => {
            let file = PathBuf::from(file);
            if file.is_absolute() {
                file
            } else {
                // fontconfig looks for a relative name in each directory of FONTCONFIG_PATH, a
                // list, else in its own configuration directory.
                let dirs: Vec<PathBuf> = lookup("FONTCONFIG_PATH")
                    .map(|v| std::env::split_paths(&v).collect())
                    .unwrap_or_default();
                dirs.iter()
                    .map(|dir| dir.join(&file))
                    .find(|candidate| candidate.is_file())
                    .unwrap_or_else(|| Path::new("/etc/fonts").join(&file))
            }
        }
        None => PathBuf::from(DEFAULT_CONFIGURATION),
    }
}

fn xml_escaped(path: &Path) -> String {
    path.to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The rules every font configuration of ya-line's carries: the faces of the downloaded Noto Sans
/// CJK collection for their regions, when it is there (the collection holds every region's face,
/// and each covers every CJK language alike, so these rules give each language its own region's
/// face, as distributions' packages of it do), and no colour font and no font without outlines but
/// the files `accepted` names: the colour emoji font, on a Runtime that draws it.
fn rules(regional_cjk: bool, accepted: &BTreeSet<PathBuf>) -> String {
    let regional = if regional_cjk {
        REGIONAL_FACES
            .iter()
            .map(|(language, family)| {
                format!(
                    "  <match target=\"pattern\">\n    <test name=\"lang\" compare=\"contains\"><string>{language}</string></test>\n    <test name=\"family\"><string>sans-serif</string></test>\n    <edit name=\"family\" mode=\"prepend\"><string>{family}</string></edit>\n  </match>\n"
                )
            })
            .collect::<String>()
    } else {
        String::new()
    };
    // A pattern on the file, not a glob: fontconfig accepts a file by its name first and then
    // still rejects the font by its properties unless an accepting pattern matches it, so a glob
    // would not keep the colour rule below from rejecting it.
    let accept = if accepted.is_empty() {
        String::new()
    } else {
        let patterns: String = accepted
            .iter()
            .map(|file| {
                format!(
                    "      <pattern><patelt name=\"file\"><string>{}</string></patelt></pattern>\n",
                    xml_escaped(file)
                )
            })
            .collect();
        format!("    <acceptfont>\n{patterns}    </acceptfont>\n")
    };
    format!(
        r#"{regional}  <selectfont>
{accept}    <rejectfont>
      <pattern><patelt name="color"><bool>true</bool></patelt></pattern>
      <pattern><patelt name="outline"><bool>false</bool></patelt></pattern>
    </rejectfont>
  </selectfont>
"#
    )
}

/// The colour fonts Wine's processes of the Environment whose directory is `environment_dir` may
/// be shown, in its font folder: each colour offer that is downloaded whole, when `colour` says the
/// Runtime draws colour emoji; none otherwise.
fn accepted_files(environment_dir: &Path, colour: bool) -> BTreeSet<PathBuf> {
    if !colour {
        return BTreeSet::new();
    }
    let folder = folder(environment_dir);
    OFFERS
        .iter()
        .filter(|offer| offer.colour && is_downloaded(&folder, offer))
        .map(|offer| folder.join(offer.file_name()))
        .collect()
}

/// The links in the directory of links to the fonts Wine is shown that lead to `accepted`'s files.
fn accepted_links(environment_dir: &Path, accepted: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let links = wine_fonts(environment_dir);
    accepted
        .iter()
        .filter_map(|file| {
            let meta = std::fs::metadata(file).ok()?;
            Some(links.join(link_path(file, meta.len(), modified_of(&meta))))
        })
        .collect()
}

/// The font configuration of Wine's processes: fontconfig's cache kept in the Environment, the
/// Host's configuration for its rules and preferences, but none of its directories
/// (`<reset-dirs/>`), and in their place the directory of links to the fonts Wine is shown. Wine
/// reads the fonts of that directory itself.
pub fn scope_text(
    host: &Path,
    environment_dir: &Path,
    regional_cjk: bool,
    accepted: &BTreeSet<PathBuf>,
) -> String {
    format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<!-- ya-line's font configuration for Wine's processes (docs/fonts.md): Provisioning writes it. -->
<fontconfig>
  <cachedir>{cache}</cachedir>
  <include ignore_missing="yes">{host}</include>
  <reset-dirs/>
  <dir>{links}</dir>
{rules}</fontconfig>
"#,
        cache = xml_escaped(&environment_dir.join("fontconfig-cache")),
        host = xml_escaped(host),
        links = xml_escaped(&wine_fonts(environment_dir)),
        rules = rules(regional_cjk, accepted),
    )
}

/// The font configuration ya-line asks fontconfig with, to find the fonts Wine's processes are to
/// be shown and how fontconfig ranks them: the Host's configuration with its directories, the
/// Environment's font folder, and the same rules.
pub fn query_text(
    host: &Path,
    environment_dir: &Path,
    regional_cjk: bool,
    accepted: &BTreeSet<PathBuf>,
) -> String {
    format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <cachedir>{cache}</cachedir>
  <include ignore_missing="yes">{host}</include>
  <dir>{folder}</dir>
{rules}</fontconfig>
"#,
        cache = xml_escaped(&environment_dir.join("fontconfig-cache")),
        host = xml_escaped(host),
        folder = xml_escaped(&folder(environment_dir)),
        rules = rules(regional_cjk, accepted),
    )
}

/// The faces of the downloaded Noto Sans CJK collection for each CJK language ya-line sees to.
const REGIONAL_FACES: [(&str, &str); 4] = [
    ("zh-tw", "Noto Sans CJK TC"),
    ("zh-cn", "Noto Sans CJK SC"),
    ("ja", "Noto Sans CJK JP"),
    ("ko", "Noto Sans CJK KR"),
];

/// The font configuration Provisioning writes for Wine's processes of the Environment whose
/// directory is `environment_dir`, by the launch environment as it is now; `colour` says whether
/// the Runtime they run with draws colour emoji ([`colour_allowed`]).
pub fn configuration(environment_dir: &Path, colour: bool) -> String {
    let (host, regional_cjk) = configuration_inputs(environment_dir);
    let accepted = accepted_links(environment_dir, &accepted_files(environment_dir, colour));
    scope_text(&host, environment_dir, regional_cjk, &accepted)
}

/// The font configuration ya-line asks fontconfig with for the Environment whose directory is
/// `environment_dir`: see [`query_text`].
pub fn query_configuration(environment_dir: &Path, colour: bool) -> String {
    let (host, regional_cjk) = configuration_inputs(environment_dir);
    query_text(
        &host,
        environment_dir,
        regional_cjk,
        &accepted_files(environment_dir, colour),
    )
}

/// Whether Wine's processes that run with `runtime` may be shown the colour emoji font: the
/// Runtime has the `colour-emoji` capability (`docs/runtime.md`). A Wine without it draws nothing of
/// such a font in the application.
pub fn colour_allowed(paths: &Paths, runtime: &crate::runtime::Runtime) -> bool {
    crate::runtime::capabilities(paths, runtime)
        .is_some_and(|c| c.contains(&crate::runtime::manifest::Capability::ColourEmoji))
}

/// The Host's font configuration, by the launch environment as it is now, and whether the
/// downloaded Noto Sans CJK collection is in the Environment.
fn configuration_inputs(environment_dir: &Path) -> (PathBuf, bool) {
    let launch = crate::childenv::launch_environment();
    let mut host = host_configuration(|name| {
        launch
            .iter()
            .find(|(n, _)| n.as_os_str() == name)
            .map(|(_, v)| v.clone())
    });
    // ya-line started from a program that has ya-line's configuration already, such as a Wine
    // process: the configuration would include itself.
    if host == scope_file(environment_dir) {
        host = PathBuf::from(DEFAULT_CONFIGURATION);
    }
    let folder = folder(environment_dir);
    let regional_cjk = offer("noto-sans-cjk").is_some_and(|cjk| is_downloaded(&folder, cjk));
    (host, regional_cjk)
}

/// Readies what Wine's processes of the Environment whose directory is `environment_dir` see of
/// the fonts, as it is to be now, unless it is so already: the font configuration, the links to the
/// fonts they are shown, and fontconfig's cache of those. Before any Wine process runs in a new
/// Prefix, so that Wine never registers a font ya-line keeps from it, and again by the fonts step.
pub fn prepare(environment_dir: &Path, colour: bool) -> Result<(), Failure> {
    let file = scope_file(environment_dir);
    let text = configuration(environment_dir, colour);
    if !std::fs::read_to_string(&file).is_ok_and(|written| written == text) {
        crate::environment::write_atomically(&file, &text)?;
    }
    let dir = wine_fonts(environment_dir);
    let unwritable = |why: std::io::Error| {
        Failure::new(
            codes::PROVISION_ENVIRONMENT_UNWRITABLE,
            format!(
                "the links to the fonts Wine is shown could not be made: {}",
                why.kind()
            ),
        )
    };
    std::fs::create_dir_all(&dir).map_err(unwritable)?;
    // Without fontconfig's answer the links stay as they are, and Doctor says why: Wine is shown
    // no font ya-line has not seen to be one it may load.
    let Ok(wanted) = wanted_links(environment_dir, colour) else {
        return Ok(());
    };
    link(&dir, &wanted).map_err(unwritable)?;
    // fontconfig reads the fonts of a folder that changed once, into the Environment's cache: here,
    // rather than in the application's first process. Wine reads what is left itself.
    let _ = fontconfig_within("fc-cache", &file, &[], CACHE_TIME);
    Ok(())
}

/// The longest ya-line lets fontconfig read the fonts Wine is shown into its cache.
const CACHE_TIME: Duration = Duration::from_secs(300);

/// Where the link to the font file `file` is in the directory of links: in a folder for the
/// directory the file is in, under a name that changes when the file does, so that fontconfig
/// reads it again, as it does for a changed file of the Host's own directories.
fn link_path(file: &Path, size: u64, modified: u128) -> PathBuf {
    use sha2::{Digest, Sha256};
    let short = |bytes: &[u8], length: usize| -> String {
        Sha256::digest(bytes)
            .iter()
            .take(length)
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let parent = file.parent().unwrap_or(Path::new("/"));
    let mut stamp = file.as_os_str().as_encoded_bytes().to_vec();
    stamp.extend_from_slice(format!("\0{size}\0{modified}").as_bytes());
    let name = file
        .file_name()
        .map_or_else(|| "font".to_owned(), |n| n.to_string_lossy().into_owned());
    PathBuf::from(short(parent.as_os_str().as_encoded_bytes(), 8))
        .join(format!("{}-{name}", short(&stamp, 4)))
}

/// When a file last changed, in nanoseconds since the epoch; 0 when that cannot be told.
fn modified_of(meta: &std::fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

/// The font files fontconfig lists with the font configuration `scope` that Wine may be shown:
/// those with no colour face and no face without outlines, and the colour files of `accepted`.
/// ya-line leaves the others out itself, whatever the Host's rules accept: Wine loads every face of
/// a file it is shown.
fn allowed_files(scope: &Path, accepted: &BTreeSet<PathBuf>) -> Result<BTreeSet<String>, String> {
    Ok(files_wine_may_load(
        &fontconfig(
            "fc-list",
            scope,
            &["--format", "%{file}\t%{color}\t%{outline}\n"],
        )?,
        accepted,
    ))
}

/// What the directory of links is to hold: for each font file Wine may be shown, its link's path
/// in the directory, with the file.
fn wanted_links(
    environment_dir: &Path,
    colour: bool,
) -> Result<BTreeMap<PathBuf, PathBuf>, String> {
    let accepted = accepted_files(environment_dir, colour);
    let files = with_query(environment_dir, colour, |scope| {
        allowed_files(scope, &accepted)
    })?;
    Ok(files
        .into_iter()
        .filter_map(|file| {
            let file = PathBuf::from(file);
            let meta = std::fs::metadata(&file).ok()?;
            Some((link_path(&file, meta.len(), modified_of(&meta)), file))
        })
        .collect())
}

/// The files of fc-list's `%{file}\t%{color}\t%{outline}` lines none of whose faces is a colour
/// one or one without outlines, and those of `accepted` with outlines, colour or not.
fn files_wine_may_load(listed: &str, accepted: &BTreeSet<PathBuf>) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    let mut refused = BTreeSet::new();
    for line in listed.lines() {
        let mut fields = line.split('\t');
        let (Some(file), Some(color), Some(outline)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if file.is_empty() {
            continue;
        }
        let colour_allowed = accepted.contains(Path::new(file));
        if (color == "True" && !colour_allowed) || outline == "False" {
            refused.insert(file.to_owned());
        } else {
            files.insert(file.to_owned());
        }
    }
    &files - &refused
}

/// The links the directory `dir` holds now, by their paths in it, with their targets.
fn present_links(dir: &Path) -> BTreeMap<PathBuf, PathBuf> {
    let entries = |dir: &Path| -> Vec<std::fs::DirEntry> {
        std::fs::read_dir(dir)
            .map(|entries| entries.filter_map(Result::ok).collect())
            .unwrap_or_default()
    };
    let mut links = BTreeMap::new();
    for folder in entries(dir) {
        for entry in entries(&folder.path()) {
            if let Ok(target) = std::fs::read_link(entry.path()) {
                links.insert(
                    PathBuf::from(folder.file_name()).join(entry.file_name()),
                    target,
                );
            }
        }
    }
    links
}

/// Whether the links to the fonts Wine is shown are as they are to be now.
pub fn fonts_linked(environment_dir: &Path, colour: bool) -> Result<bool, String> {
    Ok(present_links(&wine_fonts(environment_dir)) == wanted_links(environment_dir, colour)?)
}

/// Makes the links in `dir` those of `wanted`, by their paths in it with their targets: missing
/// ones made, others removed, with the folders left empty.
fn link(dir: &Path, wanted: &BTreeMap<PathBuf, PathBuf>) -> std::io::Result<()> {
    let present = present_links(dir);
    for (path, target) in &present {
        if wanted.get(path) != Some(target) {
            std::fs::remove_file(dir.join(path))?;
        }
    }
    for (path, target) in wanted {
        if present.get(path) != Some(target) {
            let at = dir.join(path);
            if let Some(folder) = at.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::os::unix::fs::symlink(target, at)?;
        }
    }
    for folder in std::fs::read_dir(dir)?.filter_map(Result::ok) {
        // Only an empty one goes.
        let _ = std::fs::remove_dir(folder.path());
    }
    Ok(())
}

/// The Unix path a font Wine registered names, when it names one on the Host: Wine writes the
/// fonts it found through fontconfig with their path through the drive of the Host's root
/// (`Z:\usr\share\fonts\...`) or, without one, as in a Prefix ya-line made, by its own name for a
/// Host path, `\??\unix\usr\share\fonts\...`, which older Wines write `\\?\unix\...`.
fn host_path_of(registered: &str) -> Option<String> {
    let rest = [r"\??\unix", r"\\?\unix"]
        .iter()
        .find_map(|name| registered.strip_prefix(name))
        .or_else(|| {
            let (drive, rest) = registered.split_at_checked(2)?;
            drive.eq_ignore_ascii_case("z:").then_some(rest)
        })?;
    rest.starts_with('\\').then(|| rest.replace('\\', "/"))
}

/// Whether a font Wine registered is one of the Host's that it is not shown, but would go on
/// loading from its registry: a Prefix that booted without ya-line's configuration, before it
/// existed or in a `wine` run of its own, registered those of the Host's own directories. Through
/// the configuration Wine registers those in `links` ([`wine_fonts`]), each by the link's own path,
/// not where it leads, and its own, those of its `share/wine/fonts` (Tahoma, Marlett and the
/// others), which it registers again at every start. One whose file is gone it drops by itself.
pub fn is_hidden(registered: &str, links: &Path) -> bool {
    host_path_of(registered).is_some_and(|font| {
        let font = Path::new(&font);
        let wines_own = font.parent().is_some_and(|dir| dir.ends_with("wine/fonts"));
        !font.starts_with(links) && !wines_own && font.exists()
    })
}

/// Whether fontconfig shows Wine's processes of the Environment whose directory is
/// `environment_dir` the links alone ([`wine_fonts`]), as their font configuration asks. One that
/// does not know `<reset-dirs/>` passes it over, as 2.13.1 does, Ubuntu 22.04's, and shows them the
/// Host's own directories too, whose fonts Wine registers again at every start. Not so either when
/// fontconfig does not say.
pub fn shows_links_alone(environment_dir: &Path) -> bool {
    let links = wine_fonts(environment_dir);
    fontconfig(
        "fc-list",
        &scope_file(environment_dir),
        &["--format", "%{file}\n"],
    )
    .is_ok_and(|listed| {
        listed
            .lines()
            .all(|file| Path::new(file).starts_with(&links))
    })
}

/// What Wine's processes of the Environment whose directory is `environment_dir` see of the fonts:
/// through its font configuration when Provisioning has written it as it would now, else through a
/// temporary copy of what it would write.
pub fn look_for(environment_dir: &Path, colour: bool) -> Result<Seen, String> {
    let accepted = accepted_files(environment_dir, colour);
    with_query(environment_dir, colour, |scope| look(scope, &accepted))
}

/// What fontconfig shows Wine's processes of the fonts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// Each family, with the languages its fonts cover.
    pub families: BTreeMap<String, BTreeSet<String>>,
    /// The families fontconfig prefers for each pattern ya-line asks about, best first.
    pub preferred: BTreeMap<String, Vec<String>>,
    /// The families with every emoji of [`EMOJI_CODE_POINTS`].
    pub emoji: BTreeSet<String>,
    /// The families of the colour fonts seen: only those of the files ya-line accepted.
    pub colour: BTreeSet<String>,
    /// The files of every font seen.
    pub files: BTreeSet<String>,
}

/// The pattern for a language's sans-serif text.
fn sans_pattern(language: &str) -> String {
    format!("sans-serif:lang={language}")
}

/// The pattern for a language's serif text.
fn serif_pattern(language: &str) -> String {
    format!("serif:lang={language}")
}

/// The pattern for emoji.
const EMOJI_PATTERN: &str = "emoji";

/// Every pattern ya-line asks fontconfig about.
fn patterns() -> Vec<String> {
    let mut patterns: Vec<String> = LANGUAGES
        .iter()
        .flat_map(|l| [sans_pattern(l.id), serif_pattern(l.id)])
        .collect();
    patterns.push(EMOJI_PATTERN.to_owned());
    patterns
}

impl Seen {
    /// Whether a font of `family` covers `language`.
    pub fn covers(&self, family: &str, language: &str) -> bool {
        self.families
            .get(family)
            .is_some_and(|languages| languages.contains(language))
    }

    /// Whether any font covers `language`.
    pub fn covered(&self, language: &str) -> bool {
        self.families.values().any(|l| l.contains(language))
    }

    /// The family fontconfig prefers for `pattern` among those `fits` takes, else the first in
    /// name order that `fits` takes.
    fn chosen(&self, pattern: &str, fits: impl Fn(&str) -> bool) -> Option<&str> {
        let preferred = self
            .preferred
            .get(pattern)
            .into_iter()
            .flatten()
            .map(String::as_str);
        preferred
            .chain(self.families.keys().map(String::as_str))
            .find(|family| fits(family))
    }

    /// The family that stands in for `language`'s sans-serif Windows fonts.
    pub fn sans(&self, language: &str) -> Option<&str> {
        self.chosen(&sans_pattern(language), |f| self.covers(f, language))
    }

    /// The family that stands in for `language`'s serif Windows fonts: a serif one when one covers
    /// it, else what fontconfig gives in its place.
    pub fn serif(&self, language: &str) -> Option<&str> {
        self.chosen(&serif_pattern(language), |f| self.covers(f, language))
    }

    /// The family that stands in for Windows' fonts of user-interface Latin text: the first of
    /// [`LATIN_UI_REPLACEMENTS`] among the fonts shown, when one covers English.
    pub fn latin_ui(&self) -> Option<&'static str> {
        LATIN_UI_REPLACEMENTS
            .iter()
            .copied()
            .find(|family| self.covers(family, LATIN_UI_LANGUAGE))
    }

    /// The emoji font fontconfig prefers among those `fits` takes, else the first in name order.
    fn emoji_where(&self, fits: impl Fn(&str) -> bool) -> Option<&str> {
        let preferred = self
            .preferred
            .get(EMOJI_PATTERN)
            .into_iter()
            .flatten()
            .map(String::as_str);
        preferred
            .chain(self.emoji.iter().map(String::as_str))
            .find(|family| self.emoji.contains(*family) && fits(family))
    }

    /// The monochrome emoji font.
    pub fn monochrome_emoji(&self) -> Option<&str> {
        self.emoji_where(|family| !self.colour.contains(family))
    }

    /// The colour emoji font, when Wine is shown one.
    pub fn colour_emoji(&self) -> Option<&str> {
        self.emoji_where(|family| self.colour.contains(family))
    }

    /// The font that stands in for [`EMOJI_FONT`]: the colour emoji font, else the monochrome one.
    pub fn emoji_font(&self) -> Option<&str> {
        self.colour_emoji().or_else(|| self.monochrome_emoji())
    }

    /// The font that stands in for [`SYMBOL_FONT`]: the monochrome emoji font, so that an emoji
    /// the colour font lacks still shows; the colour one when there is no other.
    pub fn symbol_font(&self) -> Option<&str> {
        self.monochrome_emoji().or_else(|| self.colour_emoji())
    }
}

/// Every Windows font ya-line names a replacement for. A name it gives none stays unset.
pub fn managed() -> Vec<&'static str> {
    LANGUAGES
        .iter()
        .flat_map(|l| l.sans.iter().chain(l.serif))
        .chain(LATIN_UI_FONTS)
        .chain(EMOJI_FONTS)
        .copied()
        .collect()
}

/// The replacements ya-line names: for each Windows font of a language some font covers, the family
/// that stands in for it; for Windows' fonts of user-interface Latin text, the first of
/// [`LATIN_UI_REPLACEMENTS`] shown; for [`EMOJI_FONT`] the colour emoji font, else the monochrome
/// one, and for [`SYMBOL_FONT`] the monochrome one, else the colour one, when there is one. Wine uses
/// a replacement only while it has no font of the Windows font's name itself.
pub fn replacements(seen: &Seen) -> BTreeMap<&'static str, String> {
    let mut map = BTreeMap::new();
    for language in LANGUAGES {
        if let Some(family) = seen.sans(language.id) {
            for name in language.sans {
                map.insert(*name, family.to_owned());
            }
        }
        if let Some(family) = seen.serif(language.id) {
            for name in language.serif {
                map.insert(*name, family.to_owned());
            }
        }
    }
    if let Some(family) = seen.latin_ui() {
        for name in LATIN_UI_FONTS {
            map.insert(*name, family.to_owned());
        }
    }
    if let Some(family) = seen.emoji_font() {
        map.insert(EMOJI_FONT, family.to_owned());
    }
    if let Some(family) = seen.symbol_font() {
        map.insert(SYMBOL_FONT, family.to_owned());
    }
    map
}

/// fontconfig's list of values: `,` between them, `\` before one of its own.
fn split_values(text: &str) -> Vec<String> {
    let mut values = vec![String::new()];
    let mut escaped = false;
    for c in text.chars() {
        match c {
            _ if escaped => {
                values.last_mut().expect("a value").push(c);
                escaped = false;
            }
            '\\' => escaped = true,
            ',' => values.push(String::new()),
            _ => values.last_mut().expect("a value").push(c),
        }
    }
    values
}

/// The name Wine knows a font's family by, from fontconfig's `%{family}` and `%{familylang}`: the
/// last English one. fontconfig lists a font's typographic family before its family proper, the
/// one Wine groups faces by, and orders the names by the locale when it matches.
fn wine_family(families: &str, languages: &str) -> Option<String> {
    let names = split_values(families);
    let languages = split_values(languages);
    let english = names
        .iter()
        .enumerate()
        .filter(|(i, _)| languages.get(*i).is_some_and(|l| l == "en"))
        .map(|(_, name)| name)
        .next_back();
    english
        .or_else(|| names.last())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// The format of a font's family in fontconfig's commands: its names and their languages.
const FAMILY_FORMAT: &str = "%{family}\t%{familylang}";

/// The family of each line `FAMILY_FORMAT` and a tab start, with the rest of the line.
fn family_lines(text: &str) -> impl Iterator<Item = (String, &str)> {
    text.lines().filter_map(|line| {
        let mut fields = line.splitn(3, '\t');
        let families = fields.next()?;
        let languages = fields.next().unwrap_or("");
        let rest = fields.next().unwrap_or("");
        Some((wine_family(families, languages)?, rest))
    })
}

/// The families `fc-list --format '{FAMILY_FORMAT}\t%{lang}\n'` lists, each with the languages
/// of all its fonts.
fn parse_families(text: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut families: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (family, languages) in family_lines(text) {
        families.entry(family).or_default().extend(
            languages
                .split('|')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned),
        );
    }
    families
}

/// The families of a listing in `FAMILY_FORMAT`, one font a line, each once, in their order.
fn parse_family_list(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    family_lines(text)
        .map(|(family, _)| family)
        .filter(|family| seen.insert(family.clone()))
        .collect()
}

/// How long one fontconfig command may take; the first builds the cache when that is missing.
const COMMAND_TIME: Duration = Duration::from_secs(60);
/// How long one of the matches that follow may take, the cache built.
const MATCH_TIME: Duration = Duration::from_secs(15);

/// Runs `command` and gives its standard output, or why it gave none, within `limit`.
fn output_within(mut command: Command, limit: Duration) -> Result<String, String> {
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "it is not installed".to_owned()
        } else {
            format!("it did not start: {}", e.kind())
        }
    })?;
    let mut stdout = child.stdout.take().ok_or("it has no output")?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stdout.read_to_end(&mut text);
        text
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("it did not finish in time".to_owned());
            }
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("it ended with {status}"));
    }
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// A fontconfig command run as Wine's processes see the fonts: with the launch environment and the
/// font configuration `scope`.
fn fontconfig(program: &str, scope: &Path, args: &[&str]) -> Result<String, String> {
    fontconfig_within(program, scope, args, COMMAND_TIME)
}

fn fontconfig_within(
    program: &str,
    scope: &Path,
    args: &[&str],
    limit: Duration,
) -> Result<String, String> {
    let mut command = crate::childenv::command(program, [("FONTCONFIG_FILE", scope)]);
    command.args(args);
    output_within(command, limit).map_err(|why| format!("{program}: {why}"))
}

/// What fontconfig shows of the fonts with the font configuration `scope`, as Wine's processes see
/// them, the colour files of `accepted` among them; the reason when its commands give nothing.
pub fn look(scope: &Path, accepted: &BTreeSet<PathBuf>) -> Result<Seen, String> {
    // Every answer of fontconfig's is narrowed to the files Wine may be shown.
    let files = allowed_files(scope, accepted)?;
    let listed = fontconfig(
        "fc-list",
        scope,
        &[
            "--format",
            &format!("%{{file}}\t{FAMILY_FORMAT}\t%{{lang}}\n"),
        ],
    )?;
    let families = parse_families(&of_files(&listed, &files));
    // One fc-match each, at once: Provisioning asks at every start of the application.
    let answers: Vec<(String, Result<String, String>)> = std::thread::scope(|threads| {
        let asked: Vec<_> = patterns()
            .into_iter()
            .map(|pattern| {
                threads.spawn(move || {
                    let format = format!("%{{file}}\t{FAMILY_FORMAT}\n");
                    let list = fontconfig_within(
                        "fc-match",
                        scope,
                        &["-s", "--format", &format, &pattern],
                        MATCH_TIME,
                    );
                    (pattern, list)
                })
            })
            .collect();
        asked
            .into_iter()
            .map(|thread| thread.join().expect("an fc-match thread"))
            .collect()
    });
    let mut preferred = BTreeMap::new();
    for (pattern, list) in answers {
        preferred.insert(pattern, parse_family_list(&of_files(&list?, &files)));
    }
    let code_points: Vec<String> = EMOJI_CODE_POINTS.iter().map(|c| format!("{c:x}")).collect();
    let charset = format!(":charset={}", code_points.join(" "));
    let emoji = parse_family_list(&of_files(
        &fontconfig(
            "fc-list",
            scope,
            &[
                "--format",
                &format!("%{{file}}\t{FAMILY_FORMAT}\n"),
                &charset,
            ],
        )?,
        &files,
    ))
    .into_iter()
    .collect();
    // The families of the colour files shown, which are the accepted ones.
    let accepted_names: BTreeSet<String> = accepted
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .filter(|file| files.contains(file))
        .collect();
    let colour = parse_family_list(&of_files(&listed, &accepted_names))
        .into_iter()
        .collect();
    Ok(Seen {
        families,
        preferred,
        emoji,
        colour,
        files,
    })
}

/// The lines of `text` whose first field, up to a tab, is one of `files`, without that field.
fn of_files(text: &str, files: &BTreeSet<String>) -> String {
    text.lines()
        .filter_map(|line| {
            let (file, rest) = line.split_once('\t')?;
            files.contains(file).then(|| format!("{rest}\n"))
        })
        .collect()
}

/// The families of colour fonts and fonts without outlines that fontconfig lists with the font
/// configuration `scope`, but the colour files of `allowed`.
pub fn forbidden(scope: &Path, allowed: &BTreeSet<PathBuf>) -> Result<Vec<String>, String> {
    let format = format!("%{{file}}\t{FAMILY_FORMAT}\n");
    let mut found = Vec::new();
    for (pattern, may_be_allowed) in [(":color=true", true), (":outline=false", false)] {
        let listed = fontconfig_within(
            "fc-list",
            scope,
            &["--format", &format, pattern],
            MATCH_TIME,
        )?;
        let kept: String = listed
            .lines()
            .filter_map(|line| {
                let (file, rest) = line.split_once('\t')?;
                (!(may_be_allowed && allowed.contains(Path::new(file))))
                    .then(|| format!("{rest}\n"))
            })
            .collect();
        found.extend(parse_family_list(&kept));
    }
    found.sort();
    found.dedup();
    Ok(found)
}

/// [`forbidden`] for the Environment whose directory is `environment_dir`: of the fonts Wine is
/// shown now, as Wine loads them, with no rule of fontconfig's applied; the colour emoji font is
/// allowed when `colour` says the Runtime draws it.
pub fn forbidden_for(environment_dir: &Path, colour: bool) -> Result<Vec<String>, String> {
    let text = format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
<fontconfig>
  <cachedir>{cache}</cachedir>
  <dir>{links}</dir>
</fontconfig>
"#,
        cache = xml_escaped(&environment_dir.join("fontconfig-cache")),
        links = xml_escaped(&wine_fonts(environment_dir)),
    );
    let allowed = accepted_links(environment_dir, &accepted_files(environment_dir, colour));
    with_text(&text, |scope| forbidden(scope, &allowed))
}

/// Runs `ask` with the font configuration ya-line asks fontconfig with, written to a temporary
/// file.
fn with_query<T>(
    environment_dir: &Path,
    colour: bool,
    ask: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    with_text(&query_configuration(environment_dir, colour), ask)
}

/// Runs `ask` with the font configuration `text`, written to a temporary file.
fn with_text<T>(text: &str, ask: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let temporary = std::env::temp_dir().join(format!(
        "ya-line-fonts-{}-{}.conf",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::write(&temporary, text).map_err(|e| {
        format!(
            "a temporary font configuration could not be written: {}",
            e.kind()
        )
    })?;
    let answer = ask(&temporary);
    let _ = std::fs::remove_file(&temporary);
    answer
}

/// The records `ya-line fonts` reports: one `font` record per language, one for emoji in one colour
/// (`language=emoji`) and one for emoji in colour (`language=emoji-colour`), whether a font covers
/// it (`covered`: `yes`, `no`, or `unknown` when fontconfig gave nothing; `unavailable` for colour
/// when `colour` says the Runtime cannot draw it) and the family that stands in for Windows' fonts
/// (`family`), with the font ya-line offers for it (`offer`); then one `font-offer` record per
/// offer: what it is, the languages it covers, its size and licence, the attribution its licence
/// asks for, where it comes from and its checksum, and whether it is in the Environment
/// (`downloaded`).
pub fn records(
    seen: Option<&Seen>,
    colour: bool,
    downloaded: impl Fn(&Offer) -> bool,
) -> Vec<Record> {
    let covered = |yes: bool| if yes { "yes" } else { "no" };
    let mut records = Vec::new();
    for language in LANGUAGES {
        let mut record = Record::new("font").field("language", language.id);
        match seen {
            Some(seen) => {
                record = record.field("covered", covered(seen.covered(language.id)));
                if let Some(family) = seen.sans(language.id) {
                    record = record.field("family", family);
                }
            }
            None => record = record.field("covered", "unknown"),
        }
        records.push(record.field("offer", language.offer));
    }
    let mut emoji = Record::new("font").field("language", EMOJI);
    match seen.map(Seen::monochrome_emoji) {
        Some(Some(family)) => emoji = emoji.field("covered", "yes").field("family", family),
        Some(None) => emoji = emoji.field("covered", "no"),
        None => emoji = emoji.field("covered", "unknown"),
    }
    records.push(emoji.field("offer", EMOJI_OFFER));
    let mut in_colour = Record::new("font").field("language", COLOUR_EMOJI);
    match (seen, colour) {
        (None, _) => in_colour = in_colour.field("covered", "unknown"),
        (Some(_), false) => in_colour = in_colour.field("covered", "unavailable"),
        (Some(seen), true) => match seen.colour_emoji() {
            Some(family) => in_colour = in_colour.field("covered", "yes").field("family", family),
            None => in_colour = in_colour.field("covered", "no"),
        },
    }
    records.push(in_colour.field("offer", COLOUR_EMOJI_OFFER));
    for offer in OFFERS {
        let languages: Vec<&str> = offer.covers().collect();
        records.push(
            Record::new("font-offer")
                .field("id", offer.id)
                .field("name", offer.name)
                .field("languages", languages.join(","))
                .field("size", offer.size.to_string())
                .field("licence", offer.licence)
                .field("licence.url", offer.licence_url)
                .field("attribution", offer.attribution.unwrap_or_default())
                .field("url", offer.url)
                .field("sha256", offer.sha256)
                .field("downloaded", covered(downloaded(offer))),
        );
    }
    records
}

/// Whether `offer` is in the Environment's font folder `folder`, whole: the file ya-line keeps of
/// it.
pub fn is_downloaded(folder: &Path, offer: &Offer) -> bool {
    std::fs::metadata(folder.join(offer.file_name())).is_ok_and(|m| m.len() == offer.kept_size())
}

/// `ya-line fonts`: which font stands in for Windows' fonts of each language and for emoji, as
/// Wine's processes of the Environment see the fonts, and the fonts ya-line offers; see
/// [`records`].
pub fn report(paths: &Paths, environment: &str, out: &mut Out) {
    let colour = selected_draws_colour(paths);
    let environment = Environment::new(paths, environment);
    let seen = look_for(&environment.dir, colour).ok();
    let folder = folder(&environment.dir);
    for record in records(seen.as_ref(), colour, |offer| is_downloaded(&folder, offer)) {
        out.record(&record);
    }
}

/// Whether the Runtime the settings select draws colour emoji; no when they cannot be read.
fn selected_draws_colour(paths: &Paths) -> bool {
    crate::config::Config::load(paths)
        .ok()
        .and_then(|config| crate::runtime::selected(paths, &config).ok())
        .is_some_and(|runtime| colour_allowed(paths, &runtime))
}

/// `ya-line fonts download ID`: downloads the font ya-line offers under `id`, checks it against its
/// checksum, and puts it in the Environment's font folder, where Wine's processes see it once
/// Provisioning has run again: at the application's next start. Reports a `font-downloaded`
/// record, then as `ya-line fonts` does.
pub fn download(paths: &Paths, environment: &str, id: &str, out: &mut Out) -> Result<(), Failure> {
    let Some(offer) = offer(id) else {
        let known: Vec<&str> = OFFERS.iter().map(|o| o.id).collect();
        return Err(Failure::new(
            codes::FONTS_NO_SUCH_OFFER,
            format!("{id} is none of {}", known.join(", ")),
        ));
    };
    let env = Environment::new(paths, environment);
    fetch(paths, &env.dir, offer, out)?;
    out.record(
        &Record::new("font-downloaded")
            .field("id", offer.id)
            .field("restart", "yes"),
    );
    report(paths, environment, out);
    Ok(())
}

/// Puts `offer` in the font folder of the Environment whose directory is `environment_dir`, unless
/// it is there whole: downloaded as Runtimes are, resumed and checked against its checksum, into
/// the download cache, readied for Wine when the offer names the file ya-line keeps of it, then
/// moved into the folder. Reports the download's progress. One font downloads at a time; another
/// reports that it waits, and waits.
pub fn fetch(
    paths: &Paths,
    environment_dir: &Path,
    offer: &Offer,
    out: &mut Out,
) -> Result<(), Failure> {
    let folder = folder(environment_dir);
    if is_downloaded(&folder, offer) {
        return Ok(());
    }
    let _lock = crate::runtime::download::one_at_a_time(
        &paths.downloads().join(LOCK),
        codes::DOWNLOAD_CACHE_FAILED,
        out,
    )?;
    // The one waited for may have put it there.
    if is_downloaded(&folder, offer) {
        return Ok(());
    }
    let fetched = crate::runtime::download::fetch(
        &crate::runtime::download::Download {
            url: offer.url,
            sha256: offer.sha256,
            size: offer.size,
        },
        &paths.downloads().join("fonts"),
        out,
    )
    .map_err(|failure| {
        // The download's own failures name the Runtime's codes; a font has its own.
        if [
            codes::RUNTIME_DOWNLOAD_FAILED,
            codes::RUNTIME_CHECKSUM_MISMATCH,
        ]
        .contains(&failure.code)
        {
            Failure::new(codes::FONTS_DOWNLOAD_FAILED, failure.reason)
        } else {
            failure
        }
    })?;
    if let Some(kept) = offer.kept {
        keep_processed(&fetched, kept)?;
    }
    place(&fetched, &folder, &offer.file_name())
}

/// Puts in place of the downloaded file `fetched` what [`crate::colr`] makes of it, when that is the
/// file `kept` pins; else the download is removed and the font is not put in place.
fn keep_processed(fetched: &Path, kept: Kept) -> Result<(), Failure> {
    use sha2::{Digest, Sha256};
    let failed = |why: String| {
        let _ = std::fs::remove_file(fetched);
        Failure::new(codes::FONTS_DOWNLOAD_FAILED, why)
    };
    let bytes = std::fs::read(fetched)
        .map_err(|e| failed(format!("the downloaded font cannot be read: {}", e.kind())))?;
    let made = crate::colr::outline_base_glyphs(&bytes)
        .map_err(|why| failed(format!("the font could not be readied for Wine: {why}")))?;
    let sum = format!("{:x}", Sha256::digest(&made.font));
    if sum != kept.sha256 || made.font.len() as u64 != kept.size {
        return Err(failed(
            "the font readied for Wine is not the one this version names".into(),
        ));
    }
    let draft = fetched.with_extension("ready");
    std::fs::write(&draft, &made.font)
        .and_then(|()| std::fs::rename(&draft, fetched))
        .map_err(|e| {
            let _ = std::fs::remove_file(&draft);
            failed(format!("the font readied for Wine: {}", e.kind()))
        })
}

/// Moves the downloaded file `fetched` into `folder` as `name`, whole or not at all: fontconfig
/// takes every file there for a font.
fn place(fetched: &Path, folder: &Path, name: &str) -> Result<(), Failure> {
    let unwritable = |e: std::io::Error| {
        Failure::new(
            codes::PROVISION_ENVIRONMENT_UNWRITABLE,
            format!("the font could not be put in the Environment: {}", e.kind()),
        )
    };
    std::fs::create_dir_all(folder).map_err(unwritable)?;
    let target = folder.join(name);
    if std::fs::rename(fetched, &target).is_ok() {
        return Ok(());
    }
    // Another file system: a copy outside the folder, then renamed into it.
    let part = folder.with_file_name(format!(".{name}.part"));
    let copied = std::fs::copy(fetched, &part).and_then(|_| std::fs::rename(&part, &target));
    if copied.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    copied.map_err(unwritable)?;
    let _ = std::fs::remove_file(fetched);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(families: &[(&str, &[&str])], preferred: &[(&str, &[&str])], emoji: &[&str]) -> Seen {
        Seen {
            families: families
                .iter()
                .map(|(f, l)| ((*f).to_owned(), l.iter().map(|l| (*l).to_owned()).collect()))
                .collect(),
            preferred: preferred
                .iter()
                .map(|(p, f)| ((*p).to_owned(), f.iter().map(|f| (*f).to_owned()).collect()))
                .collect(),
            emoji: emoji.iter().map(|f| (*f).to_owned()).collect(),
            colour: BTreeSet::new(),
            files: BTreeSet::new(),
        }
    }

    /// [`seen`] with these families' fonts in colour.
    fn with_colour(mut seen: Seen, colour: &[&str]) -> Seen {
        seen.colour = colour.iter().map(|f| (*f).to_owned()).collect();
        seen
    }

    #[test]
    fn a_registered_font_names_its_host_path_through_the_root_drive_or_wines_name_for_it() {
        assert_eq!(
            host_path_of(r"Z:\usr\share\fonts\noto\NotoColorEmoji.ttf").as_deref(),
            Some("/usr/share/fonts/noto/NotoColorEmoji.ttf")
        );
        assert_eq!(host_path_of(r"z:\opt\a.ttf").as_deref(), Some("/opt/a.ttf"));
        for name in [r"\??\unix", r"\\?\unix"] {
            assert_eq!(
                host_path_of(&format!(r"{name}\usr\share\fonts\a.ttc")).as_deref(),
                Some("/usr/share/fonts/a.ttc")
            );
        }
        assert_eq!(
            host_path_of("tahoma.ttf"),
            None,
            "a font of the Prefix's own"
        );
        assert_eq!(host_path_of(r"C:\windows\Fonts\a.ttf"), None);
    }

    #[test]
    fn a_registered_font_is_hidden_when_it_is_the_hosts_own_and_still_there() {
        let dir = tempfile::tempdir().expect("a directory");
        let links = wine_fonts(&dir.path().join("environment"));
        let registered = |font: &Path| {
            let font = font.display().to_string().replace('/', r"\");
            format!(r"\??\unix{font}")
        };
        let hosts_own = dir.path().join("usr/share/fonts/a.ttf");
        let wines_own = dir.path().join("runtime/share/wine/fonts/tahoma.ttf");
        let linked = links.join("1f/a.ttf");
        for font in [&hosts_own, &wines_own, &linked] {
            std::fs::create_dir_all(font.parent().expect("a folder")).expect("the folder");
            std::fs::write(font, "").expect("a font");
        }
        assert!(is_hidden(&registered(&hosts_own), &links));
        assert!(!is_hidden(&registered(&wines_own), &links));
        assert!(!is_hidden(&registered(&linked), &links));
        assert!(
            !is_hidden("arial.ttf", &links),
            "a font of the Prefix's own"
        );
        std::fs::remove_file(&hosts_own).expect("removed");
        assert!(!is_hidden(&registered(&hosts_own), &links));
    }

    #[test]
    fn the_regional_faces_come_with_the_downloaded_cjk_collection_only() {
        let dir = tempfile::tempdir().expect("a directory");
        let env = dir.path();
        let regional = |text: &str| text.contains("<string>Noto Sans CJK TC</string>");
        assert!(
            !regional(&configuration(env, false)),
            "without the collection"
        );
        let cjk = offer("noto-sans-cjk").expect("the CJK offer");
        let placed = folder(env).join(cjk.file_name());
        std::fs::create_dir_all(folder(env)).expect("the folder");
        // A file of another size is not the collection: a download cut short, or another file.
        std::fs::write(&placed, b"short").expect("a file");
        assert!(
            !regional(&configuration(env, false)),
            "with a file that is not the collection"
        );
        let file = std::fs::File::create(&placed).expect("the file");
        file.set_len(cjk.size).expect("its size");
        assert!(regional(&configuration(env, false)), "with the collection");
    }

    #[test]
    fn wine_gets_ya_lines_directories_only_and_queries_keep_the_hosts_with_the_same_rules() {
        let env = Path::new("/data/ya-line/environments/default");
        let host = Path::new("/etc/fonts/fonts.conf");
        let wine = scope_text(host, env, false, &BTreeSet::new());
        assert!(wine.contains(r#"<include ignore_missing="yes">/etc/fonts/fonts.conf</include>"#));
        // Wine reads the fonts of fontconfig's directories itself: none of the Host's.
        assert!(wine.contains("<reset-dirs/>"), "{wine}");
        let reset = wine.find("<reset-dirs/>").expect("reset");
        let include = wine.find("<include").expect("include");
        assert!(
            include < reset,
            "the Host's directories are reset after its configuration"
        );
        assert!(wine.contains("<dir>/data/ya-line/environments/default/wine-fonts</dir>"));
        assert_eq!(wine.matches("<dir>").count(), 1, "{wine}");
        assert!(
            wine.contains(
                "<cachedir>/data/ya-line/environments/default/fontconfig-cache</cachedir>"
            )
        );
        let query = query_text(host, env, false, &BTreeSet::new());
        assert!(!query.contains("<reset-dirs/>"), "{query}");
        assert!(!query.contains("wine-fonts"), "{query}");
        assert!(query.contains("<dir>/data/ya-line/environments/default/fonts</dir>"));
        for text in [&wine, &query] {
            assert!(text.contains(r#"<patelt name="color"><bool>true</bool></patelt>"#));
            assert!(text.contains(r#"<patelt name="outline"><bool>false</bool></patelt>"#));
            assert!(
                !text.contains("Noto Sans CJK TC"),
                "no regional rules without the collection"
            );
        }
        let regional = scope_text(host, env, true, &BTreeSet::new());
        assert!(regional.contains("<string>zh-tw</string>"), "{regional}");
        assert!(
            regional.contains("<string>Noto Sans CJK TC</string>"),
            "{regional}"
        );
        let odd = scope_text(
            Path::new("/a&b/<c>.conf"),
            Path::new("/d\"e"),
            false,
            &BTreeSet::new(),
        );
        assert!(odd.contains("/a&amp;b/&lt;c&gt;.conf"), "{odd}");
        assert!(odd.contains("/d&quot;e"), "{odd}");
    }

    #[test]
    fn wine_is_shown_no_file_with_a_colour_face_or_one_without_outlines() {
        let listed = "/f/plain.ttf\tFalse\tTrue\n\
                      /f/emoji.ttf\tTrue\tFalse\n\
                      /f/bitmap.otb\tFalse\tFalse\n\
                      /f/mixed.ttc\tFalse\tTrue\n\
                      /f/mixed.ttc\tTrue\tTrue\n\
                      /f/old.ttf\t\tTrue\n\
                      \tFalse\tTrue\n\
                      garbage\n";
        let files: Vec<String> = files_wine_may_load(listed, &BTreeSet::new())
            .into_iter()
            .collect();
        assert_eq!(files, ["/f/old.ttf", "/f/plain.ttf"]);
    }

    #[test]
    fn links_are_made_as_wanted_and_others_removed_with_their_empty_folders() {
        let dir = tempfile::tempdir().expect("a directory");
        let fonts = dir.path().join("host");
        std::fs::create_dir(&fonts).expect("a folder");
        for name in ["a.ttf", "b.ttf", "c.ttf"] {
            std::fs::write(fonts.join(name), name).expect("a font");
        }
        let links = dir.path().join("links");
        std::fs::create_dir(&links).expect("a folder");
        let wanted = |names: &[(&str, &str)]| -> BTreeMap<PathBuf, PathBuf> {
            names
                .iter()
                .map(|(at, name)| (PathBuf::from(at), fonts.join(name)))
                .collect()
        };
        link(&links, &wanted(&[("d1/a", "a.ttf"), ("d2/b", "b.ttf")])).expect("linked");
        assert_eq!(
            present_links(&links),
            wanted(&[("d1/a", "a.ttf"), ("d2/b", "b.ttf")])
        );
        // A link of the same path to another file is made again; a folder left empty goes.
        link(&links, &wanted(&[("d2/b", "c.ttf")])).expect("linked");
        assert_eq!(present_links(&links), wanted(&[("d2/b", "c.ttf")]));
        assert_eq!(
            std::fs::read_to_string(links.join("d2/b")).expect("read"),
            "c.ttf"
        );
        assert!(!links.join("d1").exists());
    }

    #[test]
    fn a_link_is_in_a_folder_for_its_directory_under_a_name_that_changes_with_the_file() {
        let file = Path::new("/usr/share/fonts/noto/NotoSans-Regular.ttf");
        let link = link_path(file, 100, 1);
        assert_eq!(link.components().count(), 2, "{link:?}");
        let name = link
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        assert!(name.ends_with("-NotoSans-Regular.ttf"), "{name}");
        let sibling = link_path(
            Path::new("/usr/share/fonts/noto/NotoSerif-Regular.ttf"),
            100,
            1,
        );
        assert_eq!(
            link.parent(),
            sibling.parent(),
            "one folder for one directory"
        );
        let elsewhere = link_path(Path::new("/opt/fonts/NotoSans-Regular.ttf"), 100, 1);
        assert_ne!(link.parent(), elsewhere.parent());
        assert_ne!(link, link_path(file, 101, 1), "a file of another size");
        assert_ne!(link, link_path(file, 100, 2), "a file changed since");
        assert_eq!(link, link_path(file, 100, 1));
    }

    #[test]
    fn answers_are_narrowed_to_the_files_wine_may_be_shown() {
        let files: BTreeSet<String> = ["/f/a.ttf".to_owned()].into();
        let text = "/f/a.ttf\tA\ten\n/f/emoji.ttf\tEmoji\ten\nno tab\n";
        assert_eq!(of_files(text, &files), "A\ten\n");
    }

    #[test]
    fn the_hosts_configuration_is_the_one_fontconfig_file_names_else_the_default() {
        let lookup = |vars: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                vars.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        assert_eq!(
            host_configuration(lookup(&[])),
            Path::new("/etc/fonts/fonts.conf")
        );
        assert_eq!(
            host_configuration(lookup(&[("FONTCONFIG_FILE", "/opt/fonts.conf")])),
            Path::new("/opt/fonts.conf")
        );
        assert_eq!(
            host_configuration(lookup(&[("FONTCONFIG_FILE", "local.conf")])),
            Path::new("/etc/fonts/local.conf")
        );
        // A list of directories, in which the file is looked for.
        let dir = tempfile::tempdir().expect("a directory");
        std::fs::write(dir.path().join("local.conf"), "<fontconfig/>").expect("written");
        let path = format!("/nowhere:{}", dir.path().display());
        let path: &'static str = Box::leak(path.into_boxed_str());
        let vars: &'static [(&'static str, &'static str)] = Box::leak(Box::new([
            ("FONTCONFIG_FILE", "local.conf"),
            ("FONTCONFIG_PATH", path),
        ]));
        assert_eq!(
            host_configuration(lookup(vars)),
            dir.path().join("local.conf")
        );
        assert_eq!(
            host_configuration(lookup(&[("FONTCONFIG_FILE", "")])),
            Path::new("/etc/fonts/fonts.conf")
        );
    }

    #[test]
    fn the_scope_of_a_prefix_is_in_its_environment_and_only_once_written() {
        let dir = tempfile::tempdir().expect("a directory");
        let prefix = dir.path().join("prefix");
        assert_eq!(scope_for(&prefix), None);
        std::fs::write(scope_file(dir.path()), "<fontconfig/>").expect("the file");
        assert_eq!(scope_for(&prefix), Some(dir.path().join("fonts.conf")));
        assert_eq!(folder(dir.path()), dir.path().join("fonts"));
    }

    #[test]
    fn families_are_listed_with_the_languages_of_all_their_fonts() {
        let families = parse_families(
            "Noto Sans CJK TC\ten\tja|ko|zh-tw\nNoto Sans CJK TC\ten\tzh-cn\nSymbola\ten\t\n\t\t th\nDejaVu Sans\ten\ten|fr\n",
        );
        assert_eq!(families.len(), 3);
        let cjk: Vec<&str> = families["Noto Sans CJK TC"]
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(cjk, ["ja", "ko", "zh-cn", "zh-tw"]);
        assert!(families["Symbola"].is_empty());
    }

    #[test]
    fn the_family_wine_knows_is_the_last_english_name() {
        // A weight of its own: the typographic family first, the family proper after it.
        assert_eq!(
            wine_family("Noto Sans CJK TC,Noto Sans CJK TC Medium", "en,en").as_deref(),
            Some("Noto Sans CJK TC Medium")
        );
        // Localized names first, as fontconfig orders them by the locale.
        assert_eq!(
            wine_family("思源黑體,Source Han Sans TC", "zh-tw,en").as_deref(),
            Some("Source Han Sans TC")
        );
        assert_eq!(
            wine_family("Only One", "").as_deref(),
            Some("Only One"),
            "no language: the last name"
        );
        assert_eq!(
            wine_family(r"Comma\, Inc,Other", "en,de").as_deref(),
            Some("Comma, Inc")
        );
        assert_eq!(
            parse_family_list("A\ten\nB,B Bold\ten,en\nA\ten\n"),
            ["A", "B Bold"].map(String::from)
        );
    }

    #[test]
    fn a_language_gets_the_covering_family_fontconfig_prefers() {
        let s = seen(
            &[
                ("DejaVu Sans", &["en"]),
                ("Noto Sans CJK TC", &["ja", "ko", "zh-cn", "zh-tw"]),
                ("WenQuanYi Micro Hei", &["zh-cn", "zh-tw"]),
            ],
            &[(
                "sans-serif:lang=zh-tw",
                &["DejaVu Sans", "WenQuanYi Micro Hei", "Noto Sans CJK TC"],
            )],
            &[],
        );
        assert_eq!(s.sans("zh-tw"), Some("WenQuanYi Micro Hei"));
        // No preference listed: the first covering family by name.
        assert_eq!(s.sans("ja"), Some("Noto Sans CJK TC"));
        // A serif font of its own is not there: the covering one fontconfig gives.
        assert_eq!(s.serif("zh-tw"), Some("Noto Sans CJK TC"));
        assert_eq!(s.sans("th"), None);
        assert!(s.covered("ko"));
        assert!(!s.covered("th"));
    }

    #[test]
    fn replacements_name_a_family_for_each_windows_font_of_a_covered_language_only() {
        let s = seen(
            &[
                ("Noto Sans CJK JP", &["ja", "ko", "zh-cn", "zh-tw"]),
                ("Noto Serif CJK JP", &["ja"]),
                ("Symbola", &[]),
                ("DejaVu Sans", &["en"]),
            ],
            &[
                ("serif:lang=ja", &["DejaVu Sans", "Noto Serif CJK JP"]),
                ("emoji", &["DejaVu Sans", "Symbola"]),
            ],
            &["Symbola"],
        );
        let map = replacements(&s);
        assert_eq!(map["Meiryo"], "Noto Sans CJK JP");
        assert_eq!(map["MS Mincho"], "Noto Serif CJK JP");
        assert_eq!(map["PMingLiU"], "Noto Sans CJK JP");
        assert_eq!(map["Malgun Gothic"], "Noto Sans CJK JP");
        assert_eq!(map["Segoe UI Emoji"], "Symbola");
        assert_eq!(map["Segoe UI Symbol"], "Symbola");
        assert!(!map.contains_key("Leelawadee UI"), "no font covers Thai");
        let managed = managed();
        assert!(map.keys().all(|name| managed.contains(name)));
        assert_eq!(
            replacements(&seen(&[("DejaVu Sans", &["en"])], &[], &[])).len(),
            0
        );
    }

    #[test]
    fn the_segoe_ui_family_gets_a_listed_replacement_shown_to_wine_or_none() {
        let s = seen(
            &[
                ("DejaVu Sans", &["en"]),
                ("Liberation Sans", &["en"]),
                ("Noto Sans", &["en"]),
                ("Noto Sans CJK TC", &["en", "zh-tw"]),
            ],
            &[(
                "sans-serif:lang=en",
                &["DejaVu Sans", "Liberation Sans", "Noto Sans"],
            )],
            &[],
        );
        assert_eq!(
            s.latin_ui(),
            Some("Noto Sans"),
            "whatever fontconfig prefers"
        );
        let map = replacements(&s);
        for name in LATIN_UI_FONTS {
            assert_eq!(map[name], "Noto Sans", "{name}");
        }
        assert_eq!(map["Microsoft JhengHei UI"], "Noto Sans CJK TC");
        // No listed family shown: Wine's own choice stands.
        let map = replacements(&seen(
            &[("DejaVu Sans", &["en"]), ("Liberation Sans", &["en"])],
            &[],
            &[],
        ));
        assert!(LATIN_UI_FONTS.iter().all(|name| !map.contains_key(name)));
        // A listed family that does not cover English is not taken.
        assert_eq!(seen(&[("Noto Sans", &["el"])], &[], &[]).latin_ui(), None);
    }

    #[test]
    fn the_segoe_ui_family_is_managed_and_its_replacements_are_no_windows_fonts() {
        let managed = managed();
        assert!(LATIN_UI_FONTS.iter().all(|name| managed.contains(name)));
        assert!(
            LATIN_UI_REPLACEMENTS
                .iter()
                .all(|family| !managed.contains(family))
        );
    }

    #[test]
    fn a_windows_font_is_managed_once() {
        let managed = managed();
        let unique: BTreeSet<&str> = managed.iter().copied().collect();
        assert_eq!(unique.len(), managed.len());
    }

    #[test]
    fn every_language_has_an_offer_and_every_offer_is_pinned() {
        for language in LANGUAGES {
            assert!(offer(language.offer).is_some(), "{}", language.id);
        }
        let ids: BTreeSet<&str> = OFFERS.iter().map(|o| o.id).collect();
        assert_eq!(ids.len(), OFFERS.len());
        for offer in OFFERS {
            assert!(offer.url.starts_with("https://"), "{}", offer.id);
            assert_eq!(offer.sha256.len(), 64, "{}", offer.id);
            assert!(
                offer
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            assert!(offer.size > 0);
            assert!(offer.covers().count() > 0, "{} covers nothing", offer.id);
        }
        assert_eq!(OFFERS[0].file_name(), "noto-sans-cjk.ttc");
        assert_eq!(OFFERS[1].file_name(), "noto-sans-thai.ttf");
        // Emoji have an offer of their own, which covers them and no language.
        let emoji = offer(EMOJI_OFFER).expect("the emoji offer");
        assert_eq!(emoji.file_name(), "noto-emoji.ttf");
        assert_eq!(emoji.covers().collect::<Vec<_>>(), [EMOJI]);
        assert_eq!(emoji.languages().count(), 0);
        assert!(
            OFFERS
                .iter()
                .filter(|o| o.id != EMOJI_OFFER)
                .all(|o| !o.covers().any(|c| c == EMOJI))
        );
    }

    #[test]
    fn records_say_what_covers_each_language_and_what_ya_line_offers() {
        let s = seen(
            &[("Noto Sans CJK TC", &["ja", "ko", "zh-cn", "zh-tw"])],
            &[],
            &[],
        );
        let records = records(Some(&s), false, |o| o.id == "noto-sans-thai");
        let font = |language: &str| {
            records
                .iter()
                .find(|r| r.is("font") && r.get("language") == Some(language))
                .expect("a record")
        };
        assert_eq!(font("ja").get("covered"), Some("yes"));
        assert_eq!(font("ja").get("family"), Some("Noto Sans CJK TC"));
        assert_eq!(font("th").get("covered"), Some("no"));
        assert_eq!(font("th").get("family"), None);
        assert_eq!(font("th").get("offer"), Some("noto-sans-thai"));
        assert_eq!(font("emoji").get("covered"), Some("no"));
        assert_eq!(font("emoji").get("offer"), Some("noto-emoji"));
        let offers: Vec<_> = records.iter().filter(|r| r.is("font-offer")).collect();
        assert_eq!(offers.len(), OFFERS.len());
        assert_eq!(offers[0].get("languages"), Some("zh-tw,zh-cn,ja,ko"));
        assert_eq!(offers[0].get("downloaded"), Some("no"));
        assert_eq!(offers[1].get("downloaded"), Some("yes"));
        assert_eq!(offers[2].get("id"), Some("noto-emoji"));
        assert_eq!(offers[2].get("languages"), Some("emoji"));
        assert_eq!(offers[2].get("downloaded"), Some("no"));
        // A monochrome emoji font seen covers emoji, and the offer is still named.
        let with_emoji = seen(&[("Noto Emoji", &[])], &[], &["Noto Emoji"]);
        let records = super::records(Some(&with_emoji), false, |_| false);
        let emoji = records
            .iter()
            .find(|r| r.is("font") && r.get("language") == Some("emoji"))
            .expect("the emoji record");
        assert_eq!(emoji.get("covered"), Some("yes"));
        assert_eq!(emoji.get("family"), Some("Noto Emoji"));
        assert_eq!(emoji.get("offer"), Some("noto-emoji"));
        let unknown = super::records(None, false, |_| false);
        assert!(
            unknown
                .iter()
                .filter(|r| r.is("font"))
                .all(|r| r.get("covered") == Some("unknown"))
        );
    }

    #[test]
    fn a_second_download_waits_for_the_first_and_takes_the_font_it_put_in_the_folder() {
        use std::io::BufRead as _;
        let dir = tempfile::tempdir().expect("a directory");
        let paths = Paths::under(&dir.path().join("root"));
        let environment = dir.path().join("environment");
        // An address nothing answers: the second download never asks for it.
        let offer = Offer {
            url: "https://fonts.ya-line.invalid/NotoSansThai-Regular.ttf",
            ..*offer("noto-sans-thai").expect("the Thai offer")
        };
        // The first download is under way.
        std::fs::create_dir_all(paths.downloads()).expect("the downloads");
        let first = std::fs::File::create(paths.downloads().join(LOCK)).expect("the lock");
        first.lock().expect("nobody else holds it");
        let (said, says) = std::io::pipe().expect("a pipe");
        let second = {
            let (paths, environment) = (paths.clone(), environment.clone());
            std::thread::spawn(move || {
                fetch(&paths, &environment, &offer, &mut Out::to(Box::new(says)))
            })
        };
        let line = std::io::BufReader::new(said).lines().next();
        let line = line.expect("it says that it waits").expect("text");
        assert!(line.starts_with("@@progress step=wait"), "{line}");
        // The first puts the font in the folder, and ends.
        let folder = folder(&environment);
        std::fs::create_dir_all(&folder).expect("the font folder");
        std::fs::File::create(folder.join(offer.file_name()))
            .and_then(|font| font.set_len(offer.kept_size()))
            .expect("the font");
        drop(first);
        assert_eq!(second.join().expect("the second download ends"), Ok(()));
    }

    fn ids(offers: &[&Offer]) -> Vec<&'static str> {
        offers.iter().map(|o| o.id).collect()
    }

    #[test]
    fn an_offer_is_needed_for_each_language_and_for_emoji_no_font_covers_and_only_once() {
        let all: &[&str] = &["zh-tw", "zh-cn", "ja", "ko", "th"];
        let covered = seen(&[("Every", all)], &[], &["Symbola"]);
        assert!(needed(&covered, false).is_empty());

        let no_thai = seen(
            &[("Cjk", &["zh-tw", "zh-cn", "ja", "ko"])],
            &[],
            &["Symbola"],
        );
        assert_eq!(ids(&needed(&no_thai, false)), ["noto-sans-thai"]);

        // One language of the four the CJK font covers is enough to need it, and it is named once.
        let no_korean = seen(
            &[("Some", &["zh-tw", "zh-cn", "ja", "th"])],
            &[],
            &["Symbola"],
        );
        assert_eq!(ids(&needed(&no_korean, false)), ["noto-sans-cjk"]);
        let no_cjk = seen(&[("Thai", &["th"])], &[], &["Symbola"]);
        assert_eq!(ids(&needed(&no_cjk, false)), ["noto-sans-cjk"]);

        let no_emoji = seen(&[("Every", all)], &[], &[]);
        assert_eq!(ids(&needed(&no_emoji, false)), [EMOJI_OFFER]);

        let nothing = seen(&[], &[], &[]);
        assert_eq!(
            ids(&needed(&nothing, false)),
            ["noto-sans-cjk", "noto-sans-thai", EMOJI_OFFER]
        );
        assert_eq!(
            ids(&needed(&nothing, true)),
            [
                "noto-sans-cjk",
                "noto-sans-thai",
                EMOJI_OFFER,
                COLOUR_EMOJI_OFFER
            ]
        );
    }

    #[test]
    fn the_colour_font_is_needed_only_where_the_runtime_draws_it_and_the_monochrome_one_beside_it()
    {
        let all: &[&str] = &["zh-tw", "zh-cn", "ja", "ko", "th"];
        let mono = seen(&[("Every", all)], &[], &["Noto Emoji"]);
        assert!(needed(&mono, false).is_empty());
        assert_eq!(ids(&needed(&mono, true)), [COLOUR_EMOJI_OFFER]);
        // A colour font alone leaves the emoji it lacks without a font: the monochrome one is needed.
        let colour = with_colour(
            seen(&[("Every", all)], &[], &["Twemoji Mozilla"]),
            &["Twemoji Mozilla"],
        );
        assert_eq!(ids(&needed(&colour, true)), [EMOJI_OFFER]);
        let both = with_colour(
            seen(&[("Every", all)], &[], &["Noto Emoji", "Twemoji Mozilla"]),
            &["Twemoji Mozilla"],
        );
        assert!(needed(&both, true).is_empty());
    }

    #[test]
    fn a_colour_file_is_shown_to_wine_only_when_accepted_and_never_one_without_outlines() {
        let listed = "/f/plain.ttf\tFalse\tTrue\n\
                      /e/fonts/twemoji.ttf\tTrue\tTrue\n\
                      /f/bitmaps.ttf\tTrue\tFalse\n\
                      /f/other-colour.ttf\tTrue\tTrue\n";
        let none = files_wine_may_load(listed, &BTreeSet::new());
        assert_eq!(none.into_iter().collect::<Vec<_>>(), ["/f/plain.ttf"]);
        let accepted: BTreeSet<PathBuf> = [
            PathBuf::from("/e/fonts/twemoji.ttf"),
            PathBuf::from("/f/bitmaps.ttf"),
        ]
        .into();
        let some = files_wine_may_load(listed, &accepted);
        assert_eq!(
            some.into_iter().collect::<Vec<_>>(),
            ["/e/fonts/twemoji.ttf", "/f/plain.ttf"]
        );
    }

    #[test]
    fn the_rules_accept_the_named_colour_files_and_reject_every_other() {
        let none = rules(false, &BTreeSet::new());
        assert!(!none.contains("acceptfont"), "{none}");
        assert!(none.contains("<rejectfont>"));
        let accepted: BTreeSet<PathBuf> = [PathBuf::from("/e/a&b/twemoji.ttf")].into();
        let some = rules(false, &accepted);
        assert!(
            some.contains(
                "<acceptfont>\n      <pattern><patelt name=\"file\"><string>/e/a&amp;b/twemoji.ttf</string></patelt></pattern>\n    </acceptfont>"
            ),
            "{some}"
        );
        assert!(some.contains("<rejectfont>"));
    }

    #[test]
    fn emoji_take_the_colour_font_and_symbols_the_monochrome_one_so_a_missing_emoji_still_shows() {
        let families: &[(&str, &[&str])] = &[("Noto Emoji", &[]), ("Twemoji Mozilla", &[])];
        let both = with_colour(
            seen(families, &[], &["Noto Emoji", "Twemoji Mozilla"]),
            &["Twemoji Mozilla"],
        );
        let map = replacements(&both);
        assert_eq!(map[EMOJI_FONT], "Twemoji Mozilla");
        assert_eq!(map[SYMBOL_FONT], "Noto Emoji");
        // Whatever fontconfig prefers.
        let preferred: &[(&str, &[&str])] = &[("emoji", &["Twemoji Mozilla", "Noto Emoji"])];
        let both = with_colour(
            seen(families, preferred, &["Noto Emoji", "Twemoji Mozilla"]),
            &["Twemoji Mozilla"],
        );
        assert_eq!(replacements(&both)[SYMBOL_FONT], "Noto Emoji");
        // Only the colour font: it stands in for both; only the monochrome one: so does it.
        let colour = with_colour(
            seen(&[("Twemoji Mozilla", &[])], &[], &["Twemoji Mozilla"]),
            &["Twemoji Mozilla"],
        );
        assert_eq!(replacements(&colour)[EMOJI_FONT], "Twemoji Mozilla");
        assert_eq!(replacements(&colour)[SYMBOL_FONT], "Twemoji Mozilla");
        let mono = seen(&[("Noto Emoji", &[])], &[], &["Noto Emoji"]);
        assert_eq!(replacements(&mono)[EMOJI_FONT], "Noto Emoji");
        assert_eq!(replacements(&mono)[SYMBOL_FONT], "Noto Emoji");
    }

    #[test]
    fn the_colour_emoji_record_says_whether_the_runtime_can_draw_it_and_what_does() {
        let colour_of = |seen: Option<&Seen>, colour: bool| -> Record {
            records(seen, colour, |_| false)
                .into_iter()
                .find(|r| r.is("font") && r.get("language") == Some(COLOUR_EMOJI))
                .expect("the colour emoji record")
        };
        let both = with_colour(
            seen(
                &[("Noto Emoji", &[]), ("Twemoji Mozilla", &[])],
                &[],
                &["Noto Emoji", "Twemoji Mozilla"],
            ),
            &["Twemoji Mozilla"],
        );
        let shown = colour_of(Some(&both), true);
        assert_eq!(shown.get("covered"), Some("yes"));
        assert_eq!(shown.get("family"), Some("Twemoji Mozilla"));
        assert_eq!(shown.get("offer"), Some(COLOUR_EMOJI_OFFER));
        let mono = seen(&[("Noto Emoji", &[])], &[], &["Noto Emoji"]);
        assert_eq!(colour_of(Some(&mono), true).get("covered"), Some("no"));
        assert_eq!(
            colour_of(Some(&mono), false).get("covered"),
            Some("unavailable")
        );
        assert_eq!(colour_of(None, true).get("covered"), Some("unknown"));
        // The emoji record keeps naming the monochrome font, the one emoji fall back to.
        let emoji = records(Some(&both), true, |_| false)
            .into_iter()
            .find(|r| r.is("font") && r.get("language") == Some(EMOJI))
            .expect("the emoji record");
        assert_eq!(emoji.get("family"), Some("Noto Emoji"));
    }

    #[test]
    fn the_colour_offer_covers_colour_emoji_and_names_its_attribution_and_the_file_kept() {
        let colour = offer(COLOUR_EMOJI_OFFER).expect("the colour emoji offer");
        assert!(colour.emoji && colour.colour);
        assert_eq!(colour.covers().collect::<Vec<_>>(), [COLOUR_EMOJI]);
        let kept = colour.kept.expect("a colour font is kept processed");
        assert_eq!(kept.sha256.len(), 64);
        assert_eq!(colour.kept_size(), kept.size);
        assert!(
            colour
                .attribution
                .is_some_and(|a| a.contains("CC BY 4.0") && a.contains("Changed by ya-line"))
        );
        // The other offers are kept as downloaded, and only the colour one is in colour.
        for other in OFFERS.iter().filter(|o| o.id != COLOUR_EMOJI_OFFER) {
            assert!(!other.colour && other.kept.is_none(), "{}", other.id);
            assert_eq!(other.kept_size(), other.size);
        }
        let records = records(None, true, |_| false);
        let listed = records
            .iter()
            .find(|r| r.is("font-offer") && r.get("id") == Some(COLOUR_EMOJI_OFFER))
            .expect("its offer record");
        assert_eq!(listed.get("languages"), Some(COLOUR_EMOJI));
        assert_eq!(listed.get("attribution"), colour.attribution);
    }

    #[test]
    fn a_processed_download_that_is_not_the_pinned_file_is_refused_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let fetched = dir.path().join("font.ttf");
        let pin = Kept {
            sha256: "0000000000000000000000000000000000000000000000000000000000000000",
            size: 1,
        };
        // Not a font.
        std::fs::write(&fetched, b"not a font").unwrap();
        let failure = keep_processed(&fetched, pin).unwrap_err();
        assert_eq!(failure.code, codes::FONTS_DOWNLOAD_FAILED);
        assert!(failure.reason.contains("readied"), "{}", failure.reason);
        assert!(!fetched.exists());
        // A font that is readied, into another file than the one pinned.
        std::fs::write(&fetched, crate::colr::sample_font()).unwrap();
        let failure = keep_processed(&fetched, pin).unwrap_err();
        assert!(failure.reason.contains("not the one"), "{}", failure.reason);
        assert!(!fetched.exists());
        // The pinned one is put in place of the download.
        use sha2::{Digest, Sha256};
        let made = crate::colr::outline_base_glyphs(&crate::colr::sample_font())
            .unwrap()
            .font;
        let sum = format!("{:x}", Sha256::digest(&made));
        let pin = Kept {
            sha256: Box::leak(sum.into_boxed_str()),
            size: made.len() as u64,
        };
        std::fs::write(&fetched, crate::colr::sample_font()).unwrap();
        keep_processed(&fetched, pin).unwrap();
        assert_eq!(std::fs::read(&fetched).unwrap(), made);
        assert!(!dir.path().join("font.ready").exists());
    }

    #[test]
    fn only_a_whole_colour_font_is_accepted_and_only_on_a_runtime_that_draws_it() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path();
        let colour = offer(COLOUR_EMOJI_OFFER).unwrap();
        let mono = offer(EMOJI_OFFER).unwrap();
        fs_write_size(&folder(env).join(mono.file_name()), mono.kept_size());
        // Not downloaded yet: nothing, either way.
        assert!(accepted_files(env, true).is_empty());
        // Downloaded whole: accepted on a Runtime that draws it, else not.
        let file = folder(env).join(colour.file_name());
        fs_write_size(&file, colour.kept_size());
        assert_eq!(accepted_files(env, true), [file.clone()].into());
        assert!(accepted_files(env, false).is_empty());
        // A file of another size is not the one ya-line kept.
        fs_write_size(&file, colour.size);
        assert!(accepted_files(env, true).is_empty());
        // Its link, by the file as it is now.
        fs_write_size(&file, colour.kept_size());
        let links = accepted_links(env, &accepted_files(env, true));
        assert_eq!(links.len(), 1);
        assert!(links.iter().all(
            |l| l.starts_with(wine_fonts(env)) && l.to_string_lossy().ends_with("-twemoji.ttf")
        ));
    }

    fn fs_write_size(path: &Path, size: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![0u8; usize::try_from(size).unwrap()]).unwrap();
    }
}
