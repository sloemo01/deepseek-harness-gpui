//! Both reasoning and the bundle form use the same eight Host plugin dictionaries.
#[path = "../../../../../crates/experimental/client-ui-cot-translation/src/units/u074a/locales.rs"]
#[allow(dead_code)]
pub(in crate::app) mod dictionary;
pub(super) use dictionary::lookup as get;

/// Copy keys the reasoning body reads.
pub(super) mod keys {
    /// "View translation" / "View original" toggle label.
    pub const VIEW_TRANSLATION: &str = "translation";
    pub const VIEW_ORIGINAL: &str = "original";
    pub const RETRY: &str = "retry";
    pub const FAILED: &str = "failed";
    pub const TRANSLATING: &str = "translating";
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_ui_prelude::Locale;

    /// The body's five keys exist in every oracle language.
    #[test]
    fn every_language_carries_every_reasoning_key() {
        let keys = [
            keys::VIEW_TRANSLATION,
            keys::VIEW_ORIGINAL,
            keys::RETRY,
            keys::FAILED,
            keys::TRANSLATING,
        ];
        for locale in Locale::ALL {
            for key in keys {
                let message = get(locale, key);
                assert!(!message.is_empty(), "{} {key}", locale.code());
                assert_ne!(message, key, "{} {key}", locale.code());
            }
        }
    }

    /// The English copy is the oracle's, verbatim.
    #[test]
    fn english_copy_is_the_oracle_copy() {
        assert_eq!(
            get(Locale::En, keys::VIEW_TRANSLATION),
            "View translation"
        );
        assert_eq!(
            get(Locale::En, keys::VIEW_ORIGINAL),
            "View original"
        );
        assert_eq!(
            get(Locale::En, keys::FAILED),
            "Translation failed. Showing the original."
        );
        assert_eq!(
            get(Locale::Zh, keys::FAILED),
            "翻译暂不可用，已显示原文"
        );
    }
}
