//! Profile defaults and session-only choices (settings-contract.js:29–46,145–157;
//! session-preferences.js:6–12,56–117). The host serializes settings writes.
use crate::{
    catalog::Model,
    request::Preferences,
    tools::{IMAGE_MODELS, image_quality},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const NS: &str = "codex-subscription";
fn slot(session: &str) -> String {
    format!("{:x}", Sha256::digest(session.as_bytes()))
}
fn choice<'a>(v: &'a Value, key: &str, choices: &[&str], fallback: &'a str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| choices.contains(s))
        .unwrap_or(fallback)
}
const SPEED: &[&str] = &["standard", "fast", "ultrafast"];
const DETAIL: &[&str] = &["default", "low", "medium", "high"];
const CONNECTORS: &[&str] = &["off", "read", "ask", "write"];
const ACCOUNT_ID: usize = 128;
pub const VOICES: &[&str] = &[
    "cove", "juniper", "maple", "spruce", "ember", "vale", "breeze", "arbor", "sol", "aube", "bubbie", "haetsal", "hanul",
    "himari", "leher", "miko", "neer", "porto", "rindo", "rio", "rivage", "selva", "sonna", "tinta", "viola",
];
pub const VOICE_LANGUAGES: &[&str] = &["auto", "zh", "en", "ja", "ko", "es", "fr", "de", "pt", "ru"];
const SHORTCUT: &[&str] = &["off", "icon", "hover", "label"];

