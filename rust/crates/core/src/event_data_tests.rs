use super::*;
use dsh_prelude::serde_json::{from_str, json, to_string, to_value};

fn some_lines() -> Value {
    json!([
        { "number": 7, "text": "fn main() {" },
        { "number": 8, "text": "" },
        { "number": 20, "text": "\t\"ü\\u0000\u{0} 日本 🐳\r" },
        { "number": 21, "text": "}" },
    ])
}

fn read_result(lines: Value) -> Value {
    json!({
        "turn": 1,
        "step": 2,
        "message": { "role": "tool", "content": [{ "type": "text", "text": "7: fn main() {" }] },
        "meta": { "path": "/a.rs", "offset": 7, "lines": lines, "lang": "rust" },
    })
}

fn answer() -> Value {
    json!({
        "turn": 1,
        "message": { "content": [{ "type": "text", "text": "Hello" }], "dt": [1, 2, 3, 4, 5] },
        "stream": [
            { "type": "chunk", "time": 1, "chunk": { "type": "block-start", "index": 0 } },
            { "type": "text-chunks", "time0": 2, "index": 0, "dt": [0, 3, 0, 9], "texts": ["H", "", "el", "l", "o 🐳"] },
            { "type": "text-chunks", "time0": 8, "index": 0, "dt": [1], "texts": ["short", " one"] },
            { "type": "tool-call-chunks", "time0": 9, "index": 1, "dt": [1, -2, 3, 4], "id": "a", "name": "read",
              "args": ["{", "\"a\"", ":", "1", "}"] },
            { "type": "chunk", "time": 9, "chunk": { "type": "finish", "texts": ["a", "b", "c", "d"] } },
        ],
        "usage": { "outputTokens": 5 },
    })
}

#[test]
fn a_packed_payload_is_the_same_json_as_before() {
    for value in [read_result(some_lines()), answer()] {
        let packed = EventData::from(value.clone()).packed();
        assert!(packed.packed.is_some());
        assert_ne!(*packed, value);

        let text = value.to_string();
        assert_eq!(to_string(&packed).unwrap(), text);
        assert_eq!(packed.to_string(), text);
        assert_eq!(to_value(&packed).unwrap().to_string(), text);
        assert_eq!(packed.full().to_string(), text);
        assert_eq!(Value::from(packed.clone()).to_string(), text);
        assert_eq!(
            format!("{packed:?}"),
            format!("{:?}", EventData::from(value))
        );
        assert_eq!(packed.clone().packed().to_string(), text);
    }
}

#[test]
fn only_long_lists_of_short_entries_are_packed() {
    let read = EventData::from(read_result(some_lines())).packed();
    assert!(read["meta"]["lines"].is_null());
    assert_eq!(read["meta"]["path"], "/a.rs");

    let packed = EventData::from(answer()).packed();
    let (stream, before) = (&packed["stream"], &answer()["stream"]);
    assert!(
        stream[1]["texts"].is_null() && stream[1]["dt"].is_null() && stream[3]["args"].is_null()
    );
    assert_eq!(
        stream[3]["dt"], before[3]["dt"],
        "a time that goes back does not fit"
    );
    for index in [0, 2, 4] {
        assert_eq!(stream[index], before[index]);
    }
    assert_eq!(packed["message"], answer()["message"]);
}

#[test]
fn packing_does_not_change_what_a_payload_equals() {
    let mut other = read_result(some_lines());
    other["meta"]["lines"][1]["text"] = json!("changed");
    for (value, other) in [
        (read_result(some_lines()), other),
        (answer(), read_result(some_lines())),
    ] {
        let (packed, plain) = (
            EventData::from(value.clone()).packed(),
            EventData::from(value.clone()),
        );
        assert_eq!(packed, packed.clone());
        assert_eq!(packed, plain);
        assert_eq!(plain, packed);
        assert_eq!(packed, EventData::from(value.clone()).packed());
        assert_eq!(packed, value);
        assert_eq!(value, packed);
        assert_ne!(packed, EventData::from(other.clone()).packed());
        assert_ne!(packed, other);
    }
}

#[test]
fn writing_to_a_packed_payload_brings_its_lists_back() {
    for mut value in [read_result(some_lines()), answer()] {
        let packed = EventData::from(value.clone()).packed();
        let mut copy = packed.clone();
        copy["turn"] = json!(5);
        assert_eq!(packed.to_string(), value.to_string());
        value["turn"] = json!(5);
        assert_eq!(*copy, value);
    }
}

#[test]
fn lines_that_would_not_come_back_the_same_stay_as_they_are() {
    let rest = |first: Value| {
        let mut lines = some_lines();
        lines[0] = first;
        lines
    };
    for lines in [
        json!([]),
        json!(null),
        json!("text"),
        json!(some_lines().as_array().unwrap()[..WORTH_PACKING - 1]),
        rest(json!({ "number": 1, "text": "a", "more": true })),
        rest(json!({ "number": 1 })),
        rest(json!({ "number": 1.0, "text": "a" })),
        rest(json!({ "number": -1, "text": "a" })),
        rest(json!({ "number": u64::MAX, "text": "a" })),
        rest(json!({ "number": "1", "text": "a" })),
        rest(json!("b")),
    ] {
        let value = read_result(lines);
        let data = EventData::from(value.clone()).packed();
        assert!(data.packed.is_none(), "{value}");
        assert_eq!(*data, value);
    }
    let turned = read_result(rest(json!({ "text": "a", "number": 1 })));
    for value in [
        json!(null),
        json!({}),
        json!({ "meta": null }),
        json!({ "meta": [], "stream": {} }),
        turned,
    ] {
        assert_eq!(
            EventData::from(value.clone()).packed().to_string(),
            value.to_string()
        );
    }
}

#[test]
fn a_parsed_payload_shows_its_lists() {
    for value in [read_result(some_lines()), answer()] {
        let parsed: EventData = from_str(&value.to_string()).unwrap();
        assert_eq!(*parsed, value);
    }
}
