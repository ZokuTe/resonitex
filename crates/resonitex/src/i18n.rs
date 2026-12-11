//! Fluent-based interface localization.
//!
//! Every visible string lives in `locales/<language>/main.ftl`. The bundle is
//! rebuilt when the language changes, so rendering can stay a pure read.

use std::collections::HashMap;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use unic_langid::LanguageIdentifier;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Zh,
    Ja,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::En, Self::Zh, Self::Ja];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Zh => "zh-CN",
            Self::Ja => "ja",
        }
    }

    pub fn locale(self) -> &'static str {
        match self {
            Self::En => "en-US",
            Self::Zh => "zh-CN",
            Self::Ja => "ja-JP",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Zh => "中文",
            Self::Ja => "日本語",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" | "en-US" | "en-GB" => Some(Self::En),
            "zh" | "zh-CN" | "zh-Hans" => Some(Self::Zh),
            "ja" | "ja-JP" => Some(Self::Ja),
            _ => None,
        }
    }

    /// Map a POSIX or BCP-47 locale (`zh_CN.UTF-8`, `ja-JP`, `de-DE`) to a
    /// supported language. Chinese and Japanese are matched by primary tag so
    /// every regional variant lands on the one translation we ship.
    pub fn from_locale(raw: &str) -> Self {
        let tag = raw
            .split(['.', '@'])
            .next()
            .unwrap_or("en")
            .replace('_', "-");
        let primary = tag.split('-').next().unwrap_or("en").to_ascii_lowercase();
        match primary.as_str() {
            "zh" => return Self::Zh,
            "ja" => return Self::Ja,
            "en" => return Self::En,
            _ => {}
        }

        let requested = fluent_langneg::convert_vec_str_to_langids_lossy([tag.as_str()]);
        if requested.is_empty() {
            return Self::En;
        }
        let available =
            fluent_langneg::convert_vec_str_to_langids_lossy(["en-US", "zh-CN", "ja-JP"]);
        let matched = negotiate_languages(
            &requested,
            &available,
            Some(&available[0]),
            NegotiationStrategy::Filtering,
        );
        match matched.first().map(|id| id.to_string()).as_deref() {
            Some("zh-CN") => Self::Zh,
            Some("ja-JP") => Self::Ja,
            _ => Self::En,
        }
    }

    /// Honour the desktop locale, then fall back to English.
    pub fn detect() -> Self {
        let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| {
                let primary = value.split(['.', '@']).next().unwrap_or_default();
                !primary.is_empty() && primary != "C" && primary != "POSIX"
            });
        let raw = raw.or_else(sys_locale::get_locale);
        Self::from_locale(raw.as_deref().unwrap_or("en"))
    }

    fn source(self) -> &'static str {
        match self {
            Self::En => include_str!("../locales/en/main.ftl"),
            Self::Zh => include_str!("../locales/zh-CN/main.ftl"),
            Self::Ja => include_str!("../locales/ja/main.ftl"),
        }
    }
}

pub struct Localizer {
    language: Language,
    bundle: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

impl Localizer {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            bundle: make_bundle(language),
            fallback: make_bundle(Language::En),
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn text(&self, key: &str) -> String {
        self.format(key, None)
    }

    pub fn text_with(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut fluent = FluentArgs::new();
        for (name, value) in args {
            fluent.set(*name, *value);
        }
        self.format(key, Some(&fluent))
    }

    pub fn text_count(&self, key: &str, count: u64) -> String {
        let mut fluent = FluentArgs::new();
        fluent.set("count", count as i64);
        self.format(key, Some(&fluent))
    }

    pub fn text_map(&self, key: &str, args: &HashMap<String, String>) -> String {
        let mut fluent = FluentArgs::new();
        for (name, value) in args {
            fluent.set(name.as_str(), value.as_str());
        }
        self.format(key, Some(&fluent))
    }

