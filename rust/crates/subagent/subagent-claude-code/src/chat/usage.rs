//! How much of its plan the signed-in account has used, as Claude Code tells it.
//! Asking sends nothing to Anthropic's models.

use std::time::Duration;

use dsh_prelude::{futures::future::BoxFuture, serde::Serialize};
use dsh_prelude::serde_json::Value;

use super::{
    about::{alone, ask},
    process::Process,
    session::Place,
    wire,
};

/// Claude Code asks Anthropic for the figures.
const ANSWER: Duration = Duration::from_secs(30);
pub(super) const LIVE_ANSWER: Duration = Duration::from_secs(5);

/// A question to the program already answering the chat. Nothing is sent
/// unless the host needs a new reading and polls the request.
pub type Request = BoxFuture<'static, Result<Option<Vec<Window>>, String>>;

/// A stretch of time, or an amount of money, that the account can use up.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct Window {
    pub kind: Kind,
    /// The model it counts for. `None` for all of them.
    pub model: Option<String>,
    /// The used part in percent.
    pub used: f64,
    /// When it starts again, in the form of ISO 8601.
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub enum Kind {
    /// Five hours from the first message.
    Session,
    Week,
    /// What the account may pay in a month beyond its plan.
    Spend,
}

/// `None` when the account has no plan with limits, as with an API key.
pub async fn usage(place: Place) -> Result<Option<Vec<Window>>, String> {
    let start = alone(place);
    let (process, mut messages) = Process::start(&start).map_err(|error| error.to_string())?;
    let answer = async {
        ask(&process, &mut messages, wire::initialize).await?;
        ask(&process, &mut messages, wire::usage).await
    };
    let answer = tokio::time::timeout(ANSWER, answer).await;
    process.finish().await;
    let answer = answer.unwrap_or_else(|_| Err("Claude Code did not answer.".to_owned()))?;
    from_answer(&answer)
}

pub(super) fn from_answer(answer: &Value) -> Result<Option<Vec<Window>>, String> {
    if answer["rate_limits_available"] == false {
        return Ok(None);
    }
    let limits = &answer["rate_limits"];
    if answer["rate_limits_available"] != true || !limits.is_object() {
        return Err("Claude Code could not read the usage.".to_owned());
    }
    Ok(Some(read(limits)))
}

fn read(limits: &Value) -> Vec<Window> {
    let window = |kind, model: Option<&str>, value: &Value| {
        Some(Window {
            kind,
            model: model.map(str::to_owned),
            used: value["utilization"].as_f64()?.clamp(0., 100.),
            resets_at: value["resets_at"].as_str().map(str::to_owned),
        })
    };
    let models = limits["model_scoped"].as_array().into_iter().flatten();
    let of_models = models.filter_map(|value| {
        let name = value["display_name"].as_str()?;
        window(Kind::Week, Some(name), value)
    });
    let spend = spent(limits).map(|used| Window {
        kind: Kind::Spend,
        model: None,
        used: used.clamp(0., 100.),
        resets_at: None,
    });
    let session = window(Kind::Session, None, &limits["five_hour"]);
    let week = window(Kind::Week, None, &limits["seven_day"]);
    let all = session.into_iter().chain(week);
    all.chain(of_models).chain(spend).collect()
}