// capability-settings.js:10–20,58–62
pub(crate) fn valid_key(key: &str) -> bool {
    (1..=96).contains(&key.len())
        && key
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b))
        && !matches!(key, "constructor" | "prototype" | "__proto__")
}
/// Page-reading sources in the order to try (fetch-order.js:10–37).
pub(crate) fn order(v: &Value) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for id in v
        .as_array()
        .filter(|list| (1..=100).contains(&list.len()))?
    {
        let id = id.as_str().filter(|id| {
            (1..=256).contains(&id.len())
                && id.trim() == *id
                && !id.chars().any(char::is_control)
                && !matches!(
                    *id,
                    "__stop__"
                        | "codex-subscription-fetch-fallback"
                        | "codex-subscription-fetch-chain"
                )
        })?;
        if out.iter().any(|seen| seen == id) {
            return None;
        }
        out.push(id.to_owned());
    }
    Some(out)
}
fn model_id(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id.as_bytes()[0].is_ascii_lowercase()
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}
/// Models left out of pickers (settings-contract.js:116-118). `None` refuses a
/// list that repeats an id or holds something else.
fn hidden(v: &Value) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    for id in v.as_array().filter(|list| list.len() <= 100)? {
        let id = id.as_str().filter(|id| model_id(id))?;
        if out.contains(&id) {
            return None;
        }
        out.push(id);
    }
    Some(out)
}
/// Custom context sizes, with those an older version saved one by one
/// (settings-contract.js:89-95, index.js:279-285).
fn saved_budgets(profile: &Value) -> Value {
    let mut sizes = match &profile["customContextModels"] {
        saved if budgets(saved) => saved.clone(),
        _ => json!({}),
    };
    for (model, field) in [
        ("gpt-5.4", "customContextGpt54"),
        ("gpt-5.4-mini", "customContextGpt54Mini"),
        ("gpt-5.5", "customContextGpt55"),
        ("gpt-5.6", "customContextGpt56"),
        ("gpt-6-astra", "customContextGpt6Astra"),
    ] {
        if sizes[model].is_null()
            && let Some(size) = profile[field].as_u64().filter(|n| (1..=16_000_000).contains(n))
        {
            sizes[model] = json!(size);
        }
    }
    if let Some(sizes) = sizes.as_object_mut() {
        sizes.retain(|_, size| !size.is_null());
    }
    sizes
}
fn budgets(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        o.len() <= 64
            && o.iter().all(|(k, n)| {
                valid_key(k) && n.as_u64().is_some_and(|v| (1..=16_000_000).contains(&v))
            })
    })
}
pub fn status(profile: &Value, session: Option<&str>) -> Value {
    let speed = choice(profile, "speedMode", SPEED, "standard");
    let detail = choice(profile, "outputVerbosity", DETAIL, "default");
    let saved = session.and_then(|id| profile.get("sessions")?.get(slot(id)));
    let current = saved
        .or_else(|| session.and_then(|_| profile.get("legacyDefaults")))
        .unwrap_or(&Value::Null);
    let model = choice(profile, "imageModel", IMAGE_MODELS, IMAGE_MODELS[0]);
    json!({"speedMode":choice(current,"speedMode",&["default","standard","fast","ultrafast"],speed),
        "defaultSpeed":speed,"outputVerbosity":choice(current,"outputVerbosity",DETAIL,detail),
        "contextMode":choice(profile,"contextMode",&["standard","extended","custom"],"standard"),
        "customContextModels":saved_budgets(profile),
        "disabledModels":hidden(&profile["disabledModels"]).unwrap_or_default(),
        "imageShortcut":profile["imageShortcut"].as_bool().unwrap_or(true),
        "searchDomains":crate::tools::domains(&profile["searchDomains"]).unwrap_or_default(),
        "searchMode":choice(profile,"searchMode",&["live","cached","disabled"],"live"),
        "imageGeneration":profile["imageGeneration"].as_bool().unwrap_or(true),
        "imageEditing":profile["imageEditing"].as_bool().unwrap_or(true),
        "imageSketch":profile["imageSketch"].as_bool().unwrap_or(false),
        "imageSketchAgent":profile["imageSketchAgent"].as_bool().unwrap_or(false),
        "imageViewer":profile["imageViewer"].as_bool().unwrap_or(true),
        "imageAnnotations":profile["imageAnnotations"].as_bool().unwrap_or(true),
        "imageModel":model,"imageQuality":profile["imageQuality"].as_str().filter(|q|image_quality(model,q)).unwrap_or("auto"),
        "reasoningSummary":choice(profile,"reasoningSummary",&["auto","concise","detailed","none"],"auto"),
        "inputImageDetail":choice(profile,"inputImageDetail",&["auto","low","high","original"],"auto"),
        "defaultReasoningEffort":choice(profile,"defaultReasoningEffort",&["auto","off","minimal","low","medium","high","xhigh","max","ultra"],"auto"),
        "streamIdleTimeoutMinutes":profile["streamIdleTimeoutMinutes"].as_u64().filter(|n|matches!(n,2|5|10|20|30)).unwrap_or(10),
        "autoQuotaRetry":profile["autoQuotaRetry"].as_bool().unwrap_or(false),
        "accountFailover":profile["accountFailover"].as_bool().unwrap_or(false),
        "reasoningCache":match &profile["reasoningCache"] {
            Value::Null=>"on",
            value if value=="on"||value=="sol"=>"on",
            _=>"off",
        },
        "compactionMode":choice(profile,"compactionMode",&["dsh","cloud"],"dsh"),
        "connectionMode":choice(profile,"connectionMode",&["sse","websocket"],"sse"),
        "remoteControl":choice(profile,"remoteControl",&["off","on"],"off"),
        "voiceCall":choice(profile,"voiceCall",&["off","on"],"off"),
        "voiceVoice":choice(profile,"voiceVoice",VOICES,"cove"),
        "voiceLanguage":choice(profile,"voiceLanguage",VOICE_LANGUAGES,"auto"),
        "composerPredictions":choice(profile,"composerPredictions",&["off","on"],"off"),
        "subagentBackend":choice(profile,"subagentBackend",&["dsh","codex"],"dsh"),
        "subagentDefaultModel":profile["subagentDefaultModel"].as_str().filter(|id|model_id(id)).unwrap_or_default(),
        "subagentDefaultEffort":choice(profile,"subagentDefaultEffort",&crate::subtasks::EFFORTS,"auto"),
        "reviewModel":choice(profile,"reviewModel",&["session","official"],"session"),
        "connectors":choice(profile,"connectors",CONNECTORS,"off"),
        "connectorAccount":profile["connectorAccount"].as_str().filter(|s|s.len()<=ACCOUNT_ID).unwrap_or_default(),
        "otherModels":choice(profile,"otherModels",&["on","off"],"on"),
        "retryPolicy":choice(profile,"retryPolicy",&["default","off","10","20","unlimited"],"default"),
        "customInstructions":profile["customInstructions"].as_str().filter(|s|s.encode_utf16().count()<=1500).unwrap_or_default(),
        "quickQuotaMode":choice(profile,"quickQuotaMode",&["off","bar","percent","forecast"],if profile["quickQuotaVisible"]==true{"percent"}else{"off"}),
        "quotaAlerts":choice(profile,"quotaAlerts",&["off","early","important","custom"],"important"),
        "quotaShortThreshold":profile["quotaShortThreshold"].as_u64().unwrap_or(20),
        "quotaLongThreshold":profile["quotaLongThreshold"].as_u64().unwrap_or(20),
        "speedShortcut":choice(profile,"speedShortcut",SHORTCUT,"off")})
}

