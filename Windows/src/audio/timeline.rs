// The service clock and item IDs reset on every socket. Keep partials local to
// that socket; all final line times handed to the app are on the recording clock.
use crate::model::{id, Line};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Timeline {
    pub origin: f64,
    #[cfg(target_os = "macos")]
    retain_words: bool,
    previous_end: f64,
    starts: HashMap<String, f64>,
    ends: HashMap<String, f64>,
    drafts: HashMap<String, String>,
    completed: HashSet<String>,
}
#[derive(Default)]
pub(super) struct Update {
    pub draft: Option<String>,
    pub lines: Vec<Line>,
    pub recovered: bool,
    pub empty: bool,
}

fn time(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|t| (0.0..=864000000.).contains(t))
        .map(|ms| ms / 1000.)
}
pub(super) fn span(v: &Value) -> Option<(f64, f64)> {
    let a = time(&v["start_ms"])?;
    let b = time(&v["end_ms"])?;
    (b >= a).then_some((a, b))
}
fn clean(s: &str) -> String {
    s.lines()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}
pub(crate) fn speaker_id(v: &Value) -> Option<String> {
    v.as_str()
        .map(|s| s.trim().to_owned())
        .or_else(|| v.as_i64().map(|n| n.to_string()))
        .filter(|s| !s.is_empty() && s != "-1")
}

