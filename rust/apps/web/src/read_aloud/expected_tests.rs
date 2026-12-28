//! Reduction and segmentation match the outputs rc.3's own `speech-text.ts`
//! and `segments.ts` produced for the same inputs (`expected.json`).

use serde_json::Value;

use super::segments::{SegmentRule, TextRange, segment_speech, speech_estimate_ms};
use super::speech_text::speech_text;

fn expected() -> Value {
    serde_json::from_str(include_str!("expected.json")).expect("expected cases")
}

fn rule(value: &Value) -> SegmentRule {
    SegmentRule {
        target_ms: value["targetMs"].as_f64().expect("target"),
        max_characters: value["maxCharacters"].as_u64().expect("max") as usize,
    }
}

fn ranges(value: &Value) -> Vec<TextRange> {
    serde_json::from_value(value.clone()).expect("ranges")
}

#[test]
fn markdown_reduces_to_the_text_rc3_reads() {
    let mut failures = Vec::new();
    for case in expected()["speech"].as_array().expect("speech cases") {
        let markdown = case[0].as_str().expect("markdown");
        let expected = case[1].as_str().expect("text");
        let actual = speech_text(markdown);
        if actual != expected {
            failures.push(format!("{markdown:?}\n  expected {expected:?}\n  actual   {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn spoken_length_estimates_match_rc3() {
    for case in expected()["estimate"].as_array().expect("estimate cases") {
        let text = case[0].as_str().expect("text");
        assert_eq!(speech_estimate_ms(text), case[1].as_f64().expect("ms"), "{text:?}");
    }
}

#[test]
fn segments_match_rc3_for_every_rule() {
    let mut failures = Vec::new();
    for case in expected()["segments"].as_array().expect("segment cases") {
        let text = case[0].as_str().expect("text");
        let actual = segment_speech(text, rule(&case[1]));
        let expected = ranges(&case[2]);
        if actual != expected {
            failures.push(format!(
                "{:?} {:?}\n  expected {expected:?}\n  actual   {actual:?}",
                &text[..text.len().min(40)],
                case[1]
            ));
        }
    }
    assert!(failures.is_empty(), "{} mismatches:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn reduced_replies_segment_as_rc3_does() {
    let rule = SegmentRule { target_ms: 3000.0, max_characters: 5000 };
    for case in expected()["pipeline"].as_array().expect("pipeline cases") {
        let markdown = case[0].as_str().expect("markdown");
        assert_eq!(segment_speech(&speech_text(markdown), rule), ranges(&case[1]), "{markdown:?}");
    }
}
