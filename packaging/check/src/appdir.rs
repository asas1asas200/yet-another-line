//! The checks of what the AppImage carries (spec, Packaging): no file needs a C library newer
//! than ya-line's floor; no library of the Host's graphics stack is carried, since a copy would be
//! loaded in place of the Host's; and the image works for any user on any machine: nothing in it
//! names a path of the machine that built it, no link leads out of it, and everyone can read all
//! of it and run its programs.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use crate::elf;

/// The newest glibc a file the AppImage carries may need: Ubuntu 22.04's, the oldest ya-line
/// supports.
pub const GLIBC_FLOOR: (u32, u32) = (2, 35);

/// The Host's graphics stack, as file name patterns (`*` for any text): its OpenGL, EGL, GLX,
/// Vulkan, GBM, DRM and video acceleration libraries and drivers, from Mesa, NVIDIA or libglvnd;
/// the Wayland and X11 libraries they speak to the display with; and what the drivers are built
/// against (the C++ runtime, LLVM, compression, ELF, XML and FFI libraries). The Host's drivers
/// load into the Launcher window's process, and a copy of any of these in the AppImage, older
/// than the Host's, would be found before the Host's own and break them.
pub const GRAPHICS_STACK: &[&str] = &[
    // libglvnd and the vendor libraries behind it
    "libGL.so*",
    "libGLX.so*",
    "libGLX_*.so*",
    "libGLdispatch.so*",
    "libOpenGL.so*",
    "libEGL.so*",
    "libEGL_*.so*",
    "libGLESv1_CM.so*",
    "libGLESv2.so*",
    // Mesa and its drivers
    "libglapi.so*",
    "libgbm.so*",
    "libgallium*.so*",
    "*_dri.so",
    "libxatracker.so*",
    "libOSMesa.so*",
    // NVIDIA's
    "libnvidia-*.so*",
    // the kernel's graphics, video acceleration and Vulkan
    "libdrm.so*",
    "libdrm_*.so*",
    "libva.so*",
    "libva-*.so*",
    "libvdpau.so*",
    "libvulkan.so*",
    // the display: Wayland, and the X11 libraries the drivers use
    "libwayland-*.so*",
    "libX11.so*",
    "libX11-xcb.so*",
    "libxcb*.so*",
    "libXext.so*",
    "libXfixes.so*",
    "libXxf86vm.so*",
    "libxshmfence.so*",
    // what the drivers are built against
    "libstdc++.so*",
    "libgcc_s.so*",
    "libLLVM*.so*",
    "libelf.so*",
    "libelf-*.so",
    "libexpat.so*",
    "libz.so*",
    "libzstd.so*",
    "libsensors.so*",
    "libffi.so*",
];

/// Whether `name` matches `pattern`, where `*` stands for any text, none included.
fn matches(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    for (i, part) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

/// The pattern of the graphics stack that a file named `name` matches, if any.
pub fn graphics_stack(name: &str) -> Option<&'static str> {
    GRAPHICS_STACK.iter().copied().find(|p| matches(p, name))
}

