//! Text and JSON that many chats hold in the same form, such as the tools of a
//! model request. Equal content is kept once for as long as somebody holds it.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// Content somebody holds, by its hash.
struct Kept<T: ?Sized> {
    by_hash: HashMap<u64, Vec<Weak<T>>>,
    /// Number of hashes at which entries nobody holds any more are removed.
    clean_at: usize,
}

type Store<T> = LazyLock<Mutex<Kept<T>>>;

static VALUES: Store<Value> = LazyLock::new(Mutex::default);
static TEXTS: Store<str> = LazyLock::new(Mutex::default);

impl<T: ?Sized> Default for Kept<T> {
    fn default() -> Self {
        Self {
            by_hash: HashMap::new(),
            clean_at: 64,
        }
    }
}

impl<T: ?Sized> Kept<T> {
    fn keep(
        &mut self,
        hash: u64,
        same: impl Fn(&T) -> bool,
        content: impl FnOnce() -> Arc<T>,
    ) -> Arc<T> {
        let known = self.by_hash.get(&hash).into_iter().flatten();
        if let Some(known) = known.filter_map(Weak::upgrade).find(|known| same(known)) {
            return known;
        }
        if self.by_hash.len() >= self.clean_at {
            self.by_hash.retain(|_, entries| {
                entries.retain(|entry| entry.strong_count() > 0);
                !entries.is_empty()
            });
            self.clean_at = 64.max(self.by_hash.len() * 2);
        }
        let content = content();
        self.by_hash
            .entry(hash)
            .or_default()
            .push(Arc::downgrade(&content));
        content
    }
}

fn hash_of(write: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut hasher = DefaultHasher::new();
    write(&mut hasher);
    hasher.finish()
}

fn hash_object(object: &Map<String, Value>, hasher: &mut DefaultHasher) {
    object.len().hash(hasher);
    for (key, value) in object {
        key.hash(hasher);
        hash_value(value, hasher);
    }
}

fn hash_value(value: &Value, hasher: &mut DefaultHasher) {
    std::mem::discriminant(value).hash(hasher);
    match value {
        Value::Null => {}
        Value::Bool(value) => value.hash(hasher),
        Value::Number(value) => value.to_string().hash(hasher),
        Value::String(value) => value.hash(hasher),
        Value::Array(items) => {
            items.len().hash(hasher);
            for item in items {
                hash_value(item, hasher);
            }
        }
        Value::Object(object) => hash_object(object, hasher),
    }
}

/// Equality that includes the order of keys, which a model request keeps.
fn same_object(one: &Map<String, Value>, other: &Map<String, Value>) -> bool {
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|((key, value), (other_key, other))| key == other_key && same_value(value, other))
}

fn same_value(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Object(one), Value::Object(other)) => same_object(one, other),
        (Value::Array(one), Value::Array(other)) => {
            one.len() == other.len() && one.iter().zip(other).all(|(a, b)| same_value(a, b))
        }
        (Value::Number(one), Value::Number(other)) => one.to_string() == other.to_string(),
        (one, other) => one == other,
    }
}

/// `value`, or the equal value somebody already holds.
pub fn shared_value(value: Arc<Value>) -> Arc<Value> {
    let hash = hash_of(|hasher| hash_value(&value, hasher));
    let mut kept = VALUES.lock().expect("shared values poisoned");
    kept.keep(hash, |known| same_value(known, &value), || value.clone())
}

/// A JSON value that equal ones share. Writing to it copies it first.
#[derive(Clone, Default)]
pub struct SharedJson(Arc<Value>);

/// A [`SharedJson`] that is an object.
#[derive(Clone, PartialEq, Eq)]
pub struct SharedObject(SharedJson);

/// Text that equal texts share.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SharedText(Arc<str>);

impl From<Map<String, Value>> for SharedObject {
    fn from(object: Map<String, Value>) -> Self {
        Self(Value::Object(object).into())
    }
}

impl Default for SharedObject {
    fn default() -> Self {
        Map::new().into()
    }
}

impl TryFrom<SharedJson> for SharedObject {
    type Error = SharedJson;

    fn try_from(value: SharedJson) -> Result<Self, SharedJson> {
        if value.is_object() {
            Ok(Self(value))
        } else {
            Err(value)
        }
    }
}

impl From<SharedObject> for SharedJson {
    fn from(object: SharedObject) -> Self {
        object.0
    }
}

impl From<Value> for SharedJson {
    fn from(value: Value) -> Self {
        Self(shared_value(Arc::new(value)))
    }
}

