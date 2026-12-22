// This module is only built for macOS tests. The same fixture is checked using
// Swift's live protocol, file encoder, event timeline and roll-call matcher.
use super::{timeline::Timeline, FileOptions, LiveOptions};
use serde_json::{json, Value};

#[test]
fn swift_rust_backend_contract() {
    let contract: Value = serde_json::from_str(include_str!("../tests/backend.json")).unwrap();
    for sample in contract["requests"].as_array().unwrap() {
        let live: LiveOptions = serde_json::from_value(sample["live"].clone()).unwrap();
        let file: FileOptions = serde_json::from_value(sample["file"].clone()).unwrap();
        let words: Vec<String> = serde_json::from_value(sample["terms"].clone()).unwrap();
        let mut request = live.setup(&words);
        request.as_object_mut().unwrap().remove("event_id");
        assert_eq!(request, sample["setup"]);
        assert_eq!(file.request(&words), sample["upload"]);
    }
    for sample in contract["calls"].as_array().unwrap() {
        let text = sample["text"].as_str().unwrap();
        assert_eq!(
            crate::reminders::roll_call(text),
            sample["alert"].as_bool().unwrap(),
            "{text}"
        );
    }
    let mut clock = Timeline::new(20., true);
    let lines = contract["events"].as_array().unwrap().iter()
        .flat_map(|event| clock.accept(event,5.).lines)
        .map(|l| json!({"start":l.start,"end":l.end,"text":l.text,"words":l.words.iter().map(|w|&w.text).collect::<Vec<_>>() }))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), contract["lines"].as_array().unwrap().len());
    for (row, expected) in lines.iter().zip(contract["lines"].as_array().unwrap()) {
        for field in ["start", "end"] {
            assert_eq!(row[field].as_f64(), expected[field].as_f64());
        }
        for field in ["words", "text"] {
            assert_eq!(row[field], expected[field]);
        }
    }
}

#[test]
fn mixed_microphone_echo_preserves_real_replies_like_swift() {
    let contract: Value = serde_json::from_str(include_str!("../tests/backend.json")).unwrap();
    let mut lines = contract["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let start = row["start"].as_f64().unwrap();
            crate::model::Line {
                id: crate::model::id(),
                text: row["text"].as_str().unwrap().to_owned(),
                speaker: row["speaker"].as_str().unwrap().to_owned(),
                start,
                end: start + 1.,
                words: Default::default(),
            }
        })
        .collect::<Vec<_>>();
    crate::echo::filter(&mut lines);
    assert_eq!(
        json!(lines.iter().map(|l| &l.text).collect::<Vec<_>>()),
        contract["echo"]
    );
}
