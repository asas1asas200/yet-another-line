//! Display scale (ticket 24). Wine takes no scale from the Host: the Prefix's DPI
//! (`HKCU\Control Panel\Desktop\LogPixels`) sets how large the application draws, 96 being 100
//! percent (research, section 7). The `scale` Provisioning step sets it from the percentage the
//! settings name, or from ya-line's guess at what the desktop wants. See `docs/scale.md`, which
//! records where the guess comes from on each kind of desktop.
//!
//! The guess, in order, the first that applies:
//!
//! 1. **A compositor that enlarges XWayland windows itself**: on sway, an active output's scale
//!    above 1 already enlarges every X window on it by that much, so the application stays at 100
//!    percent and is not enlarged a second time, whatever the X display's resources say (a user's
//!    `~/.Xresources` carried over from X11 often sets `Xft.dpi`). The rule for telling: sway
//!    answers on its IPC socket and one of its active outputs has a scale above 1.
//! 2. **The desktop's declared DPI**, `Xft.dpi` in the X display's resources: what a desktop with a
//!    settings daemon declares to X programs when it scales, and what a user sets with `xrdb`.
//! 3. **The X server's declared DPI**, its screen's size in pixels over its size in millimetres,
//!    when it rounds to a scale other than 100 percent: Xorg declares 96 and Xvfb 100 unless told
//!    otherwise (`-dpi`, `xrandr --dpi`), and NVIDIA's driver declares its monitor's.
//! 4. **The screens' physical density**, from the sizes RandR reports for each connected output in
//!    pixels and millimetres, when they are plausible: the output's own, not a RandR monitor's,
//!    which an X server makes up from the screen's declared size when the output reports none
//!    (XWayland does, at 96 DPI, for sway's headless outputs). Only where the X pixels are the
//!    screen's own: on a plain X server, or under a compositor whose scales ya-line reads and finds
//!    at 1. Under another Wayland compositor the X pixels may be logical ones the compositor
//!    enlarges, whose density says nothing of what the user sees. A size that is an aspect ratio,
//!    as televisions and projectors report (160 by 90 millimetres), or whose width and height
//!    disagree, is none.
//! 5. Otherwise **100 percent**, and the scale counts as not detected; without an X display to ask,
//!    nothing is known, and Provisioning leaves the Prefix's DPI as it is.
//!
//! A guess is rounded to the nearest of the percentages the settings offer.

use crate::config::Config;
use crate::records::Record;

/// The setting: `auto`, or one of [`PERCENTS`] as text.
pub const SETTING: &str = "display.scale";
/// What the setting holds when ya-line guesses.
pub const AUTO: &str = "auto";
/// The values of [`SETTING`].
pub const CHOICES: &[&str] = &[AUTO, "100", "125", "150", "175", "200", "225", "250", "300"];
/// The percentages ya-line offers, as Wine's own configuration tool offers them (96 to 288 DPI).
pub const PERCENTS: [u32; 8] = [100, 125, 150, 175, 200, 225, 250, 300];

/// The DPI of 100 percent.
pub const BASE_DPI: u32 = 96;

/// Where a guess came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `Xft.dpi` in the X display's resources.
    XftDpi,
    /// A compositor that enlarges XWayland windows itself.
    Compositor,
    /// The X server's declared DPI.
    Screen,
    /// The screens' physical density.
    Physical,
    /// Nothing that could be told on the X display.
    None,
    /// No X display to ask.
    Unavailable,
}

impl Source {
    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Self::XftDpi => "xft-dpi",
            Self::Compositor => "compositor",
            Self::Screen => "screen",
            Self::Physical => "physical",
            Self::None => "none",
            Self::Unavailable => "unavailable",
        }
    }
}

/// What the desktop shows of its scale, as ya-line asks it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// `Xft.dpi` from the X display's resources.
    pub xft_dpi: Option<f64>,
    /// The scales of the outputs of a compositor that enlarges XWayland windows by them, when
    /// ya-line can read them (sway); `None` otherwise.
    pub compositor_scales: Option<Vec<f64>>,
    /// Whether the desktop is a Wayland one, its X server XWayland.
    pub wayland: bool,
    /// Whether an X display answered; without one the rest of the facts say nothing.
    pub display: bool,
    /// The X screen's size as the X server declares it.
    pub screen: Option<Size>,
    /// Each output's size, as RandR reports it.
    pub outputs: Vec<Size>,
}

