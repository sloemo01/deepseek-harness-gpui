//! The person's choice of the model that writes chat titles. Without one, a
//! chat's title is written by the model of that chat.

use serde_json::Value;

/// The settings namespace, under the name of the original's preference row.
pub(crate) const NAMESPACE: &str = "auxiliary-model-session-title";

/// A model named for the titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TitleChoice {
    pub provider: String,
    pub model: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub effort: Option<String>,
}

/// The saved choice; `None` for the chat's own model.
pub(crate) fn choice(saved: &Value) -> Option<TitleChoice> {
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    Some(TitleChoice {
        provider: text(&saved["model"]["provider"])?,
        model: text(&saved["model"]["model"])?,
        effort: text(&saved["reasoningEffort"]),
    })
}

#[cfg(test)]
pub(crate) fn validate(next: &Value) -> Result<(), String> {
    validate_task(NAMESPACE, next)
}

/// A task's own row, under its namespace.
pub(crate) fn validate_task(namespace: &str, next: &Value) -> Result<(), String> {
    let model = &next["model"];
    let named = choice(next).is_some() && model.as_object().is_some_and(|model| model.len() == 2);
    if !(model.is_null() || model == "primary" || model == "auxiliary" || named) {
        return Err(format!(
            "{namespace}.model must be \"primary\", \"auxiliary\" or a provider and a model"
        ));
    }
    validate_effort(namespace, next)
}

pub(crate) fn validate_effort(namespace: &str, next: &Value) -> Result<(), String> {
    let effort = &next["reasoningEffort"];
    if !(effort.is_null() || effort.as_str().is_some_and(|effort| !effort.is_empty())) {
        return Err(format!("{namespace}.reasoningEffort must be a text"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_named_model_replaces_the_model_of_the_chat() {
        for saved in [
            json!({}),
            json!({ "model": "primary" }),
            json!({ "model": { "provider": "p" } }),
            Value::Null,
        ] {
            assert_eq!(choice(&saved), None, "{saved}");
        }
        let saved = json!({ "model": { "provider": "p", "model": "m" }, "reasoningEffort": "low" });
        let expected = TitleChoice {
            provider: "p".into(),
            model: "m".into(),
            effort: Some("low".into()),
        };
        assert_eq!(choice(&saved), Some(expected));
    }

    #[test]
    fn a_half_named_model_is_not_saved() {
        assert!(validate(&json!({})).is_ok());
        assert!(validate(&json!({ "model": "primary" })).is_ok());
        assert!(validate(&json!({ "model": { "provider": "p", "model": "m" } })).is_ok());
        assert!(validate(&json!({ "model": { "provider": "p" } })).is_err());
        assert!(validate(&json!({ "model": "automatic" })).is_err());
        assert!(validate(&json!({ "reasoningEffort": 1 })).is_err());
    }
}