// session-preferences.js:68–89. A missing pre-upgrade session keeps the first
// profile choices, while a new session takes a snapshot at publication.
pub fn created(profile: &mut Value, id: &str, speed: Option<&str>) -> bool {
    if profile
        .get("sessions")
        .and_then(|m| m.get(slot(id)))
        .is_some()
    {
        return true;
    }
    let mut now = status(profile, None);
    if let Some(speed) = speed {
        now["speedMode"] = json!(speed);
    }
    let baseline = status(profile, Some(id));
    if ["speedMode", "outputVerbosity"].iter().all(|key| now[key] == baseline[key]) {
        return true;
    }
    update(
        profile,
        Some(id),
        &json!({"speedMode":now["speedMode"],"outputVerbosity":now["outputVerbosity"]}),
    )
}

pub fn update(profile: &mut Value, session: Option<&str>, patch: &Value) -> bool {
    let Some(fields) = patch.as_object().filter(|obj| !obj.is_empty()) else {
        return false;
    };
    if !profile.is_object()
        || !fields.iter().all(|(k, v)| {
            if session.is_none()
                && matches!(k.as_str(), "quotaShortThreshold" | "quotaLongThreshold")
            {
                return v.as_u64().is_some_and(|n| (1..=100).contains(&n));
            }
            if session.is_none()
                && matches!(
                    k.as_str(),
                    "imageGeneration"
                        | "imageShortcut"
                        | "imageEditing"
                        | "imageSketch"
                        | "imageSketchAgent"
                        | "imageViewer"
                        | "imageAnnotations"
                        | "autoQuotaRetry"
                        | "accountFailover"
                )
            {
                return v.is_boolean();
            }
            if session.is_none() && k == "customContextModels" {
                return budgets(v);
            }
            if session.is_none() && k == "disabledModels" {
                return hidden(v).is_some();
            }
            if session.is_none() && k == "fetchProviderOrder" {
                return order(v).is_some();
            }
            if session.is_none() && k == "searchDomains" {
                return crate::tools::domains(v).is_some();
            }
            if session.is_none() && k == "streamIdleTimeoutMinutes" {
                return matches!(v.as_u64(), Some(2 | 5 | 10 | 20 | 30));
            }
            v.as_str().is_some_and(|s| match k.as_str() {
                "contextMode" => {
                    session.is_none() && matches!(s, "standard" | "extended" | "custom")
                }
                "speedMode" => SPEED.contains(&s) || (session.is_some() && s == "default"),
                "outputVerbosity" => DETAIL.contains(&s),
                "quickQuotaMode" => {
                    session.is_none() && matches!(s, "off" | "percent" | "bar" | "forecast")
                }
                "quotaAlerts" => {
                    session.is_none() && matches!(s, "off" | "early" | "important" | "custom")
                }
                "reasoningCache" => session.is_none() && matches!(s, "off" | "on" | "sol"),
                "compactionMode" => session.is_none() && matches!(s, "dsh" | "cloud"),
                "connectionMode" => session.is_none() && matches!(s, "sse" | "websocket"),
                "subagentBackend" => session.is_none() && matches!(s, "dsh" | "codex"),
                "subagentDefaultModel" => session.is_none() && (s.is_empty() || model_id(s)),
                "subagentDefaultEffort" => {
                    session.is_none() && crate::subtasks::EFFORTS.contains(&s)
                }
                "reviewModel" => session.is_none() && matches!(s, "session" | "official"),
                "searchMode" => session.is_none() && matches!(s, "live" | "cached" | "disabled"),
                "imageModel" => session.is_none() && IMAGE_MODELS.contains(&s),
                // Read with the model it was saved for; another one means auto.
                "imageQuality" => {
                    session.is_none() && IMAGE_MODELS.iter().any(|model| image_quality(model, s))
                }
                "customInstructions" => session.is_none() && s.encode_utf16().count() <= 1500,
                "inputImageDetail" => {
                    session.is_none() && matches!(s, "auto" | "low" | "high" | "original")
                }
                "reasoningSummary" => {
                    session.is_none() && matches!(s, "auto" | "concise" | "detailed" | "none")
                }
                "retryPolicy" => {
                    session.is_none() && matches!(s, "default" | "off" | "10" | "20" | "unlimited")
                }
                "defaultReasoningEffort" => {
                    session.is_none()
                        && matches!(
                            s,
                            "auto"
                                | "off"
                                | "minimal"
                                | "low"
                                | "medium"
                                | "high"
                                | "xhigh"
                                | "max"
                                | "ultra"
                        )
                }
                "connectors" => session.is_none() && CONNECTORS.contains(&s),
                "connectorAccount" => session.is_none() && s.len() <= ACCOUNT_ID,
                "remoteControl" => session.is_none() && matches!(s, "on" | "off"),
                "voiceCall" => session.is_none() && matches!(s, "on" | "off"),
                "voiceVoice" => session.is_none() && VOICES.contains(&s),
                "voiceLanguage" => session.is_none() && VOICE_LANGUAGES.contains(&s),
                "composerPredictions" => session.is_none() && matches!(s, "on" | "off"),
                "otherModels" => session.is_none() && matches!(s, "on" | "off"),
                "speedShortcut" => session.is_none() && SHORTCUT.contains(&s),
                _ => false,
            })
        })
    {
        return false;
    }
    if let Some(id) = session {
        let mut row = status(profile, Some(id));
        if let Some(object) = row.as_object_mut() {
            object.extend(fields.clone());
        }
        if profile.get("sessions").is_some_and(|v| !v.is_object()) {
            return false;
        }
        profile["sessions"][slot(id)] =
            json!({"speedMode":row["speedMode"],"outputVerbosity":row["outputVerbosity"]});
    } else {
        let before = status(profile, None);
        let Some(map) = profile.as_object_mut() else {
            return false;
        };
        map.entry("legacyDefaults").or_insert(
            json!({"speedMode":before["speedMode"],"outputVerbosity":before["outputVerbosity"]}),
        );
        let normalized = fields.get("searchDomains").and_then(crate::tools::domains);
        map.extend(fields.clone());
        if let Some(domains) = normalized {
            map.insert("searchDomains".into(), json!(domains));
        }
    }
    true
}