/// A size in pixels and in millimetres.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub width_mm: u32,
    pub height: u32,
    pub height_mm: u32,
}

impl Size {
    /// Its density, when its size in millimetres is a real one: not missing, not narrower than 10
    /// cm, not an aspect ratio given as a size (as televisions and projectors report it, the cases
    /// GNOME's display settings leave out too), and with a width and a height that agree within a
    /// fifth.
    fn density(self) -> Option<f64> {
        const ASPECTS: [(u32, u32); 6] = [
            (1600, 900),
            (1600, 1000),
            (160, 90),
            (160, 100),
            (16, 9),
            (16, 10),
        ];
        if self.width_mm < 100
            || self.height_mm == 0
            || ASPECTS.contains(&(self.width_mm, self.height_mm))
        {
            return None;
        }
        let across = density(self.width, self.width_mm)?;
        let down = density(self.height, self.height_mm)?;
        ((across - down).abs() <= across.max(down) / 5.0).then_some(across)
    }
}

/// ya-line's guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guess {
    /// One of [`PERCENTS`].
    pub percent: u32,
    /// The DPI it came from, when one did.
    pub dpi: Option<u32>,
    pub source: Source,
}

/// The nearest percentage ya-line offers to `percent`, the lower one on a tie.
pub fn nearest(percent: f64) -> u32 {
    PERCENTS
        .iter()
        .copied()
        .min_by(|a, b| {
            let distance = |p: u32| (f64::from(p) - percent).abs();
            distance(*a).total_cmp(&distance(*b)).then(a.cmp(b))
        })
        .unwrap_or(100)
}

/// A DPI that can be meant: between half and ten times 96.
fn plausible(dpi: f64) -> bool {
    (48.0..=960.0).contains(&dpi)
}

/// The DPI of `pixels` across `millimetres`; `None` for a size an output does not have.
fn density(pixels: u32, millimetres: u32) -> Option<f64> {
    (millimetres > 0).then(|| f64::from(pixels) * 25.4 / f64::from(millimetres))
}

/// ya-line's guess from `facts`: see the module's documentation for the order.
pub fn guess(facts: &Facts) -> Guess {
    let from = |dpi: f64, source| Guess {
        percent: nearest(dpi * 100.0 / f64::from(BASE_DPI)),
        dpi: Some(dpi.round() as u32),
        source,
    };
    let nothing = |source| Guess {
        percent: 100,
        dpi: None,
        source,
    };
    if facts.compositor_scales.iter().flatten().any(|s| *s > 1.0) {
        return nothing(Source::Compositor);
    }
    if !facts.display {
        return nothing(Source::Unavailable);
    }
    if let Some(dpi) = facts.xft_dpi.filter(|d| plausible(*d)) {
        return from(dpi, Source::XftDpi);
    }
    // A declared DPI that rounds to 100 percent is an X server's default: it tells nothing.
    if let Some(guess) = facts
        .screen
        .and_then(Size::density)
        .filter(|d| plausible(*d))
        .map(|dpi| from(dpi, Source::Screen))
        .filter(|g| g.percent != 100)
    {
        return guess;
    }
    // X pixels are the screen's own on a plain X server, or under a compositor known not to scale.
    let own_pixels = !facts.wayland || facts.compositor_scales.is_some();
    let densest = facts
        .outputs
        .iter()
        .filter(|_| own_pixels)
        .filter_map(|size| size.density())
        .filter(|d| plausible(*d))
        .max_by(f64::total_cmp);
    if let Some(dpi) = densest {
        return from(dpi.max(f64::from(BASE_DPI)), Source::Physical);
    }
    nothing(Source::None)
}

/// `Xft.dpi` in the text of the X display's resources (`RESOURCE_MANAGER`), as Xft asks the
/// resource database for it: the name itself, else a name that a wildcard makes match it, such as
/// `*dpi`, which a user's `~/.Xresources` may hold.
pub fn xft_dpi(resources: &str) -> Option<f64> {
    const LOOSE: [&str; 4] = ["Xft*dpi", "*dpi", "*Xft.dpi", "*Xft*dpi"];
    let value_of = |wanted: &dyn Fn(&str) -> bool| {
        resources.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            wanted(name.trim())
                .then(|| value.trim().parse::<f64>().ok())
                .flatten()
        })
    };
    value_of(&|name| name == "Xft.dpi").or_else(|| value_of(&|name| LOOSE.contains(&name)))
}

