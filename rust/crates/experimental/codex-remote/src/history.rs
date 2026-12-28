//! Pages over a conversation's turns and items. A cursor names the entry it
//! stands at, so a page stays put while the conversation grows.
use crate::{
    rpc::{Fault, warn},
    turns::{Turn, clip_text},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const PREFIX: &str = "history1:";
const CHANGED: &str = "History has changed. Resume the thread before requesting more items.";

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    Oldest,
    Newest,
}
impl Order {
    fn name(self) -> &'static str {
        match self {
            Self::Oldest => "asc",
            Self::Newest => "desc",
        }
    }
    fn parse(value: &Value) -> Option<Self> {
        match value.as_str()? {
            "asc" => Some(Self::Oldest),
            "desc" => Some(Self::Newest),
            _ => None,
        }
    }
    fn turned(self) -> Self {
        if self == Self::Oldest { Self::Newest } else { Self::Oldest }
    }
}

/// What a cursor belongs to: one thread, seen as turns or as items, and the
/// turn the request filters by.
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub thread: &'a str,
    pub view: &'static str,
    pub turn: &'a str,
}
impl Scope<'_> {
    pub fn turns(thread: &str) -> Scope<'_> {
        Scope { thread, view: "turns", turn: "" }
    }
    pub fn items<'a>(thread: &'a str, turn: &'a str) -> Scope<'a> {
        Scope { thread, view: "items", turn }
    }
    /// An item cursor stands in the whole thread: the turn is only a filter.
    fn key(&self) -> String {
        json!([self.thread, self.view]).to_string()
    }
}
fn scope_key(text: &str) -> String {
    let parts = serde_json::from_str::<Value>(text).ok();
    match parts.as_ref().and_then(Value::as_array) {
        Some(parts) if parts.len() >= 2 => json!(parts[..2]).to_string(),
        _ => text.into(),
    }
}

fn cursor(id: &str, scope: Scope, order: Order, inclusive: bool, branch: Option<&str>) -> String {
    let version = if branch.is_some() { 3 } else { 2 };
    let mut value = json!({ "v": version, "s": scope.key(), "d": order.name(), "a": id, "i": inclusive });
    if let Some(branch) = branch {
        value["l"] = json!(branch);
    }
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(value.to_string()))
}
fn decode(text: &str) -> Option<Map<String, Value>> {
    let body = text.strip_prefix(PREFIX).filter(|_| text.len() <= 4096)?;
    match serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).ok()?).ok()? {
        Value::Object(value) => Some(value),
        _ => None,
    }
}

/// A cursor at the newest entry, for a phone that starts from a resume.
pub fn newest(id: Option<&str>, scope: Scope, branch: Option<&str>) -> Value {
    id.map_or(Value::Null, |id| json!(cursor(id, scope, Order::Newest, true, branch)))
}

#[derive(Debug)]
pub struct Page {
    /// Where the page's entries are in the list, in page order.
    pub at: Vec<usize>,
    pub next: Value,
    pub back: Value,
}
#[derive(Clone, Copy, Default)]
pub struct Lineage<'a> {
    /// The history's current branch, which a compaction replaces.
    pub branch: Option<&'a str>,
    /// The first entry of the page a plain number counts from.
    pub offset_from: Option<&'a str>,
}