/// The used part of the monthly amount in percent, where the account has one.
fn spent(limits: &Value) -> Option<f64> {
    let part = |used: &Value, limit: &Value| {
        let limit = limit.as_f64().filter(|limit| *limit > 0.)?;
        Some(used.as_f64()? / limit * 100.)
    };
    let spend = &limits["spend"];
    let (used, limit) = (&spend["used"], &spend["limit"]);
    let alike = |key: &str| !used[key].is_null() && used[key] == limit[key];
    let exact = || {
        (spend["enabled"] == true && alike("currency") && alike("exponent"))
            .then(|| part(&used["amount_minor"], &limit["amount_minor"]))
            .flatten()
    };
    let extra = &limits["extra_usage"];
    let rough = || {
        let part = part(&extra["used_credits"], &extra["monthly_limit"]);
        part.or(extra["utilization"].as_f64())
            .filter(|_| extra["is_enabled"] == true)
    };
    exact().or_else(rough)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::process::tests::place;
    use dsh_prelude::serde_json::json;

    /// Answers the start, and the question for the usage with `answer`.
    fn script(answer: &str) -> String {
        format!(
            r#"
            say() {{ printf '{{"type":"control_response","response":{{"request_id":"sdk-%s",%s}}}}\n' "$1" "$2"; }}
            read -r line; say 1 '"subtype":"success","response":{{}}'
            read -r line; echo "$line" > asked; say 2 '{answer}'
            read -r line"#
        )
    }

    async fn usage_of(answer: &str) -> (Result<Option<Vec<Window>>, String>, String) {
        let folder = tempfile::tempdir().unwrap();
        let usage = usage(place(folder.path(), &script(answer))).await;
        let asked = std::fs::read_to_string(folder.path().join("asked")).unwrap();
        (usage, asked)
    }

    #[tokio::test]
    async fn claude_code_tells_the_usage_without_reading_old_chats() {
        let (usage, asked) = usage_of(
            r#""subtype":"success","response":{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":42,"resets_at":"2026-12-28T03:00:00Z"}}}"#,
        )
        .await;
        let session = Window {
            kind: Kind::Session,
            model: None,
            used: 42.,
            resets_at: Some("2026-12-28T03:00:00Z".to_owned()),
        };
        assert_eq!(usage, Ok(Some(vec![session])));
        // Otherwise it reads every chat it keeps on this computer.
        assert!(asked.contains(r#""skip_behaviors":true"#), "{asked}");
    }

    #[tokio::test]
    async fn an_account_without_a_plan_is_no_failure() {
        let none =
            r#""subtype":"success","response":{"rate_limits_available":false,"rate_limits":null}"#;
        assert_eq!(usage_of(none).await.0, Ok(None));
        let unread =
            r#""subtype":"success","response":{"rate_limits_available":true,"rate_limits":null}"#;
        assert!(usage_of(unread).await.0.is_err());
        let unknown = r#""subtype":"error","error":"Unsupported control request"#;
        assert!(usage_of(&format!("{unknown}\"")).await.0.is_err());
    }

    #[test]
    fn every_limit_of_the_plan_is_listed_once() {
        let mut limits = json!({
            "five_hour": { "utilization": 4, "resets_at": null },
            "seven_day": { "utilization": 131, "resets_at": "2026-12-30T09:00:00Z" },
            "seven_day_oauth_apps": null,
            "model_scoped": [
                { "display_name": "Fable", "utilization": 9, "resets_at": null },
                { "display_name": "Unknown", "utilization": null, "resets_at": null },
            ],
            "extra_usage": { "is_enabled": true, "monthly_limit": 5000, "used_credits": 1250, "utilization": 24 },
        });
        let listed = |limits: &Value| {
            let windows = read(limits).into_iter();
            let listed = windows.map(|window| (window.kind, window.model, window.used));
            listed.collect::<Vec<_>>()
        };
        let mut expected = vec![
            (Kind::Session, None, 4.),
            (Kind::Week, None, 100.),
            (Kind::Week, Some("Fable".to_owned()), 9.),
            (Kind::Spend, None, 25.),
        ];
        assert_eq!(listed(&limits), expected);

        let amount = |minor: u32, currency: &str| json!({ "amount_minor": minor, "currency": currency, "exponent": 2 });
        limits["spend"] =
            json!({ "enabled": true, "used": amount(10, "EUR"), "limit": amount(100, "EUR") });
        expected[3].2 = 10.;
        assert_eq!(listed(&limits), expected);
        // Amounts of two currencies say nothing about each other.
        limits["spend"]["used"] = amount(10, "USD");
        limits["extra_usage"]["is_enabled"] = json!(false);
        assert_eq!(listed(&limits), expected[..3]);
    }
}