    fn format(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(value) = format_in(&self.bundle, key, args) {
            return value;
        }
        if self.language != Language::En {
            if let Some(value) = format_in(&self.fallback, key, args) {
                return value;
            }
        }
        key.to_string()
    }
}

fn make_bundle(language: Language) -> FluentBundle<FluentResource> {
    let locale: LanguageIdentifier = language
        .locale()
        .parse()
        .unwrap_or_else(|_| "en-US".parse().expect("static locale"));
    let mut bundle = FluentBundle::new(vec![locale]);
    bundle.set_use_isolating(false);
    let resource = match FluentResource::try_new(language.source().to_string()) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            tracing::error!(
                language = language.code(),
                ?errors,
                "Fluent resource has syntax errors"
            );
            resource
        }
    };
    if let Err(errors) = bundle.add_resource(resource) {
        tracing::error!(
            language = language.code(),
            ?errors,
            "could not add Fluent resource"
        );
    }
    bundle
}

fn format_in(
    bundle: &FluentBundle<FluentResource>,
    key: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let message = bundle.get_message(key)?;
    let pattern = message.value()?;
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        tracing::warn!(%key, ?errors, "Fluent format error");
    }
    Some(value.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundle_parses_and_translates_core_keys() {
        for language in Language::ALL {
            let l10n = Localizer::new(language);
            assert_eq!(l10n.text("app-name"), "Resonitex");
            assert!(!l10n.text("settings-title").is_empty());
            assert_ne!(l10n.text("settings-title"), "nav-settings");
            assert!(
                l10n.text("chats-none-selected")
                    .contains("chats-none-selected")
                    == false
            );
        }
    }

    #[test]
    fn english_uses_plural_categories() {
        let l10n = Localizer::new(Language::En);
        assert_eq!(l10n.text_count("time-minutes", 1), "1 minute ago");
        assert_eq!(l10n.text_count("time-minutes", 5), "5 minutes ago");
        assert_eq!(l10n.text_count("chats-conversations", 1), "1 conversation");
        assert_eq!(l10n.text_count("chats-conversations", 3), "3 conversations");
    }

    #[test]
    fn language_tags_map_to_supported_translations() {
        assert_eq!(Language::from_locale("zh_CN.UTF-8"), Language::Zh);
        assert_eq!(Language::from_locale("zh-Hant-TW"), Language::Zh);
        assert_eq!(Language::from_locale("ja_JP.UTF-8"), Language::Ja);
        assert_eq!(Language::from_locale("en_GB.UTF-8"), Language::En);
        assert_eq!(Language::from_locale("de_DE.UTF-8"), Language::En);
        assert_eq!(Language::from_locale("C.UTF-8"), Language::En);
    }

    #[test]
    fn all_locales_define_the_same_keys() {
        fn keys(source: &str) -> std::collections::BTreeSet<&str> {
            source
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .filter_map(|line| line.split_once('=').map(|(key, _)| key.trim()))
                .filter(|key| !key.is_empty())
                .collect()
        }
        let base = keys(Language::En.source());
        for language in [Language::Zh, Language::Ja] {
            assert_eq!(base, keys(language.source()), "{}", language.code());
        }
    }

    #[test]
    fn notification_strings_are_translated() {
        let keys = [
            "settings-notifications",
            "notifications-direct-label",
            "notifications-contact-requests-label",
            "notifications-friend-sessions-label",
            "notifications-message-failed-title",
            "notifications-test-summary",
            "notifications-incident-title",
        ];
        for language in Language::ALL {
            let l10n = Localizer::new(language);
            for key in keys {
                assert_ne!(l10n.text(key), key, "{}: {key}", language.code());
            }
            assert!(
                l10n.text_with("notifications-session-body", &[("session", "Test")])
                    .contains("Test")
            );
        }
    }

    #[test]
    fn arguments_are_substituted() {
        let l10n = Localizer::new(Language::En);
        assert_eq!(
            l10n.text_with("contacts-request-banner", &[("name", "Mika")]),
            "Mika sent you a contact request."
        );
        assert_eq!(
            l10n.text_with("definitely-missing", &[("name", "Mika")]),
            "definitely-missing"
        );
        assert_eq!(
            Localizer::new(Language::Zh).text_count("time-minutes", 5),
            "5 分钟前"
        );
        assert_eq!(
            Localizer::new(Language::Ja).text_count("time-minutes", 5),
            "5 分前"
        );
    }
}