/// One thing the AppImage must not carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A file that needs a newer glibc than the floor.
    NewerGlibc { file: PathBuf, version: String },
    /// A file that needs glibc's private interface, which no other glibc build has.
    PrivateGlibc { file: PathBuf },
    /// A library of the Host's graphics stack.
    GraphicsStack {
        file: PathBuf,
        pattern: &'static str,
    },
    /// A file that starts as ELF does but could not be read as such.
    Unreadable { file: PathBuf, why: String },
    /// A file, or a link's target, that names a path of the machine that built the image.
    MachinePath { file: PathBuf, path: String },
    /// A link that leads out of the image: to an absolute path, or above the image's root.
    LinkOutside { file: PathBuf, target: PathBuf },
    /// A file that not every user can read, a program not every user can run, or a directory not
    /// every user can open.
    NotForEveryone { file: PathBuf, mode: u32 },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (major, minor) = GLIBC_FLOOR;
        match self {
            Self::NewerGlibc { file, version } => write!(
                f,
                "{} needs {version}, newer than glibc {major}.{minor}",
                file.display()
            ),
            Self::PrivateGlibc { file } => {
                write!(f, "{} needs glibc's private interface", file.display())
            }
            Self::GraphicsStack { file, pattern } => write!(
                f,
                "{} would be loaded in place of the Host's graphics stack ({pattern})",
                file.display()
            ),
            Self::Unreadable { file, why } => write!(f, "{}: {why}", file.display()),
            Self::MachinePath { file, path } => write!(
                f,
                "{} names {path}, a path of the machine that built the image",
                file.display()
            ),
            Self::LinkOutside { file, target } => write!(
                f,
                "{} leads out of the image, to {}",
                file.display(),
                target.display()
            ),
            Self::NotForEveryone { file, mode } => write!(
                f,
                "{} is not for every user (mode {:o})",
                file.display(),
                mode & 0o7777
            ),
        }
    }
}

/// `GLIBC_2.34` as (2, 34), `GLIBC_2.2.5` as (2, 2); `None` for a name that is not a glibc version.
fn glibc_version(name: &str) -> Option<(u32, u32)> {
    let mut numbers = name.strip_prefix("GLIBC_")?.split('.');
    let major = numbers.next()?.parse().ok()?;
    let minor = numbers.next()?.parse().ok()?;
    Some((major, minor))
}

/// Whether `bytes` hold `text`.
fn holds(bytes: &[u8], text: &[u8]) -> bool {
    let Some((&first, rest)) = text.split_first() else {
        return true;
    };
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|&b| b == first) {
        let next = from + at + 1;
        if bytes.get(next..next + rest.len()) == Some(rest) {
            return true;
        }
        from = next;
    }
    false
}

/// The first of `paths` that `bytes` hold.
fn machine_path<'a>(bytes: &[u8], paths: &'a [String]) -> Option<&'a String> {
    paths.iter().find(|path| holds(bytes, path.as_bytes()))
}

/// Whether a link at `shown`, inside the image, to `target` leads out of the image.
fn leads_out(shown: &Path, target: &Path) -> bool {
    if target.is_absolute() {
        return true;
    }
    let mut depth = shown.components().count() - 1;
    for part in target.components() {
        match part {
            Component::ParentDir if depth == 0 => return true,
            Component::ParentDir => depth -= 1,
            Component::Normal(_) => depth += 1,
            _ => {}
        }
    }
    false
}

/// Whether an entry is for every user: everyone may read a file, run a program its owner may run,
/// and open a directory.
fn for_everyone(meta: &fs::Metadata) -> bool {
    let mode = meta.permissions().mode();
    if meta.is_dir() {
        mode & 0o005 == 0o005
    } else {
        mode & 0o004 != 0 && (mode & 0o100 == 0 || mode & 0o001 != 0)
    }
}

