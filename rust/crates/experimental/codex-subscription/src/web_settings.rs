//! Which web sources are in use. DSH's own `web` settings hold the choice, so
//! its settings card and the subscription page always agree
//! (web-provider-settings.js, fetch-order-settings.js).
use crate::preferences::{NS, order, status};
use serde_json::{Value, json};

pub const WEB: &str = "web";
const SEARCH: &str = "codex-subscription";
const AUTO_SEARCH: &str = "codex-subscription-auto";
const DSH_SEARCH: &str = "codex-subscription-dsh";
const FETCH: &str = "codex-subscription-fetch";
const FALLBACK: &str = "codex-subscription-fetch-fallback";
const CHAIN: &str = "codex-subscription-fetch-chain";
/// Set once the choice has moved to DSH's settings.
const MANAGED: &str = "webProvidersManagedByDsh";
/// DSH's own source of each kind, for when a Codex one is chosen over it.
const NATIVE: [(&str, &str); 2] = [
    ("searchProvider", "webSearchFallbackProvider"),
    ("fetchProvider", "webFetchFallbackProvider"),
];

fn native(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && ![SEARCH, AUTO_SEARCH, DSH_SEARCH, FETCH, FALLBACK, CHAIN].contains(id))
}

/// Keep DSH's own sources before `web` changes to something else.
pub fn remember(plugin: &mut Value, web: &Value) {
    for (field, kept) in NATIVE {
        if let Some(id) = native(&web[field]) {
            plugin[kept] = json!(id);
        }
    }
}

/// Move the choice an earlier version kept in the plugin's settings to `web`,
/// once. A profile that never used the plugin keeps DSH's choice.
pub fn migrate(plugin: &mut Value, web: &mut Value) -> bool {
    if !plugin.is_object() || !web.is_object() || plugin[MANAGED] == true {
        return false;
    }
    let used = plugin.as_object().is_some_and(|saved| !saved.is_empty());
    remember(plugin, web);
    let own = |id: &Value| [SEARCH, AUTO_SEARCH, DSH_SEARCH].iter().any(|own| id == own);
    if used && !own(&web["searchProvider"]) {
        // This app searched through the plugin even while DSH named no source.
        match plugin["searchProvider"].as_str() {
            Some("dsh") => {}
            Some("codex") => web["searchProvider"] = json!(SEARCH),
            _ => web["searchProvider"] = json!(AUTO_SEARCH),
        }
    }
    let fetch = match plugin["fetchProvider"].as_str() {
        _ if order(&plugin["fetchProviderOrder"]).is_some() => Some(CHAIN),
        Some("codex-fallback") => Some(FALLBACK),
        Some("codex") => Some(FETCH),
        _ => None,
    };
    if let Some(fetch) = fetch {
        web["fetchProvider"] = json!(fetch);
    }
    plugin[MANAGED] = json!(true);
    // Reading a missing field leaves a null behind.
    for value in [plugin, web] {
        if let Some(fields) = value.as_object_mut() {
            fields.retain(|_, value| !value.is_null());
        }
    }
    true
}

/// A settings change that belongs to `web`. `None` refuses it.
pub fn change(web: &mut Value, patch: &Value) -> Option<()> {
    let fields = web.as_object_mut()?;
    if let Some(id) = patch.get("webSearchProvider") {
        let id = id.as_str().filter(|id| id.len() <= 256 && !id.chars().any(char::is_control))?;
        if id.is_empty() {
            fields.remove("searchProvider");
        } else {
            fields.insert("searchProvider".into(), json!(id));
        }
    }
    if patch.get("fetchProviderOrder").is_some() {
        fields.insert("fetchProvider".into(), json!(CHAIN));
    }
    Some(())
}

