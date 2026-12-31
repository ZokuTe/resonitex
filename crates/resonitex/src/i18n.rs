//! Fluent-based interface localization.
//!
//! Every visible string lives in `locales/<language>/main.ftl`. Parsed Fluent
//! bundles are cached process-wide per [`Language`], so constructing a
//! [`Localizer`] or switching language never reparses the FTL sources, while
//! each localizer keeps its own formatting cache and lazy English fallback.
//!
//! [`Localizer::display`] (and its `display_*` variants) streams a formatted
//! message directly into a [`std::fmt::Formatter`], avoiding the intermediate
//! `String` allocation of [`Localizer::text`] for widgets that accept `Display`.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use fluent_langneg::{NegotiationStrategy, negotiate_languages};
use unic_langid::LanguageIdentifier;

type Bundle = FluentBundle<FluentResource>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Zh,
    Ja,
}

impl Language {
    // Canonical list of supported languages, iterated by the localization tests; the settings picker lists them explicitly.
    #[allow(dead_code)]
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
            "c" | "posix" => return Self::En,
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
        detect_from(|key| std::env::var(key).ok(), sys_locale::get_locale())
    }

    #[cfg(test)]
    fn detect_from(lookup: impl Fn(&str) -> Option<String>, system: Option<String>) -> Self {
        let raw = locale_override(&lookup).or(system);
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

fn locale_override(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| lookup(key))
        .find(|value| !value.is_empty())
}

fn detect_from(lookup: impl Fn(&str) -> Option<String>, system: Option<String>) -> Language {
    let raw = locale_override(&lookup).or(system);
    Language::from_locale(raw.as_deref().unwrap_or("en"))
}

/// Parsed bundle shared by every localizer of the same language.
///
/// `fluent_bundle::concurrent::FluentBundle` is `Send + Sync`, so the three
/// bundles can be initialized lazily and read from parallel callers (and
/// parallel tests) without locks on the no-argument formatting path.
fn bundle_for(language: Language) -> &'static Bundle {
    static BUNDLES: [OnceLock<Bundle>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let slot = match language {
        Language::En => &BUNDLES[0],
        Language::Zh => &BUNDLES[1],
        Language::Ja => &BUNDLES[2],
    };
    slot.get_or_init(|| make_bundle(language))
}

pub struct Localizer {
    language: Language,
    bundle: &'static Bundle,
    fallback: OnceCell<&'static Bundle>,
    text_cache: RefCell<HashMap<String, String>>,
}

impl Localizer {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            bundle: bundle_for(language),
            fallback: OnceCell::new(),
            text_cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn text(&self, key: &str) -> String {
        if let Some(value) = self.text_cache.borrow().get(key).cloned() {
            return value;
        }
        let value = self.format(key, None);
        self.text_cache
            .borrow_mut()
            .insert(key.to_string(), value.clone());
        value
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

    /// A [`std::fmt::Display`] adapter for `key`, equivalent to [`text`](Self::text)
    /// without allocating a `String` for no-argument messages.
    #[allow(dead_code)] // Adopted by views in a follow-up pass.
    pub fn display<'a>(&'a self, key: &'a str) -> Localized<'a> {
        Localized {
            l10n: self,
            key,
            args: LocalizedArgs::None,
        }
    }

    /// A [`std::fmt::Display`] adapter equivalent to [`text_with`](Self::text_with).
    #[allow(dead_code)] // Adopted by views in a follow-up pass.
    pub fn display_with<'a>(
        &'a self,
        key: &'a str,
        args: &'a [(&'a str, &'a str)],
    ) -> Localized<'a> {
        Localized {
            l10n: self,
            key,
            args: LocalizedArgs::Str(args),
        }
    }

    /// A [`std::fmt::Display`] adapter equivalent to [`text_count`](Self::text_count).
    #[allow(dead_code)] // Adopted by views in a follow-up pass.
    pub fn display_count<'a>(&'a self, key: &'a str, count: u64) -> Localized<'a> {
        Localized {
            l10n: self,
            key,
            args: LocalizedArgs::Count(count),
        }
    }

    /// A [`std::fmt::Display`] adapter equivalent to [`text_map`](Self::text_map).
    #[allow(dead_code)] // Adopted by views in a follow-up pass.
    pub fn display_map<'a>(
        &'a self,
        key: &'a str,
        args: &'a HashMap<String, String>,
    ) -> Localized<'a> {
        Localized {
            l10n: self,
            key,
            args: LocalizedArgs::Map(args),
        }
    }

    fn fallback_bundle(&self) -> &'static Bundle {
        self.fallback.get_or_init(|| bundle_for(Language::En))
    }

    fn format(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(value) = format_in(self.bundle, key, args) {
            return value;
        }
        if self.language != Language::En
            && let Some(value) = format_in(self.fallback_bundle(), key, args)
        {
            return value;
        }
        key.to_string()
    }

    #[allow(dead_code)] // Adopted by views in a follow-up pass.
    fn write(
        &self,
        key: &str,
        args: Option<&FluentArgs<'_>>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        if let Some(result) = write_in(self.bundle, key, args, f) {
            return result;
        }
        if self.language != Language::En
            && let Some(result) = write_in(self.fallback_bundle(), key, args, f)
        {
            return result;
        }
        f.write_str(key)
    }
}

