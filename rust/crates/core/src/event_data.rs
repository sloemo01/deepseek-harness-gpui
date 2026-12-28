//! The payload of a Session event as it is held in memory.

use std::borrow::Cow;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use dsh_prelude::{
    serde::{Deserialize, Deserializer, Serialize, Serializer},
    serde_json::{self, Number, Value},
};

/// The payload of one Session event. Clones share it, so a copy of a log does
/// not copy its content; writing to a shared payload copies that payload first.
///
/// The fields are read through `Deref`. A [`packed`](Self::packed) payload reads
/// as null where a list was packed: code that needs such a list, or copies,
/// compares or shows the payload as a whole, uses [`full`](Self::full).
/// Serializing, printing, comparing and converting an `EventData` itself always
/// covers everything.
#[derive(Clone, Default)]
pub struct EventData {
    value: Arc<Value>,
    /// In the order of the payload's JSON text.
    packed: Option<Arc<[Packed]>>,
}

impl EventData {
    /// The payload with every array and object sized to its content. A parsed
    /// value keeps room to grow, which is a third of a decoded log's containers.
    pub fn fitted(value: Value) -> Self {
        fn fit(value: Value) -> Value {
            match value {
                Value::Array(items) => {
                    let mut fitted = Vec::with_capacity(items.len());
                    fitted.extend(items.into_iter().map(fit));
                    Value::Array(fitted)
                }
                Value::Object(fields) => {
                    let mut fitted = serde_json::Map::with_capacity(fields.len());
                    fitted.extend(fields.into_iter().map(|(key, value)| (key, fit(value))));
                    Value::Object(fitted)
                }
                other => other,
            }
        }
        fit(value).into()
    }

    /// The payload, held once for all logs that contain an equal one.
    pub fn shared(self) -> Self {
        Self {
            value: dsh_prelude::shared::shared_value(self.value),
            packed: self.packed,
        }
    }

    /// The payload with its long lists of short entries each held as one block:
    /// the lines of a read file, and the pieces an answer arrived in. As JSON
    /// values they take about ten times the memory of their text.
    pub fn packed(mut self) -> Self {
        if self.packed.is_none() {
            let lists = pack(Arc::make_mut(&mut self.value));
            self.packed = (!lists.is_empty()).then(|| lists.into());
        }
        self
    }

    /// Everything the payload holds.
    pub fn full(&self) -> Cow<'_, Value> {
        match &self.packed {
            None => Cow::Borrowed(&self.value),
            Some(_) => Cow::Owned(self.clone().into()),
        }
    }
}

/// A shorter list takes less memory as it is.
const WORTH_PACKING: usize = 4;