/// What the desktop shows of its scale now: the X display `display` ya-line's programs use, when
/// one is open, and the compositor, found as the Supervisor finds it.
pub fn facts(display: Option<&crate::x11::Display>) -> Facts {
    let launch = crate::childenv::launch_environment();
    let var = |name: &str| {
        launch
            .iter()
            .find(|(n, _)| n.as_os_str() == name)
            .map(|(_, v)| v.clone())
    };
    let root_socket = display
        .and_then(|d| d.root_text("I3_SOCKET_PATH"))
        .map(std::path::PathBuf::from);
    let compositor_scales = crate::compositor::Compositor::detect(var, root_socket)
        .and_then(|c| c.output_scales())
        .and_then(Result::ok);
    let wayland = var("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let Some(display) = display else {
        return Facts {
            compositor_scales,
            wayland,
            ..Facts::default()
        };
    };
    let (width, width_mm, height, height_mm) = display.screen_with_mm();
    Facts {
        xft_dpi: display
            .root_text("RESOURCE_MANAGER")
            .and_then(|text| xft_dpi(&text)),
        compositor_scales,
        wayland,
        display: true,
        screen: Some(Size {
            width,
            width_mm,
            height,
            height_mm,
        }),
        outputs: display
            .outputs()
            .unwrap_or_default()
            .into_iter()
            .map(|m| Size {
                width: m.width,
                width_mm: m.width_mm,
                height: m.height,
                height_mm: m.height_mm,
            })
            .collect(),
    }
}

/// ya-line's guess as the desktop is now, with a display of its own, opened and asked within a few
/// seconds; a display that does not answer leaves only the compositor to tell.
pub fn guess_now() -> Guess {
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let display = crate::x11::Display::open().ok();
        let _ = answer.send(facts(display.as_ref()));
    });
    let facts = answered
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or_else(|_| facts(None));
    guess(&facts)
}

/// The scale the settings name, as a percentage, or `None` for `auto`.
pub fn chosen(config: &Config) -> Option<u32> {
    let value = config.value(SETTING);
    PERCENTS.iter().copied().find(|p| p.to_string() == value)
}

/// The DPI the Prefix of `environment` holds now, when it holds one.
pub fn prefix_dpi(environment: &crate::environment::Environment) -> Option<u32> {
    match environment
        .user_hive()
        .value(r"Control Panel\Desktop", "LogPixels")
    {
        Some(crate::registry::Value::Number(dpi)) => Some(*dpi),
        _ => None,
    }
}

/// The DPI of `percent`: 96 at 100 percent.
pub fn log_pixels(percent: u32) -> u32 {
    BASE_DPI * percent / 100
}

