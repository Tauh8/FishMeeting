use crate::model::id;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextOptions {
    pub speakers: bool,
    pub punctuation: bool,
    pub normalize_numbers: bool,
    pub remove_fillers: bool,
}
impl Default for TextOptions {
    fn default() -> Self {
        Self {
            speakers: true,
            punctuation: true,
            normalize_numbers: true,
            remove_fillers: true,
        }
    }
}
impl TextOptions {
    fn request(&self) -> Value {
        json!({
            "enable_speaker_info":self.speakers, "enable_punc":self.punctuation,
            "enable_itn":self.normalize_numbers, "enable_ddc":self.remove_fillers
        })
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveOptions {
    pub delay: String,
    pub rate: u32,
    #[serde(rename = "silenceMS")]
    pub silence_ms: u32,
    pub word_timestamps: bool,
    pub text: TextOptions,
}
impl Default for LiveOptions {
    fn default() -> Self {
        Self {
            delay: "high".into(),
            rate: 16000,
            silence_ms: 800,
            word_timestamps: true,
            text: TextOptions::default(),
        }
    }
}
impl LiveOptions {
    pub(super) fn rate(&self) -> u32 {
        match self.rate {
            8000 | 16000 | 24000 | 48000 => self.rate,
            _ => 16000,
        }
    }
    pub(super) fn speakers(&self) -> bool {
        self.text.speakers && self.delay != "low"
    }
    pub(super) fn setup(&self, words: &[String]) -> Value {
        let delay = match self.delay.as_str() {
            "low" | "medium" => self.delay.as_str(),
            _ => "high",
        };
        let mut asr = json!({"model":"seed-asr-realtime-2.0","delay":delay});
        if !words.is_empty() {
            asr["keywords"] = json!(&words[..words.len().min(crate::vocabulary::LIMIT)]);
        }
        let mut request = self.text.request();
        request["enable_speaker_info"] = json!(self.speakers());
        request["show_words_timestamps"] = json!(self.word_timestamps);
        json!({"type":"session.create","event_id":id(),
            "session":{"type":"transcription","audio":{"input":{
                "format":{"type":"pcm","rate":self.rate()},
                "transcription":asr,
                "turn_detection":{"type":"server_vad","silence_duration_ms":self.silence_ms.clamp(100,5000)}
            }}},
            "extension":{"request":request}
        })
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileOptions {
    pub streaming: bool,
    pub speaker_mode: String,
    pub detect_language: bool,
    pub split_on_silence: bool,
    #[serde(rename = "silenceMS")]
    pub silence_ms: u32,
    pub text: TextOptions,
}
impl Default for FileOptions {
    fn default() -> Self {
        Self {
            streaming: false,
            speaker_mode: "automatic".into(),
            detect_language: false,
            split_on_silence: false,
            silence_ms: 800,
            text: TextOptions::default(),
        }
    }
}
impl FileOptions {
    pub(crate) fn request(&self, words: &[String]) -> Value {
        let mut request = self.text.request();
        request["model_name"] = json!("bigmodel");
        request["show_utterances"] = json!(true);
        if self.text.speakers && matches!(self.speaker_mode.as_str(), "200" | "300") {
            request["ssd_version"] = json!(self.speaker_mode);
        }
        if self.detect_language {
            request["enable_auto_lang"] = json!(true);
        }
        if self.split_on_silence {
            request["end_window_size"] = json!(self.silence_ms.clamp(300, 5000));
        }
        if !words.is_empty() {
            let terms = words
                .iter()
                .take(crate::vocabulary::LIMIT)
                .map(|w| json!({"word":w}))
                .collect::<Vec<_>>();
            request["corpus"] = json!({"context":json!({"hotwords":terms}).to_string()});
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_options_match_macos_defaults_bounds_and_capabilities() {
        let defaults = LiveOptions::default().setup(&[]);
        let input = &defaults["session"]["audio"]["input"];
        assert_eq!(input["transcription"]["delay"], "high");
        assert_eq!(input["format"]["rate"], 16000);
        assert_eq!(input["turn_detection"]["silence_duration_ms"], 800);
        assert_eq!(
            defaults["extension"]["request"]["enable_speaker_info"],
            true
        );
        assert!(input["transcription"].get("keywords").is_none());
        let live = LiveOptions {
            delay: "low".into(),
            rate: 48000,
            silence_ms: 50,
            word_timestamps: false,
            ..Default::default()
        };
        let setup = live.setup(&vec!["词".into(); 5001]);
        let input = &setup["session"]["audio"]["input"];
        assert_eq!(
            input["transcription"]["keywords"].as_array().unwrap().len(),
            5000
        );
        assert_eq!(input["format"]["rate"], 48000);
        assert_eq!(input["turn_detection"]["silence_duration_ms"], 100);
        assert_eq!(setup["extension"]["request"]["enable_speaker_info"], false);
        assert_eq!(
            setup["extension"]["request"]["show_words_timestamps"],
            false
        );
        let file = FileOptions {
            speaker_mode: "300".into(),
            split_on_silence: true,
            silence_ms: 9999,
            detect_language: true,
            ..Default::default()
        };
        let r = file.request(&["林老师".into()]);
        assert_eq!(r["ssd_version"], "300");
        assert_eq!(r["end_window_size"], 5000);
        assert_eq!(r["enable_auto_lang"], true);
        assert_eq!(r["show_utterances"], true);
        assert_eq!(
            serde_json::from_str::<Value>(r["corpus"]["context"].as_str().unwrap()).unwrap()
                ["hotwords"][0]["word"],
            "林老师"
        );
    }
}
