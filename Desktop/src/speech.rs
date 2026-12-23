// Doubao Seed-TTS 3.0. Synthesis and playback are never performed on the UI
// or capture threads. Audio is consumed one paragraph at a time in memory.
use crate::{
    model::{id, Config, Note},
    Event,
};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui::{self, Ui};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::Cursor,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Duration,
};
use tokio::sync::oneshot;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VoiceOptions {
    pub key: String,
    pub voice: String,
    pub speed: f64,
    pub volume: f64,
    pub pitch: i32,
    pub quality_first: bool,
    pub sample_rate: u32,
    pub language: String,
}
impl Default for VoiceOptions {
    fn default() -> Self {
        Self {
            key: String::new(),
            voice: "multi_female_tuanzi_v3_uranus_bigtts".into(),
            speed: 1.,
            volume: 1.,
            pitch: 0,
            quality_first: true,
            sample_rate: 24000,
            language: "auto".into(),
        }
    }
}

// Voice preferences are
// separate from the selected ASR channel and never supply credential fields.
pub fn import_options(
    stored: &Value,
    name: Option<&str>,
    speed: f64,
    store: &Value,
    o: &mut VoiceOptions,
) {
    if let Ok(opts) = serde_json::from_value::<VoiceOptions>(stored.clone()) {
        o.sample_rate = opts.sample_rate;
        o.language = opts.language;
        o.volume = opts.volume;
        o.pitch = opts.pitch;
        o.quality_first = opts.quality_first;
    }
    if let Some(voice) = name {
        o.voice = voice.to_string()
    }
    if (0.5..=2.).contains(&speed) {
        o.speed = speed;
    }
    if let Some(key) = store["values"]["doubao.tts.v3.apiKey"]
        .as_str()
        .filter(|key| !key.trim().is_empty())
    {
        o.key = key.to_string();
    }
}

pub fn settings(ui: &mut Ui, o: &mut VoiceOptions) {
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("语音密钥");
            ui.add(
                egui::TextEdit::singleline(&mut o.key)
                    .password(true)
                    .hint_text("留空使用豆包语音 API Key")
                    .desired_width(280.),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("音色");
            for (name, voice) in [
                ("团子", "multi_female_tuanzi_v3_uranus_bigtts"),
                ("悠悠君子", "multi_male_youyoujunzi_v3_uranus_bigtts"),
                ("知性女声", "multi_female_zhixingnv_v3_uranus_bigtts"),
                ("云舟", "multi_male_m191_v3_uranus_bigtts"),
                ("温柔小雅", "multi_female_wenrouxiaoya_v3_uranus_bigtts"),
                ("小天", "multi_male_taocheng_v3_uranus_bigtts"),
                ("阳光青年", "multi_male_yangguangqingnian_v3_uranus_bigtts"),
                ("Jamie", "multi_male_jamie_v3_uranus_bigtts"),
            ] {
                ui.selectable_value(&mut o.voice, voice.to_owned(), name);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("音色 ID");
            ui.add(egui::TextEdit::singleline(&mut o.voice).desired_width(280.));
            if ui.button("默认音色").clicked() {
                o.voice = VoiceOptions::default().voice;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("语言");
            for (value, title) in [
                ("auto", "自动"),
                ("zh", "中"),
                ("en", "英"),
                ("ja", "日"),
                ("ko", "韩"),
                ("fr", "法"),
                ("de", "德"),
                ("es", "西"),
            ] {
                ui.selectable_value(&mut o.language, value.to_owned(), title);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("采样率");
            for rate in [16000, 24000, 44100, 48000] {
                ui.selectable_value(
                    &mut o.sample_rate,
                    rate,
                    format!("{} kHz", rate as f32 / 1000.),
                );
            }
            ui.checkbox(&mut o.quality_first, "音质优先");
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::Slider::new(&mut o.speed, 0.5..=2.)
                    .step_by(0.05)
                    .text("语速"),
            );
            ui.add(
                egui::Slider::new(&mut o.volume, 0.5..=2.)
                    .step_by(0.05)
                    .text("音量"),
            );
            ui.add(egui::Slider::new(&mut o.pitch, -12..=12).text("音调"));
        });
    });
}

fn paragraphs(text: &str) -> Vec<String> {
    let links = Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap();
    let marks = Regex::new(r"(?m)^[ \t]*[#>•\-]+[ \t]*|\*\*|__|\x60").unwrap();
    let cleaned = links.replace_all(text, "$1");
    let cleaned = marks.replace_all(&cleaned, "").replace('|', " ");
    let mut rest = cleaned.trim();
    let mut result = Vec::new();
    while !rest.is_empty() {
        let mut cut = rest.len();
        let mut split = None;
        for (i, (offset, ch)) in rest.char_indices().enumerate() {
            if i == 320 {
                cut = split.unwrap_or(offset);
                break;
            }
            if i > 90 && "。？！.!?；\n".contains(ch) {
                split = Some(offset + ch.len_utf8());
            }
        }
        let chunk = rest[..cut].trim();
        if !chunk.is_empty() {
            result.push(chunk.to_owned());
        }
        rest = &rest[cut..];
    }
    result
}