/// One page of `ids`, oldest first. `accept` is the request's filter, applied
/// after the cursor has found its place.
pub fn page(
    ids: &[String],
    params: &Value,
    scope: Scope,
    default: Order,
    accept: impl Fn(usize) -> bool,
    lineage: Lineage,
) -> Result<Page, Fault> {
    let bad = || Fault::invalid("Invalid history cursor");
    let cursor_text = match &params["cursor"] {
        Value::Null => None,
        Value::String(text) => Some(text.as_str()),
        _ => return Err(bad()),
    };
    let number = cursor_text.filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()));
    let saved = match cursor_text {
        Some(text) if number.is_none() => Some(decode(text).ok_or_else(bad)?),
        _ => None,
    };
    let held = |key: &str| saved.as_ref().and_then(|saved| saved.get(key)).unwrap_or(&Value::Null);
    let asked = [&params["sortDirection"], held("d")].into_iter().find(|value| !value.is_null());
    let order = match asked {
        Some(value) => Order::parse(value).ok_or_else(|| Fault::invalid("Invalid history sort direction"))?,
        None => default,
    };
    let limit = match &params["limit"] {
        Value::Null => 50,
        value => value
            .as_f64()
            .filter(|limit| limit.fract() == 0.0 && (1.0..=100.0).contains(limit))
            .ok_or_else(|| Fault::invalid("History page limit must be between 1 and 100"))? as usize,
    };
    let version = held("v").as_i64().unwrap_or(0);
    if saved.is_some() {
        let own = held("s").as_str().is_some_and(|text| scope_key(text) == scope.key());
        let whole = held("a").is_string()
            && (1..=3).contains(&version)
            && (version < 2 || held("i").is_boolean())
            && (version < 3 || held("l").is_string());
        if !own || !whole {
            warn("history cursor rejected", json!({ "direction": order.name(), "requestedView": scope.view, "cursorThreadMatches": own }));
            return Err(Fault::invalid("History cursor belongs to another view"));
        }
        if version == 3 && held("l").as_str() != lineage.branch {
            return Err(Fault::invalid(CHANGED));
        }
    }
    let ordered: Vec<usize> = match order {
        Order::Oldest => (0..ids.len()).collect(),
        Order::Newest => (0..ids.len()).rev().collect(),
    };
    let gone = || Fault::invalid("History cursor is no longer available");
    let candidates: Vec<usize> = if let Some(number) = number {
        let filtered: Vec<usize> = ordered.into_iter().filter(|at| accept(*at)).collect();
        let first = match lineage.offset_from {
            Some(id) => filtered.iter().position(|at| ids[*at] == id).ok_or_else(|| Fault::invalid(CHANGED))?,
            None => 0,
        };
        let skip: usize = number.parse().map_err(|_| gone())?;
        filtered.into_iter().skip(first.saturating_add(skip)).collect()
    } else {
        let start = match held("a").as_str() {
            Some(id) => {
                let at = ordered.iter().position(|at| ids[*at] == id).ok_or_else(gone)?;
                at + usize::from(version >= 2 && held("i") == false)
            }
            None => 0,
        };
        ordered.into_iter().skip(start).filter(|at| accept(*at)).collect()
    };
    let at: Vec<usize> = candidates.iter().take(limit).copied().collect();
    let stand = |at: Option<&usize>, order, inclusive| match at {
        Some(at) => json!(cursor(&ids[*at], scope, order, inclusive, lineage.branch)),
        None => Value::Null,
    };
    let next = if candidates.len() > at.len() { stand(at.last(), order, false) } else { Value::Null };
    let back = stand(at.first(), order.turned(), true);
    Ok(Page { at, next, back })
}

/// An item as a list shows it: the start of what was said, and only the kind
/// of everything else.
pub fn summary(item: &Value) -> Value {
    match item["type"].as_str() {
        Some("userMessage") => {
            let text = item["content"].as_array().into_iter().flatten().filter(|block| block["type"] == "text");
            let mut item = item.clone();
            item["content"] = text.map(|block| clip_text(block, 320)).collect();
            item
        }
        Some("agentMessage") => clip_text(item, 320),
        _ => json!({ "id": item["id"], "type": item["type"] }),
    }
}

