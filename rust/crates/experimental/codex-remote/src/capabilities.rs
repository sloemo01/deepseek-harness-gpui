//! The account's limits and a model's replacement, in the phone's words.
use serde_json::{Value, json};

const PLANS: &[&str] = &[
    "free", "go", "plus", "pro", "prolite", "promax", "team", "self_serve_business_prolite",
    "self_serve_business_usage_based", "business", "ent26", "enterprise_cbp_automation", "enterprise_cbp_usage_based",
    "enterprise", "edu", "edu_plus", "edu_pro", "unknown",
];
const REACHED: &[&str] = &[
    "rate_limit_reached", "workspace_owner_credits_depleted", "workspace_member_credits_depleted",
    "workspace_owner_usage_limit_reached", "workspace_member_usage_limit_reached",
];
const SAFE: f64 = 9_007_199_254_740_991.0;

fn decimal(value: &Value) -> Value {
    let plain = |text: &str| {
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        let text = text.strip_prefix('-').unwrap_or(text);
        text.split_once('.').map_or_else(|| digits(text), |(whole, part)| digits(whole) && digits(part))
    };
    value.as_str().filter(|text| plain(text)).map_or(Value::Null, |text| json!(text))
}
fn integer(value: &Value) -> Option<i64> {
    value.as_f64().filter(|n| n.fract() == 0.0 && (0.0..=SAFE).contains(n)).map(|n| n as i64)
}
fn percentage(value: &Value) -> Option<i64> {
    value.as_f64().filter(|n| (0.0..=100.0).contains(n)).map(|n| (n + 0.5).floor() as i64)
}

fn credits(value: &Value) -> Value {
    match value["unlimited"].as_bool() {
        Some(unlimited) => json!({ "hasCredits": true, "unlimited": unlimited, "balance": decimal(&value["balance"]) }),
        None => Value::Null,
    }
}
/// The phone needs all four figures: a missing reset is not zero.
fn individual(value: &Value) -> Value {
    let (limit, used) = (decimal(&value["limit"]), decimal(&value["used"]));
    match (limit.is_null() || used.is_null(), percentage(&value["remainingPercent"]), integer(&value["resetsAt"])) {
        (false, Some(remaining), Some(reset)) => {
            json!({ "limit": limit, "used": used, "remainingPercent": remaining, "resetsAt": reset })
        }
        _ => Value::Null,
    }
}
fn window(value: &Value) -> Value {
    let Some(used) = percentage(&value["usedPercent"]) else { return Value::Null };
    let minutes = value["windowSeconds"].as_f64().filter(|n| *n > 0.0).map(|n| (n / 60.0).round() as i64);
    json!({ "usedPercent": used, "windowDurationMins": minutes, "resetsAt": integer(&value["resetsAt"]) })
}

/// DSH's usage reading as the account snapshot the phone reads.
pub fn rate_limits(read: Option<&Value>) -> Value {
    let none = Value::Null;
    let value = read.unwrap_or(&none);
    let limits = value["rateLimits"].as_array().map_or(&[][..], Vec::as_slice);
    let main = limits.iter().position(|limit| limit["id"] == "codex").or((!limits.is_empty()).then_some(0));
    let snapshot = |at: Option<usize>| {
        let limit = at.map_or(&none, |at| &limits[at]);
        // Balances belong to the account's Codex limit, not to a review's or another one's.
        let account = at == main && (at.is_none() || limit["id"] == "codex");
        let known = |list: &[&str], text: &Value| list.contains(&text.as_str().unwrap_or("")).then(|| text.clone());
        json!({
            "limitId": limit["id"].as_str().unwrap_or("codex"), "limitName": limit["name"], "normalModelSlug": null,
            "primary": window(&limit["windows"][0]), "secondary": window(&limit["windows"][1]),
            "credits": if account { credits(&value["credits"]) } else { Value::Null },
            "individualLimit": if account { individual(&value["individualLimit"]) } else { Value::Null },
            "spendControlReached": value["spendControlReached"].as_bool(),
            "planType": if value["planType"].is_null() { Value::Null } else { known(PLANS, &value["planType"]).unwrap_or(json!("unknown")) },
            "rateLimitReachedType": known(REACHED, &value["rateLimitReachedType"]),
        })
    };
    let by_id = read.map(|_| {
        let entry = |(at, limit): (usize, &Value)| (limit["id"].as_str().unwrap_or("codex").to_owned(), snapshot(Some(at)));
        limits.iter().enumerate().map(entry).collect::<serde_json::Map<_, _>>()
    });
    json!({
        "ordinaryUsageAllowed": null, "rateLimits": snapshot(main), "rateLimitsByLimitId": by_id,
        // Only the count is known, so no row the phone could act on is made up.
        "rateLimitResetCredits": integer(&value["resetCredits"]["availableCount"])
            .map(|count| json!({ "availableCount": count, "credits": null })),
        "accountId": null, "rateLimitUpsell": null,
    })
}