/// What one entry of the AppImage, at `path` and shown as `shown`, is not allowed to be by
/// `rules`.
fn check_file(path: &Path, shown: &Path, rules: &Rules<'_>, problems: &mut Vec<Problem>) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(pattern) = graphics_stack(&name) {
        problems.push(Problem::GraphicsStack {
            file: shown.to_owned(),
            pattern,
        });
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    // A link is checked by its name above and by where it leads, and the file it leads to by its
    // own.
    if meta.file_type().is_symlink() {
        let target = fs::read_link(path).unwrap_or_default();
        if let Some(found) = machine_path(target.as_os_str().as_encoded_bytes(), rules.machine) {
            problems.push(Problem::MachinePath {
                file: shown.to_owned(),
                path: found.clone(),
            });
        }
        if leads_out(shown, &target) {
            problems.push(Problem::LinkOutside {
                file: shown.to_owned(),
                target,
            });
        }
        return;
    }
    if !for_everyone(&meta) {
        problems.push(Problem::NotForEveryone {
            file: shown.to_owned(),
            mode: meta.permissions().mode(),
        });
    }
    if !meta.file_type().is_file() {
        return;
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            problems.push(Problem::Unreadable {
                file: shown.to_owned(),
                why: e.to_string(),
            });
            return;
        }
    };
    if let Some(found) = machine_path(&bytes, rules.machine) {
        problems.push(Problem::MachinePath {
            file: shown.to_owned(),
            path: found.clone(),
        });
    }
    let floor = rules.floor;
    let required = match elf::required_versions(&bytes) {
        Ok(Some(required)) => required,
        Ok(None) => return,
        Err(e) => {
            problems.push(Problem::Unreadable {
                file: shown.to_owned(),
                why: e.to_string(),
            });
            return;
        }
    };
    let mut private = false;
    let mut newest: Option<((u32, u32), String)> = None;
    let mut unnumbered = Vec::new();
    for r in required {
        if r.version == "GLIBC_PRIVATE" {
            private = true;
        } else if let Some(v) = glibc_version(&r.version) {
            if v > floor && newest.as_ref().is_none_or(|(n, _)| v > *n) {
                newest = Some((v, r.version));
            }
        } else if r.version.starts_with("GLIBC_") && !unnumbered.contains(&r.version) {
            // glibc's names without a number, such as GLIBC_ABI_DT_RELR, came with releases after
            // the floor's, whose loader refuses a file that needs one it does not know.
            unnumbered.push(r.version);
        }
    }
    if private {
        problems.push(Problem::PrivateGlibc {
            file: shown.to_owned(),
        });
    }
    for version in newest
        .map(|(_, version)| version)
        .into_iter()
        .chain(unnumbered)
    {
        problems.push(Problem::NewerGlibc {
            file: shown.to_owned(),
            version,
        });
    }
}

/// What an AppDir is checked against.
#[derive(Debug, Clone, Copy)]
pub struct Rules<'a> {
    /// The newest glibc a file may need.
    pub floor: (u32, u32),
    /// Paths of the machine that built it, such as its home or the directory it built in, which
    /// nothing may name.
    pub machine: &'a [String],
}

/// Every problem of the AppDir at `dir`, by file in name order; links to directories are not
/// followed.
pub fn check(dir: &Path, rules: &Rules<'_>) -> io::Result<Vec<Problem>> {
    let mut problems = Vec::new();
    let root = fs::metadata(dir)?;
    if !for_everyone(&root) {
        problems.push(Problem::NotForEveryone {
            file: PathBuf::from("."),
            mode: root.permissions().mode(),
        });
    }
    for entry in entries(dir)? {
        check_file(&dir.join(&entry), &entry, rules, &mut problems);
    }
    problems.sort_by(|a, b| file_of(a).cmp(file_of(b)));
    Ok(problems)
}

