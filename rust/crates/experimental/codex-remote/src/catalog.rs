//! The models a phone can pick, and what its pick becomes in a conversation.
use crate::{
    bridge::Dsh,
    capabilities::upgrade,
    paths::{model_key, parse_model_key},
    rpc::{Fault, warn},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
}
impl Selection {
    pub fn key(&self) -> String {
        model_key(&self.provider, &self.model)
    }
    fn read(value: &Value) -> Option<Self> {
        Some(Self {
            provider: value["provider"].as_str()?.into(),
            model: value["model"].as_str()?.into(),
            effort: value["reasoningEffort"].as_str().map(str::to_owned),
        })
    }
    fn same_model(&self, other: Option<&Self>) -> bool {
        other.is_some_and(|other| self.provider == other.provider && self.model == other.model)
    }
}

/// The speed a tier stands for. No tier is the standard speed; one DSH does not
/// know changes nothing.
pub fn mode_of(tier: &Value) -> Option<&'static str> {
    match tier {
        Value::Null => Some("standard"),
        tier => match tier.as_str()? {
            "priority" | "fast" => Some("fast"),
            "ultrafast" => Some("ultrafast"),
            "default" => Some("standard"),
            _ => None,
        },
    }
}
pub fn tier_of(mode: Option<&str>) -> Option<&'static str> {
    match mode? {
        "fast" => Some("priority"),
        "ultrafast" => Some("ultrafast"),
        _ => None,
    }
}

fn efforts(entry: &Value) -> Vec<&str> {
    let ids = entry["reasoning"]["efforts"].as_array().into_iter().flatten();
    ids.filter_map(|effort| effort["id"].as_str()).filter(|id| !id.is_empty()).collect()
}
/// The effort a model runs at when asked for `wanted`: the nearest it has.
fn resolve(entry: Option<&Value>, wanted: Option<&str>, current: Option<&str>, same_model: bool) -> Option<String> {
    let Some(entry) = entry else {
        return wanted.or(current.filter(|_| same_model)).map(str::to_owned);
    };
    let supported = efforts(entry);
    let usual = entry["reasoning"]["defaultEffort"].as_str().filter(|id| supported.contains(id));
    let has = |id: &&str| supported.contains(id);
    let rank = |id: &str| EFFORTS.iter().position(|effort| *effort == id);
    let picked = match wanted {
        Some(wanted) if has(&wanted) => Some(wanted),
        Some(wanted) => rank(wanted)
            .and_then(|target| {
                supported.iter().filter_map(|id| Some((rank(id)?.abs_diff(target), *id))).min_by_key(|(far, _)| *far)
            })
            .map(|(_, id)| id)
            .or(usual)
            .or(supported.first().copied()),
        None if same_model => current.filter(has),
        None => usual,
    };
    picked.map(str::to_owned)
}