impl Timeline {
    pub fn new(origin: f64, _retain_words: bool) -> Self {
        Self {
            origin,
            #[cfg(target_os = "macos")]
            retain_words: _retain_words,
            ..Default::default()
        }
    }
    pub fn pending(&self) -> bool {
        !self.drafts.is_empty()
    }
    pub fn accept(&mut self, event: &Value, sent_seconds: f64) -> Update {
        let mut out = Update::default();
        let Some(item) = event["item_id"].as_str() else {
            return out;
        };
        if self.completed.contains(item) {
            return out;
        }
        match event["type"].as_str().unwrap_or_default() {
            "input_audio_buffer.speech_started" => {
                if let Some(t) = time(&event["audio_start_ms"]) {
                    self.starts.insert(item.to_owned(), t);
                }
                return out;
            }
            "input_audio_buffer.speech_stopped" => {
                if let Some(t) = time(&event["audio_end_ms"]) {
                    self.ends.insert(item.to_owned(), t);
                }
                return out;
            }
            "conversation.item.input_audio_transcription.partial" => {
                let text = clean(event["partial_transcript"].as_str().unwrap_or_default());
                if text.chars().count() >= 4 {
                    if self.drafts.len() >= 32 && !self.drafts.contains_key(item) {
                        self.drafts.clear();
                    }
                    self.drafts.insert(item.into(), text.clone());
                }
                if !text.is_empty() {
                    out.draft = Some(text);
                }
                return out;
            }
            "conversation.item.input_audio_transcription.completed" => {}
            _ => return out,
        }
        self.completed.insert(item.to_owned());
        let draft = self.drafts.remove(item);
        let start = self.starts.remove(item).unwrap_or(self.previous_end);
        let turns = event["extension"]["segments"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        // usage can extend into the next utterance, so prefer speech_stopped,
        // then actual turn/word timing. Bad optional words never drop a sentence.
        let latest = |xs: &[Value]| xs.iter().filter_map(span).map(|(_, b)| b).reduce(f64::max);
        let end = self
            .ends
            .remove(item)
            .or_else(|| latest(turns))
            .or_else(|| latest(event["words"].as_array()?))
            .or_else(|| time(&event["usage"]["audio_duration_ms"]))
            .unwrap_or(sent_seconds)
            .max(start);
        self.previous_end = self.previous_end.max(end);
        // Retain word times on the same absolute recording clock as turns.
        // An invalid word is skipped without dropping its enclosing utterance.
        #[cfg(target_os = "macos")]
        let words = || {
            event["words"]
                .as_array()
                .filter(|_| self.retain_words)
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    let (a, b) = span(w)?;
                    let text = w["text"].as_str()?.trim();
                    (!text.is_empty()).then(|| crate::model::TimedWord {
                        text: text.to_owned(),
                        start: self.origin + a,
                        end: self.origin + b,
                    })
                })
        };
        if !turns.is_empty() {
            #[cfg(target_os = "macos")]
            let timed = words().collect::<Vec<_>>();
            // Accept the speaker segmentation only if every segment is usable.
            // Otherwise one corrupt segment would silently discard the rest.
            let parsed: Option<Vec<_>> = turns
                .iter()
                .map(|row| {
                    let (a, b) = span(row)?;
                    let text = clean(row["text"].as_str()?);
                    (b > a && !text.is_empty()).then(|| Line {
                        #[cfg(target_os = "macos")]
                        words: timed
                            .iter()
                            .filter(|w| w.start >= self.origin + a && w.start < self.origin + b)
                            .cloned()
                            .collect(),
                        id: id(),
                        start: self.origin + a,
                        end: self.origin + b,
                        speaker: speaker_id(&row["speaker"]).unwrap_or_default(),
                        text,
                    })
                })
                .collect();
            if let Some(lines) = parsed {
                out.lines = lines;
                return out;
            }
        }
        let mut text = clean(event["transcript"].as_str().unwrap_or_default());
        if text.is_empty() {
            text = clean(
                &turns
                    .iter()
                    .filter_map(|s| s["text"].as_str())
                    .collect::<String>(),
            );
        }
        if text.is_empty() {
            if let Some(saved) = draft.filter(|_| end - start >= 1.5) {
                out.recovered = true;
                text = saved;
            } else {
                out.empty = end - start >= 2.;
                out.draft = Some(String::new()); // clear any stale short interjection
                return out;
            }
        }
        out.lines.push(Line {
            #[cfg(target_os = "macos")]
            words: words().collect(),
            id: id(),
            start: self.origin + start,
            end: self.origin + end,
            speaker: String::new(),
            text,
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn complete(item: &str) -> Value {
        json!({"type":"conversation.item.input_audio_transcription.completed","item_id":item})
    }
    fn partial(item: &str, text: &str) -> Value {
        json!({"type":"conversation.item.input_audio_transcription.partial","item_id":item,"partial_transcript":text})
    }
    #[test]
    fn malformed_turns_keep_transcript_and_prefer_known_timing() {
        let mut t = Timeline::new(11., true);
        let mut event = complete("1");
        event["transcript"] = json!("全句\n保留");
        event["extension"] = json!({"segments":[{"start_ms":100,"end_ms":1100,"text":"全句","speaker":"A"},{"end_ms":1200,"text":"保留"}]});
        event["usage"] = json!({"audio_duration_ms":6800});
        t.accept(
            &json!({"type":"input_audio_buffer.speech_stopped","item_id":"1","audio_end_ms":1500}),
            3.,
        );
        let line = t.accept(&event, 7.).lines.remove(0);
        assert_eq!((line.start, line.end), (11., 12.5));
        assert_eq!(line.text, "全句 保留");
        assert!(line.speaker.is_empty());
        assert!(t.accept(&event, 8.).lines.is_empty());
        assert!(t.accept(&partial("1", "迟到的草稿"), 9.).draft.is_none());
        event["item_id"] = json!("2");
        event["extension"] = Value::Null;
        event["words"] = json!([{"text":"全句","start_ms":1500,"end_ms":3100},{"text":"保留"}]);
        let line = t.accept(&event, 7.).lines.remove(0);
        assert_eq!((line.start, line.end), (12.5, 14.1));
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn optional_words_keep_absolute_times_skip_missing_fields_and_preserve_legacy_notes() {
        let mut event = complete("w");
        event["extension"] = json!({"segments":[{"start_ms":100,"end_ms":500,"text":"第一"},{"start_ms":500,"end_ms":800,"text":"第二"}]});
        event["words"] = json!([{"text":"第一","start_ms":110,"end_ms":490},{"text":"虚词"},{"text":"第二","start_ms":500,"end_ms":800}]);
        let rows = Timeline::new(2., true).accept(&event, 1.).lines;
        assert_eq!(rows[0].words.len(), 1);
        assert_eq!(rows[1].words.len(), 1);
        assert_eq!(rows[0].words[0].text, "第一");
        assert_eq!(rows[1].words[0].start, 2.5);
        let saved = serde_json::to_value(&rows[1]).unwrap();
        let loaded: Line = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded.words[0].end, 2.8);
        let row = Timeline::new(0., false).accept(&event, 1.).lines.remove(0);
        assert!(row.words.is_empty());
        let old = serde_json::to_value(row).unwrap();
        assert!(old.get("words").is_none());
        assert!(serde_json::from_value::<Line>(old)
            .unwrap()
            .words
            .is_empty());
    }
    #[test]
    fn draft_never_leaks_to_short_or_different_item() {
        let mut t = Timeline::new(0., true);
        t.accept(&partial("1", "不能丢失这一句"), 1.);
        assert!(t.pending());
        let u = t.accept(&complete("1"), 2.);
        assert!(u.recovered);
        assert_eq!(u.lines[0].text, "不能丢失这一句");
        assert!(!t.pending());
        t.accept(&partial("2", "不要恢复短句"), 2.);
        assert!(t.accept(&complete("2"), 3.).lines.is_empty());
        t.accept(&partial("3", "嗯嗯"), 3.);
        assert!(t.accept(&complete("3"), 5.).empty);
        assert!(t.accept(&complete("4"), 7.).empty);
    }
    #[test]
    fn speaker_turns_use_absolute_times_and_no_unassigned_id() {
        let mut t = Timeline::new(4., true);
        let mut event = complete("1");
        event["extension"] = json!({"segments":[{"text":"一","start_ms":400,"end_ms":1200,"speaker":0},{"text":"二","start_ms":1300,"end_ms":1600,"speaker":"-1"}]});
        let lines = t.accept(&event, 3.).lines;
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].start, lines[1].end), (4.4, 5.6));
        assert_eq!(lines[0].speaker, "0");
        assert!(lines[1].speaker.is_empty());
    }
}
