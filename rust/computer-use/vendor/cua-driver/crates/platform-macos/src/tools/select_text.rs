//! `set_value` with `select`: select a passage in an element's text, or put
//! the cursor beside it, without changing the text.

use std::time::Duration;

use serde_json::Value;

use crate::ax::bindings::{AXUIElementRef, copy_string_attr, kAXErrorSuccess, set_range_attr};

/// The UTF-16 `(location, length)` to select for `text` in `content`.
/// `options` may name the text around it as `prefix` and `suffix`, and as
/// `type` whether to select it (`text`) or put the cursor `cursor_before` or
/// `cursor_after` it.
fn range(content: &str, text: &str, options: &Value) -> Result<(usize, usize), String> {
    if text.is_empty() {
        return Err("value must be the text to select".into());
    }
    let part = |key: &str| options[key].as_str().unwrap_or_default();
    let (prefix, suffix) = (part("prefix"), part("suffix"));
    let passage = format!("{prefix}{text}{suffix}");
    let mut found = content
        .char_indices()
        .map(|(at, _)| at)
        .filter(|at| content[*at..].starts_with(&passage));
    let Some(at) = found.next() else {
        return Err("the element's text has no such passage".into());
    };
    if found.next().is_some() {
        return Err("the passage appears more than once; give more prefix or suffix".into());
    }
    let units = |text: &str| text.encode_utf16().count();
    let start = units(&content[..at + prefix.len()]);
    match options["type"].as_str().unwrap_or("text") {
        "text" => Ok((start, units(text))),
        "cursor_before" => Ok((start, 0)),
        "cursor_after" => Ok((start + units(text), 0)),
        other => Err(format!("unknown select type {other:?}")),
    }
}

/// Select, then read the selection back.
///
/// # Safety
/// `element` must be a live `AXUIElementRef`.
pub(super) unsafe fn select(
    element: AXUIElementRef,
    text: &str,
    options: &Value,
) -> Result<(), String> {
    let content =
        copy_string_attr(element, "AXValue").ok_or("the element has no text to select in")?;
    let (location, length) = range(&content, text, options)?;
    let set = set_range_attr(
        element,
        "AXSelectedTextRange",
        location as isize,
        length as isize,
    );
    if set != kAXErrorSuccess {
        return Err("the element does not let its selection be set".into());
    }
    // Web content applies it a moment later.
    for _ in 0..10 {
        if super::type_text::selected_range(element) == Some((location, length)) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("the application did not take the selection".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_passage_is_found_in_utf16_units_and_must_be_the_only_one() {
        let content = "é😀 to be or not to be";
        let at = |text: &str, options: Value| range(content, text, &options);
        assert_eq!(at("or", json!({})), Ok((10, 2)));
        assert_eq!(at("be", json!({ "prefix": "not to " })), Ok((20, 2)));
        assert_eq!(
            at("to", json!({ "suffix": " be or", "type": "cursor_before" })),
            Ok((4, 0))
        );
        assert_eq!(
            at("to", json!({ "suffix": " be or", "type": "cursor_after" })),
            Ok((6, 0))
        );
        assert!(at("be", json!({})).unwrap_err().contains("more than once"));
        assert!(at("maybe", json!({})).is_err());
        assert!(at("", json!({})).is_err());
        assert!(at("or", json!({ "type": "word" })).is_err());
    }
}