/// Every entry of the AppDir at `dir`, directories too, relative to it, in name order; links to
/// directories are not followed.
fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(dir.join(&relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                pending.push(path.clone());
            }
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// The libraries the AppDir at `dir` takes from the Host: every library a file in it needs, by
/// the name it asks for, that no file of the AppDir carries.
pub fn host_libraries(dir: &Path) -> io::Result<BTreeSet<String>> {
    let files: Vec<PathBuf> = entries(dir)?
        .into_iter()
        .filter(|entry| !dir.join(entry).is_dir() || dir.join(entry).is_symlink())
        .collect();
    let carried: BTreeSet<String> = files
        .iter()
        .filter_map(|f| Some(f.file_name()?.to_string_lossy().into_owned()))
        .collect();
    let mut needed = BTreeSet::new();
    for file in &files {
        let path = dir.join(file);
        if !fs::symlink_metadata(&path)?.file_type().is_file() {
            continue;
        }
        if let Ok(Some(dynamic)) = elf::dynamic(&fs::read(&path)?) {
            needed.extend(dynamic.needed);
        }
    }
    Ok(needed.difference(&carried).cloned().collect())
}

fn file_of(problem: &Problem) -> &Path {
    match problem {
        Problem::NewerGlibc { file, .. }
        | Problem::PrivateGlibc { file }
        | Problem::GraphicsStack { file, .. }
        | Problem::Unreadable { file, .. }
        | Problem::MachinePath { file, .. }
        | Problem::LinkOutside { file, .. }
        | Problem::NotForEveryone { file, .. } => file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::test_elf;

    #[test]
    fn patterns_match_whole_names() {
        assert!(matches("libGL.so*", "libGL.so.1"));
        assert!(matches("libGL.so*", "libGL.so"));
        assert!(!matches("libGL.so*", "libGLU.so.1"));
        assert!(matches("libxcb*.so*", "libxcb-dri3.so.0"));
        assert!(matches("*_dri.so", "radeonsi_dri.so"));
        assert!(!matches("*_dri.so", "radeonsi_dri.so.1"));
        assert!(matches("libLLVM*.so*", "libLLVM-15.so.1"));
        assert!(!matches("libz.so*", "libzstd.so.1"));
        assert_eq!(graphics_stack("libwebkit2gtk-4.1.so.0"), None);
        assert_eq!(
            graphics_stack("libwayland-egl.so.1"),
            Some("libwayland-*.so*")
        );
    }

    fn rules(floor: (u32, u32)) -> Rules<'static> {
        Rules {
            floor,
            machine: &[],
        }
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// An AppDir with `files`, every directory open to all and every file readable by all, as a
    /// build that does it right leaves them.
    fn appdir(files: &[(&str, Vec<u8>)]) -> crate::TempDir {
        let dir = crate::TempDir::new();
        set_mode(dir.path(), 0o755);
        for (path, bytes) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            set_mode(&path, 0o644);
            for parent in path.ancestors().skip(1) {
                if parent == dir.path() {
                    break;
                }
                set_mode(parent, 0o755);
            }
        }
        dir
    }

    #[test]
    fn text_is_found_wherever_it_is() {
        assert!(holds(b"x/ya-line-build/src", b"/ya-line-build"));
        assert!(holds(b"//ya-line-build", b"/ya-line-build"));
        assert!(holds(b"/ya-line-build", b"/ya-line-build"));
        assert!(!holds(b"/ya-line-buil", b"/ya-line-build"));
        assert!(!holds(b"/build/librsvg", b"/ya-line-build"));
        assert!(holds(b"", b""));
    }

    #[test]
    fn a_path_of_the_machine_that_built_it_fails_in_a_file_or_where_a_link_leads() {
        let dir = appdir(&[
            (
                "usr/lib/gdk-pixbuf-2.0/loaders.cache",
                b"\"/ya-line-build/ya-line.AppDir/usr/lib/libpixbufloader-png.so\"\n".to_vec(),
            ),
            (
                "usr/share/ya-line/notes.txt",
                b"built in /home/someone/src/ya-line".to_vec(),
            ),
            // Ubuntu's own build paths, which no build of ya-line has.
            (
                "usr/lib/librsvg-2.so.2",
                b"/build/librsvg-ZPV36J/src".to_vec(),
            ),
        ]);
        std::os::unix::fs::symlink(
            "/ya-line-build/ya-line.AppDir/usr/lib/libfoo.so.1",
            dir.path().join("usr/lib/libfoo.so"),
        )
        .unwrap();
        let machine = ["/ya-line-build".to_owned(), "/home/someone".to_owned()];
        let rules = Rules {
            floor: GLIBC_FLOOR,
            machine: &machine,
        };
        assert_eq!(
            check(dir.path(), &rules).unwrap(),
            [
                Problem::MachinePath {
                    file: "usr/lib/gdk-pixbuf-2.0/loaders.cache".into(),
                    path: "/ya-line-build".into()
                },
                Problem::MachinePath {
                    file: "usr/lib/libfoo.so".into(),
                    path: "/ya-line-build".into()
                },
                Problem::LinkOutside {
                    file: "usr/lib/libfoo.so".into(),
                    target: "/ya-line-build/ya-line.AppDir/usr/lib/libfoo.so.1".into()
                },
                Problem::MachinePath {
                    file: "usr/share/ya-line/notes.txt".into(),
                    path: "/home/someone".into()
                },
            ]
        );
    }

    #[test]
    fn a_link_that_leads_out_of_the_image_fails_and_one_inside_passes() {
        let dir = appdir(&[("usr/lib/libpng16.so.16.37.0", b"png".to_vec())]);
        let link = |target: &str, at: &str| {
            std::os::unix::fs::symlink(target, dir.path().join(at)).unwrap();
        };
        link("libpng16.so.16.37.0", "usr/lib/libpng16.so.16");
        link("../lib/libpng16.so.16", "usr/lib/libpng16.so");
        link("../../usr/lib", "usr/lib/again");
        link("../../../lib/libbad.so", "usr/lib/libbad.so");
        link("/bin/sh", "usr/lib/sh");
        assert_eq!(
            check(dir.path(), &rules(GLIBC_FLOOR)).unwrap(),
            [
                Problem::LinkOutside {
                    file: "usr/lib/libbad.so".into(),
                    target: "../../../lib/libbad.so".into()
                },
                Problem::LinkOutside {
                    file: "usr/lib/sh".into(),
                    target: "/bin/sh".into()
                },
            ]
        );
    }

    #[test]
    fn what_not_every_user_can_use_fails() {
        let dir = appdir(&[
            ("usr/share/readable", b"r".to_vec()),
            ("usr/share/private", b"p".to_vec()),
            ("usr/bin/program", b"x".to_vec()),
            ("usr/bin/owners-program", b"o".to_vec()),
            ("usr/closed/file", b"f".to_vec()),
        ]);
        set_mode(&dir.path().join("usr/share/private"), 0o600);
        set_mode(&dir.path().join("usr/bin/program"), 0o755);
        set_mode(&dir.path().join("usr/bin/owners-program"), 0o744);
        set_mode(&dir.path().join("usr/closed"), 0o700);
        let problems = check(dir.path(), &rules(GLIBC_FLOOR)).unwrap();
        // The closed directory is restored before the temporary directory goes.
        set_mode(&dir.path().join("usr/closed"), 0o755);
        assert_eq!(
            problems,
            [
                Problem::NotForEveryone {
                    file: "usr/bin/owners-program".into(),
                    mode: 0o100_744
                },
                Problem::NotForEveryone {
                    file: "usr/closed".into(),
                    mode: 0o040_700
                },
                Problem::NotForEveryone {
                    file: "usr/share/private".into(),
                    mode: 0o100_600
                },
            ]
        );
    }

    #[test]
    fn files_within_the_floor_pass() {
        let dir = appdir(&[
            (
                "usr/bin/ya-line-launcher",
                test_elf(&[("libc.so.6", "GLIBC_2.35"), ("libm.so.6", "GLIBC_2.29")]),
            ),
            (
                "usr/lib/libgtk-3.so.0",
                test_elf(&[("libc.so.6", "GLIBC_2.34")]),
            ),
            ("usr/bin/ya-line", test_elf(&[])),
            ("AppRun", b"#!/bin/sh\n".to_vec()),
        ]);
        assert_eq!(check(dir.path(), &rules(GLIBC_FLOOR)).unwrap(), []);
    }

    #[test]
    fn a_file_that_needs_a_newer_glibc_fails_by_its_newest_need() {
        let dir = appdir(&[(
            "usr/lib/libnew.so.1",
            test_elf(&[
                ("libc.so.6", "GLIBC_2.36"),
                ("libc.so.6", "GLIBC_2.38"),
                ("libm.so.6", "GLIBC_2.35"),
            ]),
        )]);
        assert_eq!(
            check(dir.path(), &rules(GLIBC_FLOOR)).unwrap(),
            [Problem::NewerGlibc {
                file: "usr/lib/libnew.so.1".into(),
                version: "GLIBC_2.38".into()
            }]
        );
        // Another floor moves the line.
        assert_eq!(check(dir.path(), &rules((2, 38))).unwrap(), []);
    }

    #[test]
    fn a_file_that_needs_a_glibc_name_without_a_number_fails() {
        let dir = appdir(&[(
            "usr/lib/librelr.so.1",
            test_elf(&[
                ("libc.so.6", "GLIBC_2.17"),
                ("libc.so.6", "GLIBC_ABI_DT_RELR"),
                ("libstdc++.so.6", "GLIBCXX_3.4.29"),
            ]),
        )]);
        assert_eq!(
            check(dir.path(), &rules(GLIBC_FLOOR)).unwrap(),
            [Problem::NewerGlibc {
                file: "usr/lib/librelr.so.1".into(),
                version: "GLIBC_ABI_DT_RELR".into()
            }]
        );
    }

    #[test]
    fn a_file_that_needs_glibcs_private_interface_fails() {
        let dir = appdir(&[(
            "usr/lib/libx.so",
            test_elf(&[("libc.so.6", "GLIBC_PRIVATE")]),
        )]);
        assert_eq!(
            check(dir.path(), &rules(GLIBC_FLOOR)).unwrap(),
            [Problem::PrivateGlibc {
                file: "usr/lib/libx.so".into()
            }]
        );
    }

    #[test]
    fn a_library_of_the_graphics_stack_fails_as_a_file_or_a_link() {
        let dir = appdir(&[
            ("usr/lib/libEGL.so.1", test_elf(&[])),
            ("usr/lib/libepoxy.so.0", test_elf(&[])),
        ]);
        std::os::unix::fs::symlink("libEGL.so.1", dir.path().join("usr/lib/libEGL.so")).unwrap();
        let problems = check(dir.path(), &rules(GLIBC_FLOOR)).unwrap();
        assert_eq!(
            problems,
            [
                Problem::GraphicsStack {
                    file: "usr/lib/libEGL.so".into(),
                    pattern: "libEGL.so*"
                },
                Problem::GraphicsStack {
                    file: "usr/lib/libEGL.so.1".into(),
                    pattern: "libEGL.so*"
                },
            ]
        );
        assert!(
            problems[0].to_string().contains("graphics stack"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn what_the_appdir_does_not_carry_comes_from_the_host() {
        let dir = appdir(&[
            (
                "usr/bin/ya-line-launcher",
                test_elf(&[
                    ("libgtk-3.so.0", "V"),
                    ("libX11.so.6", "V"),
                    ("libc.so.6", "GLIBC_2.34"),
                ]),
            ),
            ("usr/lib/libgtk-3.so.0", test_elf(&[("libEGL.so.1", "V")])),
            ("usr/bin/ya-line", test_elf(&[])),
        ]);
        let host: Vec<String> = host_libraries(dir.path()).unwrap().into_iter().collect();
        assert_eq!(host, ["libEGL.so.1", "libX11.so.6", "libc.so.6"]);
    }

    #[test]
    fn a_broken_elf_file_fails_rather_than_passing_unread() {
        let dir = appdir(&[("usr/lib/libcut.so", b"\x7fELF\x02\x01\x01".to_vec())]);
        assert!(matches!(
            check(dir.path(), &rules(GLIBC_FLOOR)).unwrap().as_slice(),
            [Problem::Unreadable { .. }]
        ));
    }
}
