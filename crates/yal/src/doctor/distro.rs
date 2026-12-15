//! The Host's distribution family, from its release information, and the names its package
//! manager gives the packages a remedy asks for.

use std::fs;
use std::path::Path;

/// A family of distributions that name their packages alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Debian, Ubuntu and their derivatives: `apt`.
    Debian,
    /// Fedora, RHEL and their derivatives: `dnf`.
    Fedora,
    /// Arch Linux and its derivatives: `pacman`.
    Arch,
    /// openSUSE and SUSE Linux Enterprise: `zypper`.
    Suse,
}

impl Family {
    /// Every family, in the order remedies list them.
    pub const ALL: [Family; 4] = [Family::Debian, Family::Fedora, Family::Arch, Family::Suse];

    /// Its name in records.
    pub fn name(self) -> &'static str {
        match self {
            Family::Debian => "debian",
            Family::Fedora => "fedora",
            Family::Arch => "arch",
            Family::Suse => "suse",
        }
    }

    /// How a person names the family in a remedy.
    pub fn title(self) -> &'static str {
        match self {
            Family::Debian => "Debian and Ubuntu",
            Family::Fedora => "Fedora",
            Family::Arch => "Arch",
            Family::Suse => "openSUSE",
        }
    }

    /// The command that installs packages, ready for their names.
    pub fn installer(self) -> &'static str {
        match self {
            Family::Debian => "sudo apt install",
            Family::Fedora => "sudo dnf install",
            Family::Arch => "sudo pacman -S",
            Family::Suse => "sudo zypper install",
        }
    }
}

/// Where systems keep their release information, the first that exists wins.
pub const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];

/// The family of the Host, from its release information; `None` when it cannot be told.
pub fn host_family() -> Option<Family> {
    OS_RELEASE
        .iter()
        .find_map(|path| fs::read_to_string(Path::new(path)).ok())
        .and_then(|text| family_of(&text))
}

/// The family that an `os-release` file names in `ID`, else in `ID_LIKE`.
pub fn family_of(os_release: &str) -> Option<Family> {
    let value = |key: &str| {
        os_release.lines().find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k == key).then(|| v.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
        })
    };
    let id = value("ID").unwrap_or_default();
    let like = value("ID_LIKE").unwrap_or_default();
    std::iter::once(id.as_str())
        .chain(like.split_whitespace())
        .find_map(family_of_id)
}

fn family_of_id(id: &str) -> Option<Family> {
    match id {
        "debian" | "ubuntu" | "linuxmint" | "pop" | "elementary" | "zorin" | "neon" | "kali"
        | "raspbian" | "devuan" | "mx" => Some(Family::Debian),
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "nobara" | "ultramarine" => {
            Some(Family::Fedora)
        }
        "arch" | "manjaro" | "endeavouros" | "garuda" | "cachyos" | "artix" => Some(Family::Arch),
        "opensuse"
        | "opensuse-leap"
        | "opensuse-tumbleweed"
        | "opensuse-slowroll"
        | "suse"
        | "sles"
        | "sled" => Some(Family::Suse),
        _ => None,
    }
}

/// One package as each family names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Package {
    pub debian: &'static str,
    pub fedora: &'static str,
    pub arch: &'static str,
    pub suse: &'static str,
}

impl Package {
    /// Its name in a family.
    pub fn name(&self, family: Family) -> &'static str {
        match family {
            Family::Debian => self.debian,
            Family::Fedora => self.fedora,
            Family::Arch => self.arch,
            Family::Suse => self.suse,
        }
    }
}

/// The packages' names in a family, each once, in their order.
pub fn names(family: Family, packages: &[Package]) -> Vec<&'static str> {
    let mut names = Vec::new();
    for name in packages.iter().map(|p| p.name(family)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// What to install, said for the Host's family, or for every family when it cannot be told:
/// `sudo apt install libx11-6 libfreetype6`.
pub fn install_line(family: Option<Family>, packages: &[Package]) -> String {
    let for_family = |family: Family| {
        format!(
            "{} {}",
            family.installer(),
            names(family, packages).join(" ")
        )
    };
    match family {
        Some(family) => for_family(family),
        None => Family::ALL
            .iter()
            .map(|f| format!("{}: {}", f.title(), for_family(*f)))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_family_comes_from_id_then_id_like() {
        let ubuntu =
            "PRETTY_NAME=\"Ubuntu 22.04.5 LTS\"\nNAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n";
        assert_eq!(family_of(ubuntu), Some(Family::Debian));
        let mint = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
        assert_eq!(family_of(mint), Some(Family::Debian));
        let unknown_like_ubuntu = "ID=someos\nID_LIKE=\"ubuntu\"\n";
        assert_eq!(family_of(unknown_like_ubuntu), Some(Family::Debian));
        assert_eq!(family_of("ID=fedora\n"), Some(Family::Fedora));
        assert_eq!(
            family_of("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n"),
            Some(Family::Fedora)
        );
        assert_eq!(family_of("ID=arch\n"), Some(Family::Arch));
        assert_eq!(
            family_of("ID=endeavouros\nID_LIKE=arch\n"),
            Some(Family::Arch)
        );
        assert_eq!(
            family_of("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"),
            Some(Family::Suse)
        );
        assert_eq!(family_of("ID=nixos\n"), None);
        assert_eq!(family_of(""), None);
    }

    #[test]
    fn a_remedy_names_packages_for_the_hosts_family_or_for_every_family() {
        let x11 = Package {
            debian: "libx11-6",
            fedora: "libX11",
            arch: "libx11",
            suse: "libX11-6",
        };
        let freetype = Package {
            debian: "libfreetype6",
            fedora: "freetype",
            arch: "freetype2",
            suse: "libfreetype6",
        };
        assert_eq!(
            install_line(Some(Family::Debian), &[x11, freetype]),
            "sudo apt install libx11-6 libfreetype6"
        );
        assert_eq!(
            install_line(Some(Family::Arch), &[x11, freetype]),
            "sudo pacman -S libx11 freetype2"
        );
        // A package two libraries come from is named once.
        assert_eq!(
            install_line(Some(Family::Fedora), &[x11, freetype, x11]),
            "sudo dnf install libX11 freetype"
        );
        let all = install_line(None, &[x11]);
        for expected in [
            "Debian and Ubuntu: sudo apt install libx11-6",
            "Fedora: sudo dnf install libX11",
            "Arch: sudo pacman -S libx11",
            "openSUSE: sudo zypper install libX11-6",
        ] {
            assert!(all.contains(expected), "{all}");
        }
    }
}