impl From<&str> for SharedText {
    fn from(text: &str) -> Self {
        let hash = hash_of(|hasher| text.hash(hasher));
        let mut kept = TEXTS.lock().expect("shared texts poisoned");
        Self(kept.keep(hash, |known| known == text, || text.into()))
    }
}

impl From<String> for SharedText {
    fn from(text: String) -> Self {
        text.as_str().into()
    }
}

impl Default for SharedText {
    fn default() -> Self {
        "".into()
    }
}

impl From<SharedObject> for Map<String, Value> {
    fn from(object: SharedObject) -> Self {
        match object.0.into() {
            Value::Object(object) => object,
            _ => unreachable!("checked when the object was made"),
        }
    }
}

impl From<SharedJson> for Value {
    fn from(value: SharedJson) -> Self {
        Arc::unwrap_or_clone(value.0)
    }
}

impl From<SharedText> for String {
    fn from(text: SharedText) -> Self {
        text.0.as_ref().to_owned()
    }
}

impl Deref for SharedObject {
    type Target = Map<String, Value>;

    fn deref(&self) -> &Self::Target {
        self.0
            .as_object()
            .expect("checked when the object was made")
    }
}

impl DerefMut for SharedObject {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
            .as_object_mut()
            .expect("checked when the object was made")
    }
}

impl Deref for SharedJson {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.0
    }
}

impl DerefMut for SharedJson {
    fn deref_mut(&mut self) -> &mut Value {
        Arc::make_mut(&mut self.0)
    }
}

impl Deref for SharedText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq for SharedJson {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Eq for SharedJson {}

impl PartialEq<Value> for SharedJson {
    fn eq(&self, other: &Value) -> bool {
        *self.0 == *other
    }
}

impl PartialEq<str> for SharedText {
    fn eq(&self, other: &str) -> bool {
        &*self.0 == other
    }
}

impl PartialEq<&str> for SharedText {
    fn eq(&self, other: &&str) -> bool {
        &*self.0 == *other
    }
}

impl std::fmt::Debug for SharedObject {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::fmt::Debug for SharedJson {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::fmt::Debug for SharedText {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::fmt::Display for SharedText {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Serialize for SharedObject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Serialize for SharedJson {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl Serialize for SharedText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Map::deserialize(deserializer).map(Self::from)
    }
}

impl<'de> Deserialize<'de> for SharedJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self::from)
    }
}

impl<'de> Deserialize<'de> for SharedText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object(value: Value) -> SharedObject {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn equal_content_is_held_once() {
        let one = object(json!({ "type": "object", "required": ["held once", 1] }));
        let other = object(json!({ "type": "object", "required": ["held once", 1] }));
        assert!(Arc::ptr_eq(&one.0.0, &other.0.0));
        let value = SharedJson::from(one);
        assert!(Arc::ptr_eq(
            &value.0,
            &SharedObject::try_from(value.clone()).unwrap().0.0
        ));
        assert!(SharedObject::try_from(SharedJson::from(json!([]))).is_err());
        assert!(Arc::ptr_eq(
            &SharedText::from("held once").0,
            &SharedText::from("held once".to_owned()).0
        ));
        let value = || Arc::new(json!([{ "held": "once" }]));
        let first = shared_value(value());
        assert!(Arc::ptr_eq(&first, &shared_value(value())));
    }

    #[test]
    fn the_order_of_keys_and_the_form_of_numbers_stay() {
        let texts = [
            r#"{"a":1,"b":[true,null]}"#,
            r#"{"b":[true,null],"a":1}"#,
            r#"{"a":1.0,"b":[true,null]}"#,
        ];
        let kept = texts.map(|text| serde_json::from_str::<SharedObject>(text).unwrap());
        for (object, text) in kept.iter().zip(texts) {
            assert_eq!(serde_json::to_string(object).unwrap(), text);
        }
    }

    #[test]
    fn writing_leaves_the_other_holders_as_they_were() {
        let one = object(json!({ "written": false }));
        let mut other = one.clone();
        other.insert("written".into(), json!(true));
        assert_eq!(one["written"], json!(false));
        assert_eq!(object(json!({ "written": false }))["written"], json!(false));

        let mut alone = object(json!({ "alone": 1 }));
        alone.insert("alone".into(), json!(2));
        assert_eq!(object(json!({ "alone": 1 }))["alone"], json!(1));
    }

    #[test]
    fn content_nobody_holds_is_forgotten() {
        let mut kept = Kept::<str>::default();
        for index in 0..10_000_u64 {
            let text = index.to_string();
            drop(kept.keep(index, |known| known == text, || text.as_str().into()));
        }
        assert!(kept.by_hash.len() <= 64, "{}", kept.by_hash.len());
    }
}