/// The replacement DSH knows for a model, under the same name as the picker's.
pub fn upgrade(target: Option<&str>, retires_at: Option<i64>, key: impl Fn(&str) -> String) -> (Value, Value) {
    let Some(target) = target
        .filter(|text| !text.trim().is_empty() && text.encode_utf16().count() <= 256 && !text.chars().any(char::is_control))
    else {
        return (Value::Null, Value::Null);
    };
    let model = key(target);
    let info = json!({
        "model": model, "retirementAt": retires_at.filter(|at| *at > 0).map(|at| at / 1000),
        "upgradeCopy": null, "modelLink": null, "migrationMarkdown": null,
    });
    (json!(model), info)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reading() -> Value {
        json!({
            "planType": "pro", "spendControlReached": false,
            "rateLimits": [
                {"id": "codex", "windows": [{"usedPercent": 12.345, "windowSeconds": 604800, "resetsAt": 1800000000}]},
                {"id": "code_review", "name": "code_review", "windows": [{"usedPercent": 0, "windowSeconds": 604800}]},
            ],
            "credits": {"unlimited": false, "balance": "62959.9123456"},
            "individualLimit": {"limit": "100.25", "used": "0.25", "remainingPercent": 99.75, "resetsAt": 1800000000},
            "resetCredits": {"availableCount": 2, "credits": [{"title": "Reset"}]},
        })
    }
    #[test]
    fn balances_and_caps_reach_only_the_accounts_own_limit() {
        let value = rate_limits(Some(&reading()));
        let main = &value["rateLimits"];
        assert_eq!(main["credits"], json!({"hasCredits": true, "unlimited": false, "balance": "62959.9123456"}));
        assert_eq!(main["individualLimit"], json!({"limit": "100.25", "used": "0.25", "remainingPercent": 100, "resetsAt": 1800000000}));
        assert_eq!(main["primary"], json!({"usedPercent": 12, "windowDurationMins": 10080, "resetsAt": 1800000000}));
        assert_eq!(main["secondary"], Value::Null);
        assert_eq!(value["rateLimitResetCredits"], json!({"availableCount": 2, "credits": null}));
        let review = &value["rateLimitsByLimitId"]["code_review"];
        assert_eq!((&review["credits"], &review["individualLimit"]), (&Value::Null, &Value::Null));
        assert_eq!(review["primary"]["usedPercent"], 0);
        assert!(!value.to_string().contains("\"Reset\""));
        let mut only = reading();
        only["rateLimits"].as_array_mut().unwrap().remove(0);
        let value = rate_limits(Some(&only));
        assert_eq!((&value["rateLimits"]["limitId"], &value["rateLimits"]["credits"]), (&json!("code_review"), &Value::Null));
    }
    #[test]
    fn what_is_not_known_stays_null() {
        let absent = rate_limits(None);
        for key in ["credits", "individualLimit", "planType", "primary"] {
            assert_eq!(absent["rateLimits"][key], Value::Null, "{key}");
        }
        assert_eq!((&absent["rateLimitResetCredits"], &absent["rateLimitsByLimitId"]), (&Value::Null, &Value::Null));
        let mut partial = reading();
        partial["individualLimit"].as_object_mut().unwrap().remove("resetsAt");
        partial["credits"] = json!({"unlimited": true});
        let value = rate_limits(Some(&partial));
        assert_eq!(value["rateLimits"]["individualLimit"], Value::Null);
        assert_eq!(value["rateLimits"]["credits"], json!({"hasCredits": true, "unlimited": true, "balance": null}));
        let odd = rate_limits(Some(&json!({"rateLimits": [], "resetCredits": {"availableCount": 0}, "planType": "future", "rateLimitReachedType": "future"})));
        assert_eq!(odd["rateLimitResetCredits"]["availableCount"], 0);
        assert_eq!((&odd["rateLimits"]["planType"], &odd["rateLimits"]["rateLimitReachedType"]), (&json!("unknown"), &Value::Null));
        assert_eq!(rate_limits(Some(&json!({"resetCredits": {"availableCount": -1}})))["rateLimitResetCredits"], Value::Null);
    }
    #[test]
    fn a_replacement_keeps_its_provider() {
        let key = |model: &str| crate::paths::model_key("openai-codex", model);
        let (model, info) = upgrade(Some("gpt/new"), Some(1_800_000_000_123), key);
        assert_eq!((&model, &info["retirementAt"]), (&json!("openai-codex/gpt%2Fnew"), &json!(1_800_000_000)));
        assert_eq!(upgrade(Some("gpt-new"), None, key).1["retirementAt"], Value::Null);
        for bad in [None, Some(" "), Some("a\nb")] {
            assert_eq!(upgrade(bad, Some(1), key), (Value::Null, Value::Null));
        }
    }
}