fn request(client: &reqwest::Client, text: &str, o: &VoiceOptions) -> Result<reqwest::Request> {
    let voice = o.voice.trim();
    ensure!(
        (1..=180).contains(&voice.len())
            && voice
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "请检查豆包 TTS 3.0 音色 ID"
    );
    ensure!(
        !o.key.trim().is_empty(),
        "请在纪要朗读设置中填写豆包语音 API Key"
    );
    let rate = match o.sample_rate {
        16000 | 24000 | 44100 | 48000 => o.sample_rate,
        _ => 24000,
    };
    let lang = match o.language.as_str() {
        "zh" | "en" | "ja" | "ko" | "fr" | "de" | "es" => o.language.as_str(),
        _ => "auto",
    };
    Ok(client
        .post(format!(
            "https://voice.cn-beijing.volces.com/api/v3/text-to-speech/{voice}/streaming"
        ))
        .header("X-Api-Key", o.key.trim())
        .header("X-Request-Id", id())
        .json(&json!({
            "text":text,"model_id":"doubao-seed-tts-3.0",
            "language_code":lang,
            "output_format":{"format":"mp3","sample_rate":rate},
            "voice_settings":{
                "speed":o.speed.clamp(0.5,2.),"volume":o.volume.clamp(0.5,2.),
                "pitch":o.pitch.clamp(-12,12),"fidelity_boost":o.quality_first
            },
            "enable_subtitle":false,"enable_inline_tag":false
        }))
        .build()?)
}

const INVALID: &str = "未收到完整朗读音频，请检查音色和服务权限";
#[derive(Default)]
struct AudioResponse {
    line: Vec<u8>,
    audio: Vec<u8>,
}
impl AudioResponse {
    fn append(&mut self, bytes: &[u8]) -> Result<bool> {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            ensure!(
                self.line.len() + part.len() <= 24 * 1024 * 1024,
                "朗读响应过大"
            );
            self.line.extend(part);
            if !part.ends_with(b"\n") {
                continue;
            }
            let raw = std::mem::take(&mut self.line);
            if raw.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let row: Value = serde_json::from_slice(&raw).context(INVALID)?;
            ensure!(row.is_object(), "{INVALID}");
            match row["event"].as_str() {
                Some("audio") => {
                    let bytes = STANDARD
                        .decode(row["audio"].as_str().context(INVALID)?)
                        .context(INVALID)?;
                    ensure!(
                        self.audio.len() + bytes.len() <= 16 * 1024 * 1024,
                        "单段朗读音频超过 16 MB"
                    );
                    self.audio.extend(bytes);
                }
                Some("final") => {
                    ensure!(
                        !self.audio.is_empty() && row["reason"] == "TTS_STREAM_FINAL_REASON_CLOSED",
                        "{INVALID}"
                    );
                    return Ok(true);
                }
                Some("error") => anyhow::bail!(INVALID),
                _ => {}
            }
        }
        Ok(false)
    }
}

async fn synthesize(client: &reqwest::Client, text: &str, o: &VoiceOptions) -> Result<Vec<u8>> {
    let mut response = client
        .execute(request(client, text, o)?)
        .await
        .context("无法连接豆包朗读服务")?;
    ensure!(
        response.status().as_u16() == 200,
        "豆包朗读请求失败（HTTP {}），请检查密钥、音色和额度",
        response.status().as_u16()
    );
    let mut result = AudioResponse::default();
    while let Some(bytes) = response.chunk().await.context(INVALID)? {
        if result.append(&bytes)? {
            return Ok(result.audio);
        }
    }
    ensure!(result.append(b"\n")?, "{INVALID}");
    Ok(result.audio)
}

