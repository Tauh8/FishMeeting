// Only typed counters, fixed labels and validated service trace IDs may reach
// this ledger. Never serialize requests, responses, audio, text or identities.
use super::{realtime::Issue, timeline, window::Window};
use crate::model::{id, now, root};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::{
        mpsc::{sync_channel, SyncSender},
        OnceLock,
    },
    time::Instant,
};
use tokio_tungstenite::tungstenite::Error;

const LIMIT: u64 = 1024 * 1024;
const CURRENT: &str = "realtime-asr.jsonl";
const PREVIOUS: &str = "realtime-asr.1.jsonl";

fn append(dir: &Path, line: &[u8], limit: u64) -> io::Result<()> {
    append_named(dir, line, limit, CURRENT, PREVIOUS)
}
fn append_named(dir: &Path, line: &[u8], limit: u64, current: &str, prev: &str) -> io::Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    if line.len() as u64 > limit {
        return Ok(());
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Ok(());
    }
    let path = dir.join(current);
    if let Ok(meta) = path.symlink_metadata() {
        if !meta.is_file() {
            return Ok(());
        }
        if meta.len().saturating_add(line.len() as u64) > limit {
            let previous = dir.join(prev);
            if let Err(e) = fs::remove_file(&previous) {
                if e.kind() != io::ErrorKind::NotFound {
                    return Err(e);
                }
            }
            fs::rename(&path, previous)?;
        }
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    options
        .append(true)
        .create(true)
        .open(path)?
        .write_all(line)
}

// A single worker serializes both tracks. Dropping diagnostics under I/O
// pressure is preferable to delaying an audio packet or a provider reply.
fn enqueue(line: Vec<u8>) {
    queue(line, false)
}
pub(crate) fn model_event(
    stage: &'static str,
    attempt: u8,
    reason: &'static str,
    code: Option<u16>,
) {
    let event = serde_json::json!({"time":now(),"stage":stage,"attempt":attempt,"reason":reason,"status":code});
    queue(format!("{event}\n").into_bytes(), true);
}
fn queue(line: Vec<u8>, model: bool) {
    type Entry = (Vec<u8>, bool);
    static WRITER: OnceLock<Option<SyncSender<Entry>>> = OnceLock::new();
    if let Some(out) = WRITER.get_or_init(|| {
        let (tx, rx) = sync_channel::<Entry>(128);
        std::thread::Builder::new()
            .name("asr-ledger".into())
            .spawn(move || {
                let dir = root().join("Diagnostics");
                for (next, model) in rx {
                    if model {
                        let _ = append_named(
                            &dir,
                            &next,
                            LIMIT,
                            "model-events.jsonl",
                            "model-events.1.jsonl",
                        );
                    } else {
                        let _ = append(&dir, &next, LIMIT);
                    }
                }
            })
            .ok()
            .map(|_| tx)
    }) {
        let _ = out.try_send((line, model));
    }
}