#[allow(dead_code)] // Adopted by views in a follow-up pass.
enum LocalizedArgs<'a> {
    None,
    Str(&'a [(&'a str, &'a str)]),
    Count(u64),
    Map(&'a HashMap<String, String>),
}

/// Streaming display of a localized message.
///
/// Its output matches [`Localizer::text`], [`Localizer::text_with`],
/// [`Localizer::text_count`] and [`Localizer::text_map`] exactly, including
/// the fallback to English and then to the message id.
#[allow(dead_code)] // Adopted by views in a follow-up pass.
pub struct Localized<'a> {
    l10n: &'a Localizer,
    key: &'a str,
    args: LocalizedArgs<'a>,
}

impl fmt::Display for Localized<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.args {
            LocalizedArgs::None => self.l10n.write(self.key, None, f),
            LocalizedArgs::Str(args) => {
                let mut fluent = FluentArgs::new();
                for (name, value) in args {
                    fluent.set(*name, *value);
                }
                self.l10n.write(self.key, Some(&fluent), f)
            }
            LocalizedArgs::Count(count) => {
                let mut fluent = FluentArgs::new();
                fluent.set("count", count as i64);
                self.l10n.write(self.key, Some(&fluent), f)
            }
            LocalizedArgs::Map(args) => {
                let mut fluent = FluentArgs::new();
                for (name, value) in args {
                    fluent.set(name.as_str(), value.as_str());
                }
                self.l10n.write(self.key, Some(&fluent), f)
            }
        }
    }
}

fn make_bundle(language: Language) -> Bundle {
    let locale: LanguageIdentifier = language
        .locale()
        .parse()
        .unwrap_or_else(|_| "en-US".parse().expect("static locale"));
    let mut bundle = FluentBundle::new_concurrent(vec![locale]);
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

fn format_in(bundle: &Bundle, key: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    let message = bundle.get_message(key)?;
    let pattern = message.value()?;
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        tracing::warn!(%key, ?errors, "Fluent format error");
    }
    Some(value.into_owned())
}