#[derive(Default)]
struct Progress {
    paused: AtomicBool,
    index: AtomicUsize,
    speaking: AtomicBool,
}
async fn play(chunks: Vec<String>, options: VoiceOptions, p: &Progress) -> Result<()> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(60))
        .build()?;
    let (_stream, handle) = rodio::OutputStream::try_default().context("无法打开音频输出设备")?;
    let sink = rodio::Sink::try_new(&handle)?;
    for (i, text) in chunks.into_iter().enumerate() {
        p.index.store(i + 1, Ordering::Release);
        p.speaking.store(false, Ordering::Release);
        let bytes = synthesize(&client, &text, &options).await?;
        let source = rodio::Decoder::new(Cursor::new(bytes)).context(INVALID)?;
        if p.paused.load(Ordering::Acquire) {
            sink.pause();
        }
        sink.append(source);
        p.speaking.store(true, Ordering::Release);
        while !sink.empty() || p.paused.load(Ordering::Acquire) {
            if p.paused.load(Ordering::Acquire) {
                sink.pause()
            } else {
                sink.play()
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    Ok(())
}
struct Job {
    progress: Arc<Progress>,
    total: usize,
    _cancel: oneshot::Sender<()>,
    handle: std::thread::JoinHandle<()>,
}
#[derive(Default)]
pub struct Reader {
    current: Option<Job>,
}
impl Reader {
    pub fn stop(&mut self) {
        self.current = None;
    }
    pub fn controls(
        &mut self,
        ui: &mut Ui,
        n: &Note,
        c: &Config,
        tx: &Sender<Event>,
        player: &mut Option<crate::audio::Playback>,
    ) {
        self.play_button(ui, Some(n), c, tx, player)
    }

    pub fn play_button(
        &mut self,
        ui: &mut Ui,
        note: Option<&Note>,
        c: &Config,
        tx: &Sender<Event>,
        player: &mut Option<crate::audio::Playback>,
    ) {
        if self
            .current
            .as_ref()
            .is_some_and(|j| j.handle.is_finished())
        {
            self.stop();
        }
        if let Some(job) = &self.current {
            let paused = job.progress.paused.load(Ordering::Acquire);
            let index = job.progress.index.load(Ordering::Acquire).max(1);
            let action = if paused {
                "继续"
            } else if job.progress.speaking.load(Ordering::Acquire) {
                "暂停"
            } else {
                "合成中"
            };
            if ui
                .button(format!("{action} {index}/{}", job.total))
                .clicked()
            {
                job.progress.paused.store(!paused, Ordering::Release);
            }
            if ui.button("停止朗读").clicked() {
                self.stop();
            }
        } else if ui
            .button(if note.is_some() {
                "朗读纪要"
            } else {
                "试听音色"
            })
            .clicked()
        {
            let mut options = c.tts.clone();
            if options.key.trim().is_empty() {
                options.key.clone_from(&c.speech);
            }
            if options.key.trim().is_empty() {
                let _ = tx.send(Event::Notice(
                    "请在纪要朗读设置中填写豆包语音 API Key".into(),
                ));
                return;
            }
            let chunks = if let Some(n) = note {
                let mut text = vec![n.title.as_str()];
                for point in &n.points {
                    text.push(&point.text);
                    text.extend(point.caption.as_deref());
                    text.extend(point.after.as_deref());
                }
                if !n.tasks.is_empty() {
                    text.push("行动项");
                    text.extend(n.tasks.iter().map(|t| t.text.as_str()));
                }
                paragraphs(&text.join("\n"))
            } else {
                vec!["你好，我是会议助手。今天的会议纪要已经整理好了。".to_owned()]
            };
            if chunks.is_empty() {
                return;
            }
            *player = None;
            let total = chunks.len();
            let progress = Arc::new(Progress::default());
            let p = progress.clone();
            let tx = tx.clone();
            let (cancel, mut receiver) = oneshot::channel();
            let handle = std::thread::spawn(move || {
                let run = || -> Result<()> {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    rt.block_on(async {
                        tokio::select! {
                            biased;
                            _=&mut receiver=>Ok(()),
                            result=play(chunks,options,&p)=>result
                        }
                    })
                };
                if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
                    .unwrap_or_else(|_| Err(anyhow::anyhow!(INVALID)))
                {
                    let _ = tx.send(Event::Notice(e.to_string()));
                }
            });
            self.current = Some(Job {
                progress,
                total,
                _cancel: cancel,
                handle,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seed_tts_uses_fixed_host_limits_and_jsonl() {
        let mut o = VoiceOptions {
            key: "test-key".into(),
            language: "en".into(),
            pitch: 30,
            volume: 3.,
            speed: 0.,
            sample_rate: 48000,
            ..Default::default()
        };
        let client = reqwest::Client::new();
        let r = request(&client, "示例", &o).unwrap();
        assert_eq!(r.url().host_str(), Some("voice.cn-beijing.volces.com"));
        assert_eq!(r.headers()["X-Api-Key"], "test-key");
        let body: Value = serde_json::from_slice(r.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["model_id"], "doubao-seed-tts-3.0");
        assert_eq!(body["voice_settings"]["pitch"], 12);
        assert_eq!(body["voice_settings"]["volume"], 2.);
        assert_eq!(body["voice_settings"]["speed"], 0.5);
        assert_eq!(body["output_format"]["sample_rate"], 48000);
        assert_eq!(body["language_code"], "en");
        o.voice = "../another".into();
        assert!(request(&client, "", &o).is_err());
        let mut audio = AudioResponse::default();
        for b in b"{\"event\":\"audio\",\"audio\":\"YQ==\"}\n" {
            assert!(!audio.append(&[*b]).unwrap());
        }
        assert!(audio
            .append(b"{\"event\":\"final\",\"reason\":\"TTS_STREAM_FINAL_REASON_CLOSED\"}\n")
            .unwrap());
        assert_eq!(audio.audio, b"a");
        assert!(AudioResponse::default()
            .append(b"{\"event\":\"final\"}\n")
            .is_err());
    }
    #[test]
    fn segmentation_keeps_text_and_omits_markdown_and_url() {
        let notes = format!(
            "# **开会** [重点](https://example.test)\n{}。{}",
            "甲".repeat(120),
            "乙".repeat(400)
        );
        let parts = paragraphs(&notes);
        assert!(parts[0].starts_with("开会 重点\n"));
        assert!(parts[0].ends_with('。'));
        assert!(parts.iter().all(|p| p.chars().count() <= 320));
    }
}