fn safe_code(v: &Value) -> Option<String> {
    if v.is_null() {
        return None;
    }
    Some(
        match v.as_str().unwrap_or_default() {
            c @ ("insufficient_balance"
            | "balance_not_enough"
            | "payment_required"
            | "quota_exceeded"
            | "invalid_request_error"
            | "server_error"
            | "invalid_parameter"
            | "session_conflict"
            | "audio_input_timeout"
            | "session_closed"
            | "session_expired"
            | "model_not_found"
            | "rate_limit_exceeded"
            | "invalid_api_key"
            | "invalid_audio_format"
            | "invalid_audio"
            | "permission_denied"
            | "internal_error"
            | "service_unavailable"
            | "invalid_event"
            | "invalid_request"
            | "concurrency_limit_exceeded"
            | "insufficient_quota") => c,
            _ => "other",
        }
        .to_owned(),
    )
}
fn trace(value: Option<&str>, key: &str) -> Option<String> {
    let v = value?;
    if !(24..=69).contains(&v.len())
        || !v.is_ascii()
        || (!key.trim().is_empty()
            && v.to_ascii_lowercase()
                .contains(&key.trim().to_ascii_lowercase()))
    {
        return None;
    }
    if v.len() == 36 && uuid::Uuid::try_parse(v).is_ok() {
        return Some(v.to_owned());
    }
    let digits = if v[..4].bytes().all(|b| b.is_ascii_alphabetic())
        && matches!(v.as_bytes()[4], b'-' | b'_')
    {
        &v[5..]
    } else {
        v
    };
    ((24..=64).contains(&digits.len())
        && digits[..14].bytes().all(|b| b.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| v.to_owned())
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Report {
    #[serde(skip)]
    since: Option<Instant>,
    #[serde(skip)]
    rate: u32,
    meeting: u64,
    origin: &'static str,
    attempt: usize,
    correlation_id: String,
    pub phase: &'static str,
    http_status: Option<u16>,
    provider_log_id: Option<String>,
    session_id: Option<String>,
    provider_error_code: Option<String>,
    pub close_code: Option<u16>,
    network_code: Option<i32>,
    origin_ms: u64,
    replay_ms: u64,
    sent_ms: u64,
    finalized_through_ms: u64,
    discarded_ms: u64,
    partials: u64,
    finals: u64,
    pub partial_fallbacks: u64,
    pub empty_finals: u64,
    pub emitted: u64,
    pub pending: bool,
    missing_start: u64,
    missing_end: u64,
    malformed_turns: u64,
    malformed_messages: u64,
    first_invalid_word_index: Option<usize>,
    first_invalid_in_partial: Option<bool>,
    last_event: &'static str,
    pub speakers: crate::voice::Counts,
}

impl Report {
    fn ms(&self, samples: usize) -> u64 {
        (samples as u64).saturating_mul(1000) / self.rate.max(1) as u64
    }
    pub fn start(&mut self, meeting: u64, me: bool, w: &Window) {
        *self = Self {
            since: Some(Instant::now()),
            rate: w.rate as u32,
            meeting,
            origin: if me { "mic" } else { "system" },
            phase: "open",
            attempt: self.attempt + 1,
            correlation_id: id(),
            ..Default::default()
        };
        self.rebase(w);
    }
    pub fn rebase(&mut self, w: &Window) {
        self.origin_ms = self.ms(w.cursor);
        self.replay_ms = self.ms(w.high_water.saturating_sub(w.cursor));
        self.progress(w);
    }
    pub fn progress(&mut self, w: &Window) {
        self.sent_ms = self.ms(w.cursor).saturating_sub(self.origin_ms);
        self.finalized_through_ms = self.ms(w.confirmed);
    }
    pub fn rewind(&mut self, w: &Window) {
        self.discarded_ms = self.ms(w.cursor.saturating_sub(w.confirmed));
    }
    pub fn handshake(&mut self, code: u16, log_id: Option<&str>, key: &str) {
        self.http_status = Some(code);
        self.provider_log_id = trace(log_id, key);
    }
    pub fn transport(&mut self, e: Error, key: &str) -> Issue {
        match &e {
            Error::Http(resp) => self.handshake(
                resp.status().as_u16(),
                resp.headers()
                    .get("X-Tt-Logid")
                    .and_then(|v| v.to_str().ok()),
                key,
            ),
            Error::Io(err) => self.network_code = err.raw_os_error(),
            _ => {}
        }
        Issue::transport(e)
    }
    pub fn observe(&mut self, event: &Value, key: &str) {
        if self.since.is_none() {
            return;
        }
        self.last_event = match event["type"].as_str().unwrap_or_default() {
            "session.created" => {
                self.session_id = trace(event["session"]["id"].as_str(), key);
                "created"
            }
            "conversation.item.input_audio_transcription.partial" => {
                self.partials += 1;
                "partial"
            }
            "conversation.item.input_audio_transcription.completed" => {
                self.finals += 1;
                "completed"
            }
            "input_audio_buffer.speech_started" => "speechStarted",
            "input_audio_buffer.speech_stopped" => "speechStopped",
            "input_audio_buffer.committed" => "committed",
            "session.closed" => "closed",
            "session.failed" | "error" | "conversation.item.input_audio_transcription.failed" => {
                self.provider_error_code = safe_code(&event["error"]["code"]);
                "failed"
            }
            _ => "other",
        };
        let first = self.first_invalid_word_index.is_none();
        if let Some(words) = event["words"].as_array() {
            for (i, word) in words.iter().enumerate() {
                if timeline::span(word).is_none() {
                    if self.first_invalid_word_index.is_none() {
                        self.first_invalid_word_index = Some(i);
                        self.first_invalid_in_partial = Some(self.last_event == "partial");
                    }
                    if !word["start_ms"].is_number() {
                        self.missing_start += 1
                    }
                    if !word["end_ms"].is_number() {
                        self.missing_end += 1
                    }
                }
            }
        }
        if let Some(turns) = event["extension"]["segments"].as_array() {
            self.malformed_turns += turns
                .iter()
                .filter(|turn| {
                    timeline::span(turn).is_none_or(|(a, b)| a >= b)
                        || turn["text"].as_str().is_none_or(|s| s.trim().is_empty())
                })
                .count() as u64;
        }
        if first && self.first_invalid_word_index.is_some() {
            self.log("wordTimingFallback", None)
        }
    }
    fn line(&self, stage: &'static str, issue: Option<Issue>) -> Option<Vec<u8>> {
        let mut line = serde_json::to_vec(&serde_json::json!({
            "at":now(),"stage":stage,"category":issue,
            "latencyMs":self.since?.elapsed().as_millis() as u64,
            "liveASR":self,
        }))
        .ok()?;
        line.push(b'\n');
        Some(line)
    }
    pub fn log(&self, stage: &'static str, issue: Option<Issue>) {
        if let Some(line) = self.line(stage, issue) {
            if !cfg!(test) {
                enqueue(line);
            } else {
                #[cfg(test)]
                CAPTURE.with(|rows| {
                    rows.borrow_mut()
                        .push(serde_json::from_slice(&line).unwrap())
                });
            }
        }
    }
    pub fn failure(&mut self, issue: Issue) {
        if issue == Issue::Malformed {
            self.malformed_messages += 1
        }
        self.log("interrupted", Some(issue));
    }
}

#[cfg(test)]
thread_local! {
    static CAPTURE:std::cell::RefCell<Vec<Value>>=const{std::cell::RefCell::new(Vec::new())};
}
#[cfg(test)]
pub(super) fn take_test_rows() -> Vec<Value> {
    CAPTURE.with(|rows| rows.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reports_only_fixed_codes_and_aggregate_timing() {
        let key = "00000000-0000-4000-8000-000000000001";
        let mut r = Report {
            since: Some(Instant::now()),
            ..Default::default()
        };
        r.handshake(101, Some("log_20260901000000AAADDDEE99999"), key);
        r.observe(&json!({"type":"session.created","session":{"id":key}}), key);
        r.observe(&json!({"type":"conversation.item.input_audio_transcription.partial","partial_transcript":"private","words":[{"text":"private","start_ms":5}],"extension":{"segments":[{"text":"private"}]}}),key);
        r.observe(
            &json!({"type":"error","error":{"code":"private","message":key}}),
            key,
        );
        let line =
            String::from_utf8(r.line("requestError", Some(Issue::Request)).unwrap()).unwrap();
        assert!(!line.contains(key) && !line.contains("private"));
        assert_eq!(r.provider_error_code.as_deref(), Some("other"));
        assert_eq!(
            safe_code(&json!("rate_limit_exceeded")).as_deref(),
            Some("rate_limit_exceeded")
        );
        assert_eq!(r.first_invalid_word_index, Some(0));
        assert_eq!(r.first_invalid_in_partial, Some(true));
        assert_eq!(r.missing_end, 1);
        assert_eq!(r.malformed_turns, 1);
        assert!(trace(Some("test_20260901000000AAADDDEE99999"), key).is_some());
    }
    #[test]
    fn rotates_after_limit_and_drops_oversize_records() {
        let dir = std::env::temp_dir().join(id());
        for b in 0..9 {
            append(&dir, &[b, b, b, b, b'\n'], 10).unwrap();
        }
        append(&dir, &[0; 100], 10).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(dir.join(CURRENT).metadata().unwrap().len(), 5);
        assert_eq!(dir.join(PREVIOUS).metadata().unwrap().len(), 10);
        fs::remove_dir_all(dir).unwrap();
    }
}