/// A turn without its contents, and which messages hold them.
#[derive(Clone)]
pub struct Entry {
    pub turn: Turn,
    pub from: usize,
    pub to: usize,
}
pub fn index(messages: &[Value], turns: Vec<Turn>) -> Vec<Entry> {
    let places: HashMap<&str, usize> =
        messages.iter().enumerate().filter_map(|(at, message)| Some((message["id"].as_str()?, at))).collect();
    let starts: Vec<usize> = turns.iter().map(|turn| places.get(turn.id.as_str()).copied().unwrap_or(0)).collect();
    turns
        .into_iter()
        .enumerate()
        .map(|(at, mut turn)| {
            for item in &mut turn.items {
                item.value = summary(&item.value);
            }
            Entry { turn, from: starts[at], to: starts.get(at + 1).copied().unwrap_or(messages.len()) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }
    fn get(list: &[String], params: Value, thread: &str) -> Result<(Vec<String>, Page), Fault> {
        let page = page(list, &params, Scope::turns(thread), Order::Newest, |_| true, Lineage::default())?;
        Ok((page.at.iter().map(|at| list[*at].clone()).collect(), page))
    }
    #[test]
    fn a_page_stays_put_while_the_list_grows() {
        let list = ids(&["i0", "i1", "i2", "i3", "i4"]);
        let (names, first) = get(&list, json!({"limit": 2, "sortDirection": "asc"}), "s").unwrap();
        assert_eq!(names, ["i0", "i1"]);
        let grown = ids(&["i0", "i1", "i2", "i3", "i4", "i5"]);
        let (names, last) = get(&grown, json!({"limit": 4, "cursor": first.next}), "s").unwrap();
        assert_eq!((names, &last.next), (ids(&["i2", "i3", "i4", "i5"]), &Value::Null));
        let message = |list: &[String], params: Value, thread: &str| get(list, params, thread).unwrap_err().message().to_owned();
        assert!(message(&list, json!({"cursor": first.next}), "other").contains("another view"));
        assert!(message(&ids(&["i0", "i2"]), json!({"cursor": first.next}), "s").contains("no longer available"));
        assert_eq!(get(&list, json!({"cursor": "1", "limit": 1}), "s").unwrap().0, ["i3"]);
        for limit in [json!(0), json!(-1), json!(101), json!(1.2), json!("2")] {
            assert!(message(&list, json!({"limit": limit}), "s").contains("limit"), "{limit}");
        }
        for cursor in [json!("garbage"), json!("history1:!!"), json!(3)] {
            assert!(message(&list, json!({"cursor": cursor}), "s").contains("cursor"));
        }
        assert!(message(&list, json!({"sortDirection": "up"}), "s").contains("direction"));
    }
    #[test]
    fn the_back_cursor_includes_its_entry_and_finds_newer_ones() {
        let (_, first) = get(&ids(&["a", "b"]), json!({"limit": 1}), "s").unwrap();
        let (names, _) = get(&ids(&["a", "b", "c"]), json!({"cursor": first.back, "sortDirection": "asc"}), "s").unwrap();
        assert_eq!(names, ["b", "c"]);
    }
    #[test]
    fn a_replaced_history_refuses_old_cursors() {
        let list = ids(&["a", "b", "c", "d"]);
        let run = |params: Value, branch, from| {
            page(&list, &params, Scope::turns("s"), Order::Newest, |_| true, Lineage { branch: Some(branch), offset_from: from })
        };
        let first = run(json!({"limit": 1}), "one", None).unwrap();
        assert_eq!(run(json!({"cursor": first.next, "limit": 1}), "one", None).unwrap().at, [2]);
        assert!(run(json!({"cursor": first.next}), "two", None).unwrap_err().message().contains("Resume the thread"));
        assert_eq!(run(json!({"cursor": "1", "limit": 1}), "one", Some("c")).unwrap().at, [1]);
        assert!(run(json!({"cursor": "1"}), "one", Some("gone")).unwrap_err().message().contains("Resume the thread"));
    }
    #[test]
    fn older_item_cursors_work_across_turns_but_not_across_threads() {
        let list = ids(&["u58", "a58", "u59", "a59"]);
        let old = |thread: &str, view: &str| {
            let value = json!({"v": 1, "s": json!([thread, view, "u59"]).to_string(), "d": "desc", "c": "a59", "a": "a59"});
            json!(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(value.to_string())))
        };
        let run = |cursor: Value| {
            page(&list, &json!({"cursor": cursor}), Scope::items("s", "u58"), Order::Newest, |at| at < 2, Lineage::default())
        };
        assert_eq!(run(old("s", "items")).unwrap().at, [1, 0]);
        for cursor in [old("other", "items"), old("s", "turns")] {
            assert!(run(cursor).unwrap_err().message().contains("another view"));
        }
    }
}