/// Take the lists worth packing out of a payload, leaving null in their place.
fn pack(value: &mut Value) -> Vec<Packed> {
    let mut lists = Vec::new();
    let mut take = |value: &mut Value, place: &[Step], list: fn(&[Value]) -> Option<List>| {
        let items = value
            .as_array()
            .filter(|items| items.len() >= WORTH_PACKING);
        if let Some(list) = items.and_then(|items| list(items)) {
            *value = Value::Null;
            lists.push(Packed {
                place: place.into(),
                list,
            });
        }
    };
    for (key, value) in value.as_object_mut().into_iter().flatten() {
        match (key.as_str(), value) {
            ("meta", Value::Object(meta)) => {
                if let Some(lines) = meta.get_mut("lines") {
                    take(
                        lines,
                        &[Step::Field("meta"), Step::Field("lines")],
                        List::lines,
                    );
                }
            }
            ("stream", Value::Array(records)) => {
                for (index, record) in records.iter_mut().enumerate() {
                    for (key, value) in record.as_object_mut().into_iter().flatten() {
                        let (name, list): (_, fn(&[Value]) -> _) = match key.as_str() {
                            "texts" => ("texts", List::texts),
                            "args" => ("args", List::texts),
                            "dt" => ("dt", List::numbers),
                            _ => continue,
                        };
                        take(
                            value,
                            &[Step::Field("stream"), Step::Item(index), Step::Field(name)],
                            list,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    lists
}

/// A list that was taken out of a payload.
struct Packed {
    place: Box<[Step]>,
    list: List,
}

#[derive(Clone, Copy)]
enum Step {
    Field(&'static str),
    Item(usize),
}

impl Packed {
    fn put_back(&self, value: &mut Value) {
        let place = self.place.iter().fold(value, |value, step| match step {
            Step::Field(name) => &mut value[*name],
            Step::Item(index) => &mut value[*index],
        });
        *place = self.list.value();
    }
}

/// The entries of one list. Each constructor returns `None` for a list that
/// [`value`](Self::value) would not give back exactly.
enum List {
    /// `[{"number": 1, "text": "…"}, …]`
    Lines(Box<[u32]>, Texts),
    Texts(Texts),
    Numbers(Box<[u32]>),
}

/// Texts one after the other, and where each of them ends.
struct Texts {
    text: Box<str>,
    ends: Box<[u32]>,
}

#[derive(Serialize)]
#[serde(crate = "dsh_prelude::serde")]
struct Line<'a> {
    number: u32,
    text: &'a str,
}

fn small_number(value: &Value) -> Option<u32> {
    let Value::Number(number) = value else {
        return None;
    };
    let small = u32::try_from(number.as_u64()?).ok()?;
    (*number == Number::from(small)).then_some(small)
}

impl List {
    fn lines(items: &[Value]) -> Option<Self> {
        let mut numbers = Vec::with_capacity(items.len());
        let texts = Texts::of(items.iter().map(|item| {
            let mut fields = item.as_object()?.iter();
            let ((first, number), (second, text)) = (fields.next()?, fields.next()?);
            if first != "number" || second != "text" || fields.next().is_some() {
                return None;
            }
            numbers.push(small_number(number)?);
            text.as_str()
        }))?;
        Some(Self::Lines(numbers.into(), texts))
    }

    fn texts(items: &[Value]) -> Option<Self> {
        Texts::of(items.iter().map(Value::as_str)).map(Self::Texts)
    }

    fn numbers(items: &[Value]) -> Option<Self> {
        items
            .iter()
            .map(small_number)
            .collect::<Option<_>>()
            .map(Self::Numbers)
    }

    fn value(&self) -> Value {
        match self {
            Self::Lines(numbers, texts) => numbers
                .iter()
                .zip(texts.iter())
                .map(|(number, text)| {
                    let mut fields = serde_json::Map::with_capacity(2);
                    fields.insert("number".into(), (*number).into());
                    fields.insert("text".into(), text.into());
                    Value::Object(fields)
                })
                .collect(),
            Self::Texts(texts) => texts.iter().collect(),
            Self::Numbers(numbers) => numbers.iter().copied().collect(),
        }
    }
}

impl Serialize for List {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Lines(numbers, texts) => {
                let lines = numbers.iter().zip(texts.iter());
                serializer.collect_seq(lines.map(|(&number, text)| Line { number, text }))
            }
            Self::Texts(texts) => serializer.collect_seq(texts.iter()),
            Self::Numbers(numbers) => numbers.serialize(serializer),
        }
    }
}

impl Texts {
    fn of<'a>(items: impl ExactSizeIterator<Item = Option<&'a str>>) -> Option<Self> {
        let mut text = String::new();
        let mut ends = Vec::with_capacity(items.len());
        for item in items {
            text.push_str(item?);
            ends.push(u32::try_from(text.len()).ok()?);
        }
        Some(Self {
            text: text.into(),
            ends: ends.into(),
        })
    }

    fn iter(&self) -> impl Iterator<Item = &str> {
        let mut start = 0;
        self.ends.iter().map(move |&end| {
            let text = &self.text[start..end as usize];
            start = end as usize;
            text
        })
    }
}

/// The part of a payload `depth` steps down, with its packed lists in place.
struct Filled<'a> {
    value: &'a Value,
    lists: &'a [Packed],
    depth: usize,
}

impl<'a> Filled<'a> {
    /// The part one step further down. `lists` has the packed lists that are
    /// not written yet; those of this part come first.
    fn below(
        &self,
        value: &'a Value,
        lists: &mut &'a [Packed],
        is_step: impl Fn(&Step) -> bool,
    ) -> Self {
        let own = lists
            .iter()
            .take_while(|list| is_step(&list.place[self.depth]))
            .count();
        let (own, rest) = lists.split_at(own);
        *lists = rest;
        Self {
            value,
            lists: own,
            depth: self.depth + 1,
        }
    }
}

impl Serialize for Filled<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut lists = self.lists;
        match (lists, self.value) {
            ([packed], _) if packed.place.len() == self.depth => packed.list.serialize(serializer),
            ([_, ..], Value::Object(fields)) => {
                serializer.collect_map(fields.iter().map(|(key, value)| {
                    let part = self.below(
                        value,
                        &mut lists,
                        |step| matches!(step, Step::Field(name) if name == key),
                    );
                    (key, part)
                }))
            }
            ([_, ..], Value::Array(items)) => {
                serializer.collect_seq(items.iter().enumerate().map(|(index, value)| {
                    self.below(
                        value,
                        &mut lists,
                        |step| matches!(step, Step::Item(item) if *item == index),
                    )
                }))
            }
            (_, value) => value.serialize(serializer),
        }
    }
}

impl Deref for EventData {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.value
    }
}

impl DerefMut for EventData {
    fn deref_mut(&mut self) -> &mut Value {
        let value = Arc::make_mut(&mut self.value);
        for list in self.packed.take().iter().flat_map(|lists| lists.iter()) {
            list.put_back(value);
        }
        value
    }
}

impl From<Value> for EventData {
    fn from(value: Value) -> Self {
        Self {
            value: Arc::new(value),
            packed: None,
        }
    }
}

impl From<EventData> for Value {
    fn from(mut data: EventData) -> Self {
        if data.packed.is_some() {
            let _: &mut Value = &mut data;
        }
        Arc::unwrap_or_clone(data.value)
    }
}

impl PartialEq for EventData {
    fn eq(&self, other: &Self) -> bool {
        let same_lists = match (&self.packed, &other.packed) {
            (None, None) => true,
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            _ => false,
        };
        if same_lists {
            Arc::ptr_eq(&self.value, &other.value) || *self.value == *other.value
        } else {
            *self.full() == *other.full()
        }
    }
}

impl PartialEq<Value> for EventData {
    fn eq(&self, other: &Value) -> bool {
        *self.full() == *other
    }
}

impl PartialEq<EventData> for Value {
    fn eq(&self, other: &EventData) -> bool {
        other == self
    }
}

impl fmt::Debug for EventData {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("EventData")
            .field(&*self.full())
            .finish()
    }
}

impl fmt::Display for EventData {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.full().fmt(formatter)
    }
}

impl Serialize for EventData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Filled {
            value: &self.value,
            lists: self.packed.as_deref().unwrap_or_default(),
            depth: 0,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for EventData {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
#[path = "event_data_tests.rs"]
mod tests;
