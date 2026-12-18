//! The menu of the item the Tray bridge presents (ticket 17): show the application, open the
//! Launcher window, quit the application. It speaks the Launcher window's language: the one the
//! `general.language` setting names, or for `system` the Host's, as the locale's variables give
//! it.

/// The menu's entries, in the order the menu shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Shows the application, as `ya-line show` does.
    Show,
    /// Opens the Launcher window.
    Open,
    /// Ends the Session, as `ya-line stop` does.
    Quit,
}

impl Entry {
    /// Every entry, in the menu's order.
    pub const ALL: [Entry; 3] = [Entry::Show, Entry::Open, Entry::Quit];

    /// The entry at `index` in the menu.
    pub fn at(index: usize) -> Option<Entry> {
        Self::ALL.get(index).copied()
    }
}

/// A language the menu speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// English.
    En,
    /// Japanese.
    Ja,
    /// Traditional Chinese.
    ZhTw,
}

/// The menu's language for the `general.language` setting's value `setting`: the one it names,
/// or for any other value the first of the Host's languages that the menu speaks, read through
/// `var` as gettext reads them, and English when none is. The first of `LC_ALL`, `LC_MESSAGES`
/// and `LANG` that is set names the locale; unless that is `C` or `POSIX`, `LANGUAGE` lists the
/// languages to try before it. Any Chinese is Traditional Chinese, as in the Launcher window.
pub fn language(setting: &str, var: impl Fn(&str) -> Option<String>) -> Language {
    match setting {
        "en" => return Language::En,
        "ja" => return Language::Ja,
        "zh-TW" => return Language::ZhTw,
        _ => {}
    }
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| var(name).filter(|value| !value.is_empty()));
    let plain = locale
        .as_deref()
        .is_none_or(|locale| locale == "C" || locale == "POSIX" || locale.starts_with("C."));
    let mut tried: Vec<String> = Vec::new();
    if !plain && let Some(list) = var("LANGUAGE") {
        tried.extend(
            list.split(':')
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned),
        );
    }
    tried.extend(locale);
    for tag in tried {
        let tag = tag.to_lowercase();
        if tag.starts_with("ja") {
            return Language::Ja;
        }
        if tag.starts_with("zh") {
            return Language::ZhTw;
        }
        if tag.starts_with("en") {
            return Language::En;
        }
    }
    Language::En
}

/// The label of `entry` in `language`, for the application named `application`.
pub fn label(language: Language, entry: Entry, application: &str) -> String {
    match (language, entry) {
        (Language::En, Entry::Show) => format!("Show {application}"),
        (Language::En, Entry::Open) => "Open ya-line".to_owned(),
        (Language::En, Entry::Quit) => format!("Quit {application}"),
        (Language::Ja, Entry::Show) => format!("{application} を表示"),
        (Language::Ja, Entry::Open) => "ya-line を開く".to_owned(),
        (Language::Ja, Entry::Quit) => format!("{application} を終了"),
        (Language::ZhTw, Entry::Show) => format!("顯示 {application}"),
        (Language::ZhTw, Entry::Open) => "開啟 ya-line".to_owned(),
        (Language::ZhTw, Entry::Quit) => format!("結束 {application}"),
    }
}

/// Every label of the menu in `language`, in the menu's order.
pub fn labels(language: Language, application: &str) -> Vec<String> {
    Entry::ALL
        .iter()
        .map(|entry| label(language, *entry, application))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| {
            vars.iter()
                .find(|(n, _)| n == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn a_language_the_setting_names_wins_over_the_hosts() {
        let japanese = host(&[("LANG", "ja_JP.UTF-8")]);
        assert_eq!(language("zh-TW", &japanese), Language::ZhTw);
        assert_eq!(language("en", &japanese), Language::En);
        assert_eq!(language("ja", host(&[])), Language::Ja);
    }

    #[test]
    fn the_system_language_comes_from_the_locale_as_gettext_reads_it() {
        assert_eq!(
            language("system", host(&[("LANG", "ja_JP.UTF-8")])),
            Language::Ja
        );
        assert_eq!(
            language("system", host(&[("LANG", "zh_CN.UTF-8")])),
            Language::ZhTw
        );
        // LC_ALL comes before LC_MESSAGES, which comes before LANG.
        let all = host(&[
            ("LC_ALL", "ja_JP.UTF-8"),
            ("LC_MESSAGES", "zh_TW.UTF-8"),
            ("LANG", "en_US.UTF-8"),
        ]);
        assert_eq!(language("system", all), Language::Ja);
        let messages = host(&[("LC_MESSAGES", "zh_TW.UTF-8"), ("LANG", "ja_JP.UTF-8")]);
        assert_eq!(language("system", messages), Language::ZhTw);
        // LANGUAGE is tried first, unless the locale is C.
        let listed = host(&[("LANGUAGE", "fr:ja:en"), ("LANG", "en_US.UTF-8")]);
        assert_eq!(language("system", listed), Language::Ja);
        let plain = host(&[("LANGUAGE", "ja"), ("LANG", "C.UTF-8")]);
        assert_eq!(language("system", plain), Language::En);
        let unset = host(&[("LANGUAGE", "ja")]);
        assert_eq!(language("system", unset), Language::En);
    }

    #[test]
    fn a_host_language_the_menu_does_not_speak_is_english() {
        assert_eq!(
            language("system", host(&[("LANG", "fr_FR.UTF-8")])),
            Language::En
        );
        assert_eq!(language("system", host(&[])), Language::En);
    }

    #[test]
    fn each_language_names_the_application_in_show_and_quit() {
        for language in [Language::En, Language::Ja, Language::ZhTw] {
            let labels = labels(language, "Stand-in");
            assert_eq!(labels.len(), Entry::ALL.len());
            assert!(labels[0].contains("Stand-in"), "{labels:?}");
            assert!(labels[1].contains("ya-line"), "{labels:?}");
            assert!(labels[2].contains("Stand-in"), "{labels:?}");
        }
        assert_eq!(
            labels(Language::En, "LINE"),
            ["Show LINE", "Open ya-line", "Quit LINE"]
        );
        assert_eq!(
            labels(Language::ZhTw, "LINE"),
            ["顯示 LINE", "開啟 ya-line", "結束 LINE"]
        );
        assert_eq!(
            labels(Language::Ja, "LINE"),
            ["LINE を表示", "ya-line を開く", "LINE を終了"]
        );
    }
}