pub fn resolve(current: &Value, model: &Model) -> Preferences {
    let chosen = choice(
        current,
        "speedMode",
        SPEED,
        choice(current, "defaultSpeed", SPEED, "standard"),
    );
    let speed = match chosen {
        "fast" if model.supports_fast => chosen,
        "ultrafast" if model.supports_ultrafast => chosen,
        _ => "standard",
    };
    let detail = if !model.support_verbosity {
        ""
    } else {
        choice(
            current,
            "outputVerbosity",
            &["low", "medium", "high"],
            model.default_verbosity.as_deref().unwrap_or("medium"),
        )
    };
    Preferences {
        speed: speed.into(),
        detail: detail.into(),
        summary: current["reasoningSummary"]
            .as_str()
            .unwrap_or("auto")
            .into(),
        image_detail: current["inputImageDetail"]
            .as_str()
            .unwrap_or("auto")
            .into(),
        instructions: current["customInstructions"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_round_trip_and_capability_fallback() {
        let mut p = json!({});
        assert!(update(
            &mut p,
            None,
            &json!({"speedMode":"fast","speedShortcut":"hover"})
        ));
        assert!(update(
            &mut p,
            Some("a"),
            &json!({"speedMode":"default","outputVerbosity":"high"})
        ));
        assert!(update(&mut p, Some("b"), &json!({"speedMode":"standard"})));
        let mut saved: Value = serde_json::from_str(&p.to_string()).unwrap();
        assert_eq!(status(&saved, Some("b"))["outputVerbosity"], "default");
        let current = status(&saved, Some("a"));
        let mut models=crate::catalog::parse_catalog(&json!({"models":[{"slug":"fixture","visibility":"list","support_verbosity":true,"additional_speed_tiers":["fast"]}]})).unwrap();
        let model = &mut models[0];
        assert_eq!(resolve(&current, model).speed, "fast");
        assert_eq!(resolve(&current, model).detail, "high");
        model.supports_fast = false;
        model.support_verbosity = false;
        assert_eq!(resolve(&current, model).speed, "standard");
        assert_eq!(resolve(&current, model).detail, "");
        assert!(update(&mut saved, None, &json!({"speedMode":"ultrafast"})));
        model.supports_ultrafast = true;
        assert_eq!(
            resolve(&status(&saved, Some("a")), model).speed,
            "ultrafast"
        );
        assert_eq!(resolve(&status(&saved, Some("b")), model).speed, "standard");
    }
    #[test]
    fn phones_are_off_until_asked_for_and_never_one_chats_choice() {
        let mut p = json!({});
        assert_eq!(status(&p, None)["remoteControl"], "off");
        assert!(!update(&mut p, Some("a"), &json!({"remoteControl":"on"})));
        assert!(!update(&mut p, None, &json!({"remoteControl":true})));
        assert!(update(&mut p, None, &json!({"remoteControl":"on"})));
        assert_eq!(status(&p, Some("a"))["remoteControl"], "on");
    }
    #[test]
    fn subtask_choices_are_defaults_for_every_chat() {
        let mut p = json!({});
        let shown = status(&p, None);
        assert_eq!((&shown["subagentBackend"], &shown["subagentDefaultModel"], &shown["subagentDefaultEffort"]),
            (&json!("dsh"), &json!(""), &json!("auto")));
        assert!(update(&mut p, None, &json!({"subagentBackend":"codex","subagentDefaultModel":"gpt-6-luna","subagentDefaultEffort":"off"})));
        assert!(update(&mut p, None, &json!({"subagentDefaultModel":""})));
        for bad in [json!({"subagentBackend":"acp"}), json!({"subagentDefaultModel":"GPT 6"}), json!({"subagentDefaultEffort":"ultra"})] {
            assert!(!update(&mut p, None, &bad));
        }
        assert!(!update(&mut p, Some("a"), &json!({"subagentBackend":"dsh"})));
        assert_eq!(status(&p, Some("a"))["subagentBackend"], "codex");
    }
    #[test]
    fn publication_freezes_defaults_without_clobbering_restores() {
        let mut p = json!({});
        assert!(created(&mut p, "old", None));
        assert!(update(&mut p, None, &json!({"speedMode":"fast"})));
        assert!(created(&mut p, "new", None));
        assert!(update(&mut p, None, &json!({"speedMode":"standard"})));
        assert!(created(&mut p, "new", None));
        assert_eq!(status(&p, Some("old"))["speedMode"], "standard");
        assert_eq!(status(&p, Some("new"))["speedMode"], "fast");
        assert!(created(&mut p, "subtask", Some("ultrafast")));
        assert_eq!(status(&p, Some("subtask"))["speedMode"], "ultrafast");
    }
    #[test]
    fn hidden_models_and_older_settings_are_read() {
        let mut p = json!({});
        assert_eq!(status(&p, None)["disabledModels"], json!([]));
        assert!(update(&mut p, None, &json!({"disabledModels":["gpt-5.5","gpt-6-astra"]})));
        assert_eq!(status(&p, None)["disabledModels"], json!(["gpt-5.5", "gpt-6-astra"]));
        for bad in [json!(["a", "a"]), json!(["GPT"]), json!([1]), json!("a"), json!([""])] {
            assert!(!update(&mut p, None, &json!({"disabledModels":bad})));
        }
        let old = json!({"quickQuotaVisible":true,"customContextGpt55":200000,"customContextGpt56":300000,
            "customContextModels":{"gpt-5.6":400000}});
        let read = status(&old, None);
        assert_eq!(read["quickQuotaMode"], "percent");
        assert_eq!(read["customContextModels"], json!({"gpt-5.5":200000,"gpt-5.6":400000}));
    }
    #[test]
    fn settings_survive_profile_reload() {
        let mut p = json!({});
        let patch = json!({"contextMode":"custom","customContextModels":{"gpt-5.6":450000},"searchDomains":["example.test"],"searchMode":"cached","composerPredictions":"on","imageGeneration":false,"imageEditing":false,"customInstructions":"🦀".repeat(750),"reasoningSummary":"concise","retryPolicy":"20","autoQuotaRetry":true,"defaultReasoningEffort":"max","inputImageDetail":"high","streamIdleTimeoutMinutes":30,"quotaLongThreshold":45,"quotaShortThreshold":60,"quotaAlerts":"custom","speedMode":"fast","speedShortcut":"icon","outputVerbosity":"low","quickQuotaMode":"percent"});
        assert!(update(&mut p, None, &patch));
        let saved = status(&serde_json::from_str(&p.to_string()).unwrap(), None);
        for (k, v) in patch.as_object().unwrap() {
            assert_eq!(saved[k], *v);
        }
        for bad in [
            json!({"customInstructions":"🦀".repeat(751)}),
            json!({"quotaLongThreshold":101}),
            json!({"streamIdleTimeoutMinutes":0}),
            json!({"customContextModels":{"constructor":272000}}),
            json!({"customContextModels":{"m":16000001}}),
            json!({"contextMode":"anything"}),
            json!({"retryPolicy":"500"}),
            json!({"imageModel":"gpt-image-9"}),
            json!({"imageQuality":"huge"}),
            json!({"imageViewer":"on"}),
            json!({"composerPredictions":true}),
            json!({"fetchProviderOrder":[]}),
            json!({"fetchProviderOrder":["http","http"]}),
            json!({"fetchProviderOrder":["codex-subscription-fetch-chain"]}),
        ] {
            assert!(!update(&mut p, None, &bad));
        }
    }
    #[test]
    fn image_quality_follows_the_image_model() {
        let mut p = json!({});
        assert_eq!(status(&p, None)["imageModel"], "gpt-image-2");
        assert_eq!(status(&p, None)["imageViewer"], true);
        let patch = json!({"imageModel":"gpt-image-2.6-flare","imageQuality":"max","imageViewer":false,"imageAnnotations":false});
        assert!(update(&mut p, None, &patch));
        for (key, value) in patch.as_object().unwrap() {
            assert_eq!(status(&p, None)[key], *value);
        }
        assert!(update(&mut p, None, &json!({"imageModel":"gpt-image-2"})));
        assert_eq!(status(&p, None)["imageQuality"], "auto");
    }
    #[test]
    fn invalid_patch_is_atomic() {
        let mut p = json!({});
        for patch in [
            json!({"speedMode":"default"}),
            json!({"speedMode":"fast","outputVerbosity":"huge"}),
            json!({"sessions":{}}),
        ] {
            assert!(!update(&mut p, None, &patch));
            assert_eq!(p, json!({}));
        }
    }
}
