//! Shared with the native settings card, without the Host translator dependency.
/// Provider spellings in the same order as `PROVIDER_PREFERENCES`.
pub const PROVIDER_PREFERENCE_NAMES: [&str; 4] =
    ["bing", "google", "deepseek-account", "deepseek-official"];

/// Exact Rust interpretation of `LANGUAGE_PREFERENCE_PATTERN`.
pub fn valid_language_preference(value: &str) -> bool {
    if value == "auto" {
        return true;
    }
    let mut parts = value.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(2..=8).contains(&first.len()) || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    parts.all(|part| {
        (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// Whether the string names one explicit preference choice. `llm` is the
/// selected model, which the packages offer in place of the two DeepSeek names.
pub fn valid_provider(value: &str) -> bool {
    value == "llm" || PROVIDER_PREFERENCE_NAMES.contains(&value)
}