/// The record `ya-line scale` reports: the setting (`setting`, `auto` or a percentage), the scale
/// the application's next start applies (`percent`; absent when nothing is known, the Prefix's own
/// kept), the DPI the Prefix holds now (`prefix.dpi`, when it holds one), and what ya-line guessed
/// (`guess`, with `guess.dpi` when it came from a DPI and `guess.source`).
pub fn record(chosen: Option<u32>, guess: &Guess, prefix_dpi: Option<u32>) -> Record {
    let mut record = Record::new("scale")
        .field(
            "setting",
            chosen.map_or_else(|| AUTO.to_owned(), |p| p.to_string()),
        )
        .field("guess", guess.percent.to_string());
    match chosen {
        Some(percent) => record = record.field("percent", percent.to_string()),
        None if guess.source != Source::Unavailable => {
            record = record.field("percent", guess.percent.to_string());
        }
        None => {}
    }
    if let Some(dpi) = prefix_dpi {
        record = record.field("prefix.dpi", dpi.to_string());
    }
    if let Some(dpi) = guess.dpi {
        record = record.field("guess.dpi", dpi.to_string());
    }
    record.field("guess.source", guess.source.name())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A size of `width` by `height` pixels on a screen of `mm` by `mm_down` millimetres.
    fn size(width: u32, width_mm: u32, height: u32, height_mm: u32) -> Size {
        Size {
            width,
            width_mm,
            height,
            height_mm,
        }
    }

    /// The facts of a display that answered, with nothing else.
    fn shown() -> Facts {
        Facts {
            display: true,
            ..Facts::default()
        }
    }

    #[test]
    fn a_percentage_is_rounded_to_the_nearest_offered() {
        assert_eq!(nearest(100.0), 100);
        assert_eq!(nearest(110.0), 100);
        assert_eq!(nearest(112.5), 100, "a tie goes to the lower");
        assert_eq!(nearest(140.0), 150);
        assert_eq!(nearest(262.0), 250);
        assert_eq!(nearest(290.0), 300);
        assert_eq!(nearest(500.0), 300);
        assert_eq!(nearest(50.0), 100);
    }

    #[test]
    fn a_compositor_that_enlarges_xwayland_windows_comes_first_and_is_not_enlarged_again() {
        // sway at scale 2 with an Xft.dpi a user carried over from X11: not a second time.
        let facts = Facts {
            xft_dpi: Some(192.0),
            compositor_scales: Some(vec![1.0, 2.0]),
            wayland: true,
            outputs: vec![size(3840, 344, 2160, 194)],
            ..shown()
        };
        let g = guess(&facts);
        assert_eq!((g.percent, g.source), (100, Source::Compositor));
        // A scale of 1 enlarges nothing: the next rules apply, and the X pixels are the screen's.
        let unscaled = Facts {
            compositor_scales: Some(vec![1.0]),
            wayland: true,
            outputs: vec![size(3840, 344, 2160, 194)],
            ..shown()
        };
        assert_eq!(guess(&unscaled).source, Source::Physical);
    }

    #[test]
    fn a_dpi_no_one_can_mean_is_passed_over() {
        // Half of 96 at least, ten times at most: 5000 is a typing error, not a scale.
        let facts = Facts {
            xft_dpi: Some(5000.0),
            outputs: vec![size(2880, 300, 1800, 188)],
            ..shown()
        };
        assert_eq!(guess(&facts).source, Source::Physical);
        let low = Facts {
            xft_dpi: Some(20.0),
            ..shown()
        };
        assert_eq!(guess(&low).source, Source::None);
    }

    #[test]
    fn the_desktops_declared_dpi_comes_next() {
        let facts = Facts {
            xft_dpi: Some(144.0),
            screen: Some(size(3840, 508, 2160, 286)),
            outputs: vec![size(3840, 344, 2160, 194)],
            ..shown()
        };
        assert_eq!(
            guess(&facts),
            Guess {
                percent: 150,
                dpi: Some(144),
                source: Source::XftDpi
            }
        );
    }

    #[test]
    fn the_x_servers_dpi_counts_only_when_it_rounds_to_more_than_100_percent() {
        // 192 DPI: 1280 by 800 pixels over 169 by 106 mm, as Xvfb -dpi 192 declares them.
        let declared = Facts {
            screen: Some(size(1280, 169, 800, 106)),
            ..shown()
        };
        let g = guess(&declared);
        assert_eq!((g.percent, g.source), (200, Source::Screen));
        // Xorg's 96 and Xvfb's 100 are defaults: they tell nothing.
        for (mm, mm_down) in [(339, 212), (325, 203)] {
            let ordinary = Facts {
                screen: Some(size(1280, mm, 800, mm_down)),
                ..shown()
            };
            assert_eq!(guess(&ordinary).source, Source::None, "{mm} mm");
        }
    }

    #[test]
    fn the_physical_density_of_the_densest_real_output() {
        // A 2880-pixel laptop panel 30 cm wide: 244 DPI, 250 percent.
        let laptop = Facts {
            outputs: vec![size(1920, 527, 1080, 296), size(2880, 300, 1800, 188)],
            ..shown()
        };
        let g = guess(&laptop);
        assert_eq!((g.percent, g.source), (250, Source::Physical));
        // A television that reports its aspect ratio as its size is no real size: the monitor
        // beside it decides.
        let television = Facts {
            outputs: vec![size(1920, 160, 1080, 90), size(1920, 527, 1080, 296)],
            ..shown()
        };
        let g = guess(&television);
        assert_eq!((g.percent, g.source), (100, Source::Physical));
        // A width and a height that disagree tell nothing.
        let odd = Facts {
            outputs: vec![size(1920, 200, 1080, 300)],
            ..shown()
        };
        assert_eq!(guess(&odd).source, Source::None);
        // Under a Wayland compositor whose scales ya-line cannot read, the pixels may be logical
        // ones.
        let unknown = Facts {
            wayland: true,
            outputs: vec![size(1440, 300, 900, 188)],
            ..shown()
        };
        assert_eq!(guess(&unknown).source, Source::None);
        // Outputs that report no real size tell nothing.
        let virtual_outputs = Facts {
            outputs: vec![size(1280, 0, 800, 0), size(1920, 50, 1080, 28)],
            ..shown()
        };
        assert_eq!(guess(&virtual_outputs).source, Source::None);
        // Narrower than 10 cm is no screen's real width, however its height agrees.
        let tiny = Facts {
            outputs: vec![size(1920, 90, 1080, 51)],
            ..shown()
        };
        assert_eq!(guess(&tiny).source, Source::None);
        // A large screen of 72 DPI draws at 100 percent, and says 96, never less.
        let large = Facts {
            outputs: vec![size(1920, 677, 1080, 381)],
            ..shown()
        };
        assert_eq!(
            guess(&large),
            Guess {
                percent: 100,
                dpi: Some(96),
                source: Source::Physical
            }
        );
    }

    #[test]
    fn without_a_display_nothing_is_known() {
        let g = guess(&Facts::default());
        assert_eq!((g.percent, g.source), (100, Source::Unavailable));
        // A compositor that scales tells, even so.
        let sway = Facts {
            compositor_scales: Some(vec![2.0]),
            ..Facts::default()
        };
        assert_eq!(guess(&sway).source, Source::Compositor);
    }

    #[test]
    fn xft_dpi_is_read_from_the_resources() {
        assert_eq!(xft_dpi("Xft.antialias:\t1\nXft.dpi:\t192\n"), Some(192.0));
        assert_eq!(xft_dpi("Xft.dpi: 120.5"), Some(120.5));
        assert_eq!(xft_dpi("Xcursor.size:\t24"), None);
        assert_eq!(xft_dpi("Xft.dpi:\tlarge"), None);
        // Another resource whose name ends in dpi is not Xft.dpi.
        assert_eq!(xft_dpi("Gdk.dpi:\t200\nfoo.Xft.dpi:\t240"), None);
        // A wildcard that matches it counts, and the name itself comes first.
        assert_eq!(xft_dpi("*dpi:\t144"), Some(144.0));
        assert_eq!(xft_dpi("*dpi:\t96\nXft.dpi:\t192"), Some(192.0));
    }

    #[test]
    fn every_percentage_has_its_dpi() {
        let dpis: Vec<u32> = PERCENTS.iter().map(|p| log_pixels(*p)).collect();
        assert_eq!(dpis, [96, 120, 144, 168, 192, 216, 240, 288]);
        // Each is a value the setting takes, which Provisioning reads as that percentage.
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::under(dir.path());
        assert_eq!(chosen(&Config::load(&paths).unwrap()), None);
        assert_eq!(CHOICES.len(), PERCENTS.len() + 1);
        for (choice, percent) in CHOICES[1..].iter().zip(PERCENTS) {
            assert_eq!(choice.parse::<u32>().ok(), Some(percent));
            Config::edit(&paths, SETTING, choice).unwrap();
            assert_eq!(
                chosen(&Config::load(&paths).unwrap()),
                Some(percent),
                "{choice}"
            );
        }
        Config::edit(&paths, SETTING, AUTO).unwrap();
        assert_eq!(chosen(&Config::load(&paths).unwrap()), None);
    }

    #[test]
    fn the_record_says_the_setting_the_next_scale_the_prefixs_dpi_and_the_guess() {
        let g = Guess {
            percent: 150,
            dpi: Some(144),
            source: Source::XftDpi,
        };
        let auto = record(None, &g, Some(192));
        assert_eq!(auto.get("setting"), Some("auto"));
        assert_eq!(auto.get("percent"), Some("150"));
        assert_eq!(auto.get("prefix.dpi"), Some("192"));
        assert_eq!(auto.get("guess.dpi"), Some("144"));
        assert_eq!(auto.get("guess.source"), Some("xft-dpi"));
        let named = record(Some(200), &g, None);
        assert_eq!(named.get("setting"), Some("200"));
        assert_eq!(named.get("percent"), Some("200"));
        assert_eq!(named.get("guess"), Some("150"));
        assert_eq!(named.get("prefix.dpi"), None);
        let unknown = Guess {
            percent: 100,
            dpi: None,
            source: Source::Unavailable,
        };
        assert_eq!(record(None, &unknown, Some(144)).get("percent"), None);
    }
}