#[derive(Default)]
struct Held {
    catalog: Option<Arc<Value>>,
    /// A pick the conversation's log does not show yet, and what it showed then.
    picked: HashMap<String, (Selection, Option<Selection>)>,
}
pub struct Catalog {
    dsh: Arc<dyn Dsh>,
    held: Mutex<Held>,
}
fn find<'a>(catalog: &'a Value, provider: &str, model: &str) -> Option<&'a Value> {
    let group = catalog["groups"].as_array()?.iter().find(|group| group["id"] == provider)?;
    group["models"].as_array()?.iter().find(|entry| entry["id"] == model)
}
impl Catalog {
    pub fn new(dsh: Arc<dyn Dsh>) -> Self {
        Self { dsh, held: Mutex::default() }
    }
    async fn load(&self) -> Result<Arc<Value>, Fault> {
        let value = Arc::new(self.dsh.call("session/modelCatalog", json!({})).await?);
        self.held.lock().unwrap().catalog = Some(value.clone());
        Ok(value)
    }
    fn cached(&self) -> Option<Arc<Value>> {
        self.held.lock().unwrap().catalog.clone()
    }
    pub async fn ensure(&self) {
        if self.cached().is_none() {
            let _ = self.load().await;
        }
    }
    /// The model a conversation answers with next. One DSH no longer offers
    /// would leave the phone's picker empty, so the default stands in for it.
    pub fn selection(&self, id: &str, recorded: Option<&Selection>) -> Option<Selection> {
        let held = self.held.lock().unwrap();
        if let Some((picked, was)) = held.picked.get(id)
            && was.as_ref() == recorded
        {
            return Some(picked.clone());
        }
        let known = held.catalog.as_deref().filter(|catalog| catalog["groups"].is_array());
        let usual = || held.catalog.as_deref().and_then(|catalog| Selection::read(&catalog["default"]));
        match recorded {
            Some(saved) if known.is_none_or(|known| find(known, &saved.provider, &saved.model).is_some()) => Some(saved.clone()),
            _ => usual(),
        }
    }
    /// Apply the model or effort a phone picked.
    pub async fn apply(&self, id: &str, recorded: Option<&Selection>, params: &Value) -> Result<(), Fault> {
        let picked = params["model"].as_str().and_then(parse_model_key);
        let effort = params["effort"].as_str().map(str::trim).filter(|effort| !effort.is_empty());
        if picked.is_none() && effort.is_none() {
            return Ok(());
        }
        let current = self.selection(id, recorded);
        let Some((provider, model)) = picked.or_else(|| current.clone().map(|current| (current.provider, current.model))) else {
            return Ok(());
        };
        let mut next = Selection { provider, model, effort: None };
        let same = next.same_model(current.as_ref());
        let mut catalog = match self.cached() {
            Some(catalog) => Some(catalog),
            None => self.load().await.ok(),
        };
        let found = |catalog: &Option<Arc<Value>>| {
            catalog.as_deref().is_some_and(|catalog| find(catalog, &next.provider, &next.model).is_some())
        };
        if catalog.is_some() && !found(&catalog) {
            catalog = self.load().await.ok().or(catalog);
        }
        let entry = catalog.as_deref().and_then(|catalog| find(catalog, &next.provider, &next.model));
        next.effort = resolve(entry, effort, current.as_ref().and_then(|current| current.effort.as_deref()), same);
        if current.as_ref() == Some(&next) {
            return Ok(());
        }
        let select = async |next: &Selection| {
            let mut request = json!({ "sessionId": id, "provider": next.provider, "model": next.model });
            if let Some(effort) = &next.effort {
                request["reasoningEffort"] = json!(effort);
            }
            self.dsh.call("session/selectModel", request).await?;
            let mut held = self.held.lock().unwrap();
            if held.picked.len() >= 500 {
                held.picked.clear();
            }
            held.picked.insert(id.into(), (next.clone(), recorded.cloned()));
            Ok(())
        };
        match select(&next).await {
            Err(Fault::Host { code, message })
                if next.effort.is_some()
                    && code == "session/model-unavailable"
                    && message.to_lowercase().contains("reasoning effort") =>
            {
                warn("reasoning effort dropped for incompatible model", Value::Null);
                next.effort = None;
                if current.as_ref() == Some(&next) { Ok(()) } else { select(&next).await }
            }
            done => done,
        }
    }
    pub async fn list(&self) -> Result<Value, Fault> {
        let catalog = self.load().await?;
        let usual = Selection::read(&catalog["default"]).map(|usual| usual.key());
        let mut data = vec![];
        for group in catalog["groups"].as_array().into_iter().flatten() {
            let provider = group["id"].as_str().unwrap_or("");
            for entry in group["models"].as_array().into_iter().flatten() {
                let model = entry["id"].as_str().unwrap_or("");
                let (key, facts) = (model_key(provider, model), self.dsh.model(provider, model));
                let rows = entry["reasoning"]["efforts"].as_array().into_iter().flatten();
                let mut rows: Vec<Value> = rows
                    .map(|effort| {
                        let name = if effort["name"].is_null() { &effort["id"] } else { &effort["name"] };
                        json!({ "reasoningEffort": effort["id"], "description": name })
                    })
                    .collect();
                if rows.is_empty() {
                    rows.push(json!({ "reasoningEffort": "medium", "description": "Default" }));
                }
                let usual_effort = [&entry["reasoning"]["defaultEffort"], &rows[0]["reasoningEffort"]];
                let usual_effort = usual_effort.into_iter().find(|effort| !effort.is_null()).cloned();
                let kinds: &[&str] = if facts.images { &["text", "image"] } else { &["text"] };
                let target = facts.upgrade.as_ref().map(|(target, _)| target.as_str());
                let (upgrade, info) =
                    upgrade(target, facts.upgrade.as_ref().and_then(|(_, at)| *at), |target| model_key(provider, target));
                data.push(json!({
                    "id": key, "model": key, "displayName": entry["name"].as_str().unwrap_or(model),
                    "description": group["name"].as_str().unwrap_or(""), "hidden": false, "isDefault": usual.as_ref() == Some(&key),
                    "supportedReasoningEfforts": rows, "defaultReasoningEffort": usual_effort, "inputModalities": kinds,
                    "supportsPersonality": false, "upgrade": upgrade, "upgradeInfo": info, "availabilityNux": null,
                    "additionalSpeedTiers": facts.tiers.iter().map(|tier| &tier["id"]).collect::<Vec<_>>(),
                    "serviceTiers": facts.tiers, "defaultServiceTier": null,
                }));
            }
        }
        Ok(json!({ "data": data, "nextCursor": null }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn model(efforts: &[&str], usual: Option<&str>) -> Value {
        let efforts: Vec<Value> = efforts.iter().map(|id| json!({ "id": id })).collect();
        json!({ "id": "m", "reasoning": { "efforts": efforts, "defaultEffort": usual } })
    }
    #[test]
    fn an_effort_lands_on_what_the_model_has() {
        let (full, some, plain) = (model(&["low", "medium", "high", "xhigh"], Some("medium")), model(&["low", "high"], None), model(&[], None));
        let get = |entry: &Value, wanted, current, same| resolve(Some(entry), wanted, current, same);
        assert_eq!(get(&full, Some("high"), None, false).as_deref(), Some("high"));
        assert_eq!(get(&full, Some("max"), None, false).as_deref(), Some("xhigh"));
        assert_eq!(get(&full, Some("none"), None, false).as_deref(), Some("low"));
        assert_eq!(get(&some, Some("medium"), None, false).as_deref(), Some("low"));
        assert_eq!(get(&full, Some("unheard"), None, false).as_deref(), Some("medium"));
        assert_eq!(get(&some, Some("unheard"), None, false).as_deref(), Some("low"));
        assert_eq!(get(&full, None, Some("high"), true).as_deref(), Some("high"));
        assert_eq!(get(&full, None, Some("high"), false).as_deref(), Some("medium"));
        assert_eq!(get(&some, None, Some("medium"), true), None);
        assert_eq!(get(&plain, Some("high"), Some("high"), true), None);
        assert_eq!(resolve(None, None, Some("high"), true).as_deref(), Some("high"));
        assert_eq!(resolve(None, None, Some("high"), false), None);
        assert_eq!(resolve(None, Some("max"), None, false).as_deref(), Some("max"));
    }
    #[test]
    fn tiers_and_speeds_are_two_names_for_one_thing() {
        assert_eq!([json!(null), json!("priority"), json!("ultrafast"), json!("default"), json!("flex"), json!(3)].map(|tier| mode_of(&tier)),
            [Some("standard"), Some("fast"), Some("ultrafast"), Some("standard"), None, None]);
        assert_eq!([Some("fast"), Some("ultrafast"), Some("standard"), None].map(tier_of), [Some("priority"), Some("ultrafast"), None, None]);
    }
}