#[allow(dead_code)] // Adopted by views in a follow-up pass.
fn write_in(
    bundle: &Bundle,
    key: &str,
    args: Option<&FluentArgs<'_>>,
    f: &mut fmt::Formatter<'_>,
) -> Option<fmt::Result> {
    let message = bundle.get_message(key)?;
    let pattern = message.value()?;
    let mut errors = Vec::new();
    let result = bundle.write_pattern(f, pattern, args, &mut errors);
    if !errors.is_empty() {
        tracing::warn!(%key, ?errors, "Fluent format error");
    }
    Some(result)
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
    fn fallback_stays_lazy_for_english_and_translated_hits() {
        let en = Localizer::new(Language::En);
        assert_eq!(en.text("app-name"), "Resonitex");
        assert_eq!(en.text("definitely-missing"), "definitely-missing");
        assert!(en.fallback.get().is_none());

        for language in [Language::Zh, Language::Ja] {
            let l10n = Localizer::new(language);
            assert!(l10n.fallback.get().is_none());
            assert!(l10n.bundle.get_message("app-name").is_some());
            assert_ne!(l10n.text("app-name"), "app-name");
            assert!(l10n.fallback.get().is_none(), "{}", language.code());
        }
    }

    #[test]
    fn missing_key_initializes_fallback_and_returns_key() {
        for language in [Language::Zh, Language::Ja] {
            let l10n = Localizer::new(language);
            assert!(l10n.fallback.get().is_none());
            assert_eq!(l10n.text("definitely-missing"), "definitely-missing");
            assert!(l10n.fallback.get().is_some(), "{}", language.code());
            assert_eq!(l10n.text("app-name"), "Resonitex");
            assert_eq!(
                l10n.text_with("definitely-missing", &[("name", "Mika")]),
                "definitely-missing"
            );
        }

        let mut empty = FluentBundle::new_concurrent(vec!["zh-CN".parse().unwrap()]);
        empty.set_use_isolating(false);
        let empty: &'static Bundle = Box::leak(Box::new(empty));
        let l10n = Localizer {
            language: Language::Zh,
            bundle: empty,
            fallback: OnceCell::new(),
            text_cache: RefCell::new(HashMap::new()),
        };
        assert_eq!(l10n.text("app-name"), "Resonitex");
        assert!(l10n.fallback.get().is_some());
        assert_eq!(
            l10n.text_with("contacts-request-banner", &[("name", "Mika")]),
            "Mika sent you a contact request."
        );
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
        assert_eq!(Language::from_locale("C"), Language::En);
        assert_eq!(Language::from_locale("POSIX"), Language::En);
        assert_eq!(Language::from_locale("C.UTF-8"), Language::En);
        assert_eq!(Language::from_locale("POSIX.UTF-8"), Language::En);
    }

    fn lookup_from<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_string())
        }
    }

    #[test]
    fn locale_override_uses_first_non_empty_variable() {
        let env = [
            ("LC_ALL", ""),
            ("LC_MESSAGES", "ja_JP.UTF-8"),
            ("LANG", "zh_CN.UTF-8"),
        ];
        assert_eq!(
            locale_override(lookup_from(&env)).as_deref(),
            Some("ja_JP.UTF-8")
        );
        let env = [("LC_ALL", ""), ("LC_MESSAGES", ""), ("LANG", "zh_CN.UTF-8")];
        assert_eq!(
            locale_override(lookup_from(&env)).as_deref(),
            Some("zh_CN.UTF-8")
        );
        let env: [(&str, &str); 0] = [];
        assert_eq!(locale_override(lookup_from(&env)), None);
    }

    #[test]
    fn locale_precedence_and_c_locale_fall_back() {
        let system = Some("ja_JP.UTF-8".to_string());

        let env = [("LC_ALL", "C"), ("LANG", "zh_CN")];
        assert_eq!(
            Language::detect_from(lookup_from(&env), system.clone()),
            Language::En
        );

        let env = [("LC_ALL", ""), ("LANG", "zh_CN")];
        assert_eq!(
            Language::detect_from(lookup_from(&env), system.clone()),
            Language::Zh
        );

        let env = [("LC_MESSAGES", "C"), ("LANG", "ja_JP.UTF-8")];
        assert_eq!(
            Language::detect_from(lookup_from(&env), system.clone()),
            Language::En
        );

        let env = [("LC_ALL", ""), ("LC_MESSAGES", ""), ("LANG", "ja_JP")];
        assert_eq!(
            Language::detect_from(lookup_from(&env), system.clone()),
            Language::Ja
        );

        let env = [("LC_ALL", ""), ("LC_MESSAGES", ""), ("LANG", "")];
        assert_eq!(
            Language::detect_from(lookup_from(&env), system),
            Language::Ja
        );

        let env: [(&str, &str); 0] = [];
        assert_eq!(
            Language::detect_from(lookup_from(&env), Some("zh_CN".to_string())),
            Language::Zh
        );
        assert_eq!(Language::detect_from(lookup_from(&env), None), Language::En);
    }

    #[test]
    fn translations_are_complete() {
        let translations = cpui::i18n::Translations::new()
            .add("en", include_str!("../locales/en/main.ftl"))
            .add("zh-CN", include_str!("../locales/zh-CN/main.ftl"))
            .add("ja", include_str!("../locales/ja/main.ftl"));
        assert_eq!(translations.check(), Vec::<String>::new());
    }

    fn leaked_localizer(language: Language, source: &str) -> Localizer {
        let mut bundle =
            FluentBundle::new_concurrent(vec![language.locale().parse().expect("static locale")]);
        bundle.set_use_isolating(false);
        let resource = match FluentResource::try_new(source.to_string()) {
            Ok(resource) => resource,
            Err((resource, errors)) => {
                panic!("test FTL failed to parse: {errors:?}\n{resource:?}");
            }
        };
        bundle
            .add_resource(resource)
            .expect("test FTL has no duplicate messages");
        let bundle: &'static Bundle = Box::leak(Box::new(bundle));
        Localizer {
            language,
            bundle,
            fallback: OnceCell::new(),
            text_cache: RefCell::new(HashMap::new()),
        }
    }

    #[test]
    fn parsed_bundles_are_shared_per_language() {
        let zh_a = Localizer::new(Language::Zh);
        let zh_b = Localizer::new(Language::Zh);
        let en = Localizer::new(Language::En);
        let ja = Localizer::new(Language::Ja);
        assert!(std::ptr::eq(zh_a.bundle, zh_b.bundle));
        assert!(std::ptr::eq(zh_a.bundle, bundle_for(Language::Zh)));
        assert!(!std::ptr::eq(zh_a.bundle, en.bundle));
        assert!(!std::ptr::eq(zh_a.bundle, ja.bundle));
    }

    #[test]
    fn display_matches_text_across_languages() {
        let mut map = HashMap::new();
        map.insert("name".to_string(), "Mika".to_string());

        for language in Language::ALL {
            let l10n = Localizer::new(language);
            for key in ["app-name", "settings-title", "chats-none-selected"] {
                assert_eq!(
                    l10n.display(key).to_string(),
                    l10n.text(key),
                    "{}: {key}",
                    language.code()
                );
            }

            assert_eq!(
                l10n.display_with("contacts-request-banner", &[("name", "Mika")])
                    .to_string(),
                l10n.text_with("contacts-request-banner", &[("name", "Mika")]),
                "{}: with",
                language.code()
            );
            assert_eq!(
                l10n.display_map("contacts-request-banner", &map)
                    .to_string(),
                l10n.text_map("contacts-request-banner", &map),
                "{}: map",
                language.code()
            );
            assert_eq!(
                l10n.display_with("contacts-request-banner", &[])
                    .to_string(),
                l10n.text_with("contacts-request-banner", &[]),
                "{}: missing arg",
                language.code()
            );

            for count in [0, 1, 3, 5] {
                for key in ["time-minutes", "chats-conversations"] {
                    assert_eq!(
                        l10n.display_count(key, count).to_string(),
                        l10n.text_count(key, count),
                        "{}: {key} {count}",
                        language.code()
                    );
                }
            }

            assert_eq!(
                l10n.display("definitely-missing").to_string(),
                l10n.text("definitely-missing"),
                "{}: missing key",
                language.code()
            );
            assert_eq!(
                l10n.display_with("definitely-missing", &[("name", "Mika")])
                    .to_string(),
                l10n.text_with("definitely-missing", &[("name", "Mika")]),
                "{}: missing key with args",
                language.code()
            );

            // Also verify direct use in format_args!, as widgets do.
            assert_eq!(
                format!("{}", l10n.display("app-name")),
                l10n.text("app-name")
            );
        }
    }

    #[test]
    fn display_falls_back_to_english_lazily() {
        for language in [Language::Zh, Language::Ja] {
            let l10n = leaked_localizer(language, "only-zh = 只有中文\n");
            assert!(l10n.fallback.get().is_none());
            assert_eq!(l10n.display("only-zh").to_string(), "只有中文");
            assert!(l10n.fallback.get().is_none());

            assert_eq!(l10n.display("app-name").to_string(), "Resonitex");
            assert!(std::ptr::eq(
                *l10n.fallback.get().expect("fallback initialized"),
                bundle_for(Language::En)
            ));
            assert_eq!(
                l10n.display_with("contacts-request-banner", &[("name", "Mika")])
                    .to_string(),
                "Mika sent you a contact request."
            );
            assert_eq!(l10n.display("still-missing").to_string(), "still-missing");
        }
    }

    #[test]
    fn display_preserves_escaping_and_special_argument_text() {
        let l10n = leaked_localizer(
            Language::En,
            "escaped = { \"Value: \\\"quoted\\\" \\\\ backslash \\u5bd2\" }\n",
        );
        let expected = "Value: \"quoted\" \\ backslash 寒";
        assert_eq!(l10n.text("escaped"), expected);
        assert_eq!(l10n.display("escaped").to_string(), expected);

        let special = "Mika {braced} \\ \"quoted\" <&>";
        for language in Language::ALL {
            let l10n = Localizer::new(language);
            assert_eq!(
                l10n.display_with("contacts-request-banner", &[("name", special)])
                    .to_string(),
                l10n.text_with("contacts-request-banner", &[("name", special)]),
                "{}",
                language.code()
            );
        }
    }

    #[test]
    fn display_works_across_parallel_threads() {
        let handles: Vec<_> = Language::ALL
            .into_iter()
            .map(|language| {
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        let l10n = Localizer::new(language);
                        assert_eq!(l10n.display("app-name").to_string(), "Resonitex");
                        assert_eq!(
                            l10n.display_with("contacts-request-banner", &[("name", "Mika")])
                                .to_string(),
                            l10n.text_with("contacts-request-banner", &[("name", "Mika")])
                        );
                        assert_eq!(
                            l10n.display_count("chats-conversations", 3).to_string(),
                            l10n.text_count("chats-conversations", 3)
                        );
                        assert_eq!(
                            l10n.display("definitely-missing").to_string(),
                            "definitely-missing"
                        );
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("parallel localizer thread panicked");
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
    fn text_caches_translations_without_caching_formatted_arguments() {
        let l10n = Localizer::new(Language::En);
        assert_eq!(l10n.text_cache.borrow().len(), 0);
        assert_eq!(l10n.text("app-name"), "Resonitex");
        assert_eq!(l10n.text_cache.borrow().len(), 1);
        assert_eq!(l10n.text("app-name"), "Resonitex");
        assert_eq!(l10n.text_cache.borrow().len(), 1);

        assert_eq!(l10n.text("definitely-missing"), "definitely-missing");
        assert_eq!(l10n.text("definitely-missing"), "definitely-missing");
        assert_eq!(l10n.text_cache.borrow().len(), 2);

        let before = l10n.text_cache.borrow().len();
        assert_eq!(
            l10n.text_with("contacts-request-banner", &[("name", "Mika")]),
            "Mika sent you a contact request."
        );
        assert_eq!(
            l10n.text_with("contacts-request-banner", &[("name", "Ana")]),
            "Ana sent you a contact request."
        );
        assert_eq!(l10n.text_cache.borrow().len(), before);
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