/// Every preference with the web sources in effect, from the saved settings and
/// what the running profile sets in `web`, which a plugin may have changed.
pub fn view(rows: &Value, profile: &Value, session: Option<&str>) -> Value {
    let (plugin, saved) = (&rows[NS]["value"], &rows[WEB]["value"]);
    let web = |field: &str| if saved[field].is_null() { &profile[field] } else { &saved[field] };
    let mut view = status(plugin, session);
    let pick = |field: &str, kept: &str| {
        native(&saved[field]).or_else(|| native(&plugin[kept])).or_else(|| native(&profile[field]))
    };
    view["webSearchProvider"] = web("searchProvider").clone();
    view["searchProvider"] = json!(match web("searchProvider").as_str() {
        Some(SEARCH) => "codex",
        Some(AUTO_SEARCH) => "auto",
        _ => "dsh",
    });
    view["nativeSearch"] = json!(pick(NATIVE[0].0, NATIVE[0].1));
    view["nativeFetch"] = json!(pick(NATIVE[1].0, NATIVE[1].1).unwrap_or("http"));
    view["fetchProvider"] = json!(match web("fetchProvider").as_str() {
        Some(FETCH) => "codex",
        Some(FALLBACK) => "codex-fallback",
        _ => "dsh",
    });
    let saved = order(&plugin["fetchProviderOrder"]).filter(|_| web("fetchProvider") == CHAIN);
    view["fetchProviderOrder"] = json!(saved.unwrap_or_default());
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(plugin: Value, web: Value) -> Value {
        json!({NS:{"value":plugin},WEB:{"value":web}})
    }
    fn moved(mut plugin: Value, mut web: Value) -> (Value, Value) {
        assert!(migrate(&mut plugin, &mut web));
        assert!(!migrate(&mut plugin.clone(), &mut web.clone()), "once");
        (plugin, web)
    }

    // tests/web-provider-settings.test.mjs
    #[test]
    fn an_older_choice_moves_to_dsh_once() {
        let (plugin, web) = moved(json!({}), json!({"searchProvider":"deepseek-official"}));
        assert_eq!(web, json!({"searchProvider":"deepseek-official"}));
        assert_eq!(plugin, json!({MANAGED:true,"webSearchFallbackProvider":"deepseek-official"}));

        let order = json!(["codex-subscription-fetch", "http"]);
        let (plugin, web) = moved(json!({"fetchProviderOrder":order}), json!({}));
        assert_eq!(web, json!({"searchProvider":AUTO_SEARCH,"fetchProvider":CHAIN}));
        let seen = view(&rows(plugin, web), &Value::Null, None);
        assert_eq!((&seen["searchProvider"], &seen["fetchProviderOrder"]), (&json!("auto"), &order));

        let saved = json!({"searchProvider":"codex","fetchProvider":"codex-fallback"});
        let (plugin, web) = moved(saved, json!({"searchProvider":"deepseek-search-api","fetchProvider":"deepseek-fetch-api"}));
        assert_eq!(web, json!({"searchProvider":SEARCH,"fetchProvider":FALLBACK}));
        let seen = view(&rows(plugin, web), &Value::Null, None);
        assert_eq!((&seen["nativeSearch"], &seen["nativeFetch"]), (&json!("deepseek-search-api"), &json!("deepseek-fetch-api")));

        let (_, web) = moved(json!({"searchProvider":"dsh"}), json!({}));
        assert_eq!(web, json!({}));
    }

    #[test]
    fn a_plugin_that_names_itself_in_the_profile_is_dshs_own_source() {
        let profile = json!({"searchProvider":"anysearch","fetchProvider":"anysearch"});
        let sources = |web: Value| {
            let seen = view(&rows(json!({MANAGED:true}), web), &profile, None);
            json!([seen["searchProvider"], seen["nativeSearch"], seen["fetchProvider"], seen["nativeFetch"]])
        };
        assert_eq!(sources(json!({})), json!(["dsh", "anysearch", "dsh", "anysearch"]));
        assert_eq!(sources(json!({"searchProvider":AUTO_SEARCH})), json!(["auto", "anysearch", "dsh", "anysearch"]));
        assert_eq!(
            sources(json!({"searchProvider":"deepseek-official","fetchProvider":"http"})),
            json!(["dsh", "deepseek-official", "dsh", "http"])
        );
    }

    #[test]
    fn both_settings_pages_change_the_same_choice() {
        let mut plugin = json!({MANAGED:true,"fetchProviderOrder":["http"]});
        let mut web = json!({"searchProvider":"deepseek-official"});
        remember(&mut plugin, &web);
        change(&mut web, &json!({"webSearchProvider":AUTO_SEARCH,"fetchProviderOrder":["http"]})).unwrap();
        let seen = view(&rows(plugin.clone(), web.clone()), &Value::Null, None);
        assert_eq!(seen["webSearchProvider"], AUTO_SEARCH);
        assert_eq!(seen["nativeSearch"], "deepseek-official");
        assert_eq!(seen["fetchProviderOrder"], json!(["http"]));
        // DSH's card picks a reader: the saved order rests until it is used again.
        web["fetchProvider"] = json!("deepseek-fetch-api");
        let seen = view(&rows(plugin, web.clone()), &Value::Null, None);
        assert_eq!((&seen["fetchProviderOrder"], &seen["nativeFetch"]), (&json!([]), &json!("deepseek-fetch-api")));
        change(&mut web, &json!({"webSearchProvider":""})).unwrap();
        assert!(web.get("searchProvider").is_none());
        assert!(change(&mut web, &json!({"webSearchProvider":7})).is_none());
    }
}
