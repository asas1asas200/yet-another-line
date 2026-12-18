//! `container/desktop/images`: the distributions a Fresh-install run can use, and what their
//! images add to a default desktop installation (docs/fresh-install.md).

/// One distribution of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distribution {
    pub name: String,
    pub base: String,
    pub manager: String,
    pub desktop: Vec<String>,
}

/// The list, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Images {
    pub distributions: Vec<Distribution>,
    /// What a Bench runs, by package manager.
    pub bench: Vec<(String, Vec<String>)>,
    /// What ya-line needs beyond the default desktop, by package manager.
    pub ya_line: Vec<(String, Vec<String>)>,
}

impl Images {
    /// Reads the list's text; a line of no known kind, or one too short, is an error.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut images = Self::default();
        for (number, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default();
            let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            let Some((kind, rest)) = words.split_first() else {
                continue;
            };
            let at = number + 1;
            match (kind.as_str(), rest) {
                ("distribution", [name, base, manager, desktop @ ..]) if !desktop.is_empty() => {
                    if images.distribution(name).is_some() {
                        return Err(format!("line {at} names the distribution {name} again"));
                    }
                    images.distributions.push(Distribution {
                        name: name.clone(),
                        base: base.clone(),
                        manager: manager.clone(),
                        desktop: desktop.to_vec(),
                    });
                }
                ("bench", [manager, packages @ ..]) => {
                    images.bench.push((manager.clone(), packages.to_vec()));
                }
                ("ya-line", [manager, packages @ ..]) => {
                    images.ya_line.push((manager.clone(), packages.to_vec()));
                }
                _ => {
                    return Err(format!(
                        "line {at} is not a line of the list: {}",
                        line.trim()
                    ));
                }
            }
        }
        Ok(images)
    }

    /// The distribution named `name`.
    pub fn distribution(&self, name: &str) -> Option<&Distribution> {
        self.distributions.iter().find(|d| d.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_by_kind() {
        let images = Images::parse(
            "# a comment\n\
             distribution ubuntu-22.04 ubuntu:22.04 apt ubuntu-desktop-minimal\n\
             \n\
             bench apt xvfb i3-wm   # trailing\n\
             ya-line apt\n",
        )
        .unwrap();
        assert_eq!(
            images.distribution("ubuntu-22.04"),
            Some(&Distribution {
                name: "ubuntu-22.04".into(),
                base: "ubuntu:22.04".into(),
                manager: "apt".into(),
                desktop: vec!["ubuntu-desktop-minimal".into()],
            })
        );
        assert_eq!(
            images.bench,
            [(
                "apt".to_owned(),
                vec!["xvfb".to_owned(), "i3-wm".to_owned()]
            )]
        );
        assert_eq!(images.ya_line, [("apt".to_owned(), vec![])]);
        assert_eq!(images.distribution("arch"), None);
    }

    #[test]
    fn a_line_of_no_known_kind_or_too_short_is_an_error() {
        assert!(Images::parse("distribution arch archlinux:latest pacman\n").is_err());
        assert!(Images::parse("something else\n").is_err());
    }

    #[test]
    fn a_distribution_is_named_once() {
        let twice = "distribution arch archlinux:latest pacman gnome\n\
                     distribution arch archlinux:latest pacman plasma\n";
        assert!(Images::parse(twice).is_err());
    }

    /// The checkout's own list.
    #[test]
    fn this_checkouts_list_names_the_oldest_and_a_rolling_distribution() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../container/desktop/images"
        );
        let images = Images::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let names: Vec<&str> = images
            .distributions
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert!(names.contains(&"ubuntu-22.04"), "{names:?}");
        assert!(names.contains(&"arch"), "{names:?}");
        for d in &images.distributions {
            let dockerfile = format!(
                "{}/../../container/desktop/{}.Dockerfile",
                env!("CARGO_MANIFEST_DIR"),
                d.manager
            );
            assert!(std::path::Path::new(&dockerfile).is_file(), "{dockerfile}");
            assert!(
                images.bench.iter().any(|(m, _)| *m == d.manager),
                "{}",
                d.manager
            );
            assert!(
                images.ya_line.iter().any(|(m, _)| *m == d.manager),
                "{}",
                d.manager
            );
        }
    }
}
