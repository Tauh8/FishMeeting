use crate::{model::*, service, App, Event};
use anyhow::{ensure, Context, Result};
use std::{fs, path::PathBuf};
pub struct Track {
    pub path: PathBuf,
    pub label: &'static str,
    pub mic: bool,
    pub seconds: Option<f64>,
    pub selected: bool,
}
pub fn tracks(key: &str) -> Vec<Track> {
    let dir = folder(key);
    let mut list = vec![];
    for (label, mic) in [("电脑声音或导入录音", false), ("麦克风", true)] {
        let path = crate::library::track(&dir, mic);
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 44)
        {
            continue;
        }
        let seconds = hound::WavReader::open(&path)
            .ok()
            .map(|w| w.duration() as f64 / w.spec().sample_rate as f64);
        list.push(Track {
            path,
            label,
            mic,
            seconds,
            selected: seconds.is_none_or(|s| s < 18000.),
        });
    }
    if list.is_empty() {
        if let Some(path) = fs::read_dir(dir).into_iter().flatten().flatten().find(|x| {
            x.file_type().is_ok_and(|f| f.is_file())
                && x.path().file_stem().is_some_and(|s| s == "import")
        }) {
            list.push(Track {
                path: path.path(),
                label: "导入录音",
                mic: false,
                seconds: None,
                selected: true,
            });
        }
    }
    list
}

fn transcribe(note: &Note, tracks: Vec<Track>, mut c: Config) -> Result<Vec<Line>> {
    c.file_asr.streaming = false;
    let mut config = c.file_config();
    let speakers = config.file_asr.text.speakers;
    let mut lines = vec![];
    for track in tracks.into_iter().filter(|t| t.selected) {
        ensure!(
            track.path.parent() == Some(folder(&note.id).as_path())
                && track.path.symlink_metadata()?.is_file(),
            "音轨已发生变化"
        );
        config.file_asr.text.speakers = speakers && !track.mic;
        let mut rows = service::import(&track.path, &config, &note.project)?;
        if track.mic {
            for l in &mut rows {
                l.speaker = "我".into();
            }
        }
        lines.extend(rows);
    }
    ensure!(!lines.is_empty(), "没有识别到发言");
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    if !note.lines.is_empty() {
        let archive = folder(&note.id)
            .join("history")
            .join(format!("transcript-{}.json", id()));
        write(
            &archive,
            &serde_json::json!({"lines":note.lines,"names":note.names,"createdAt":now()}),
        )
        .context("备份原转写失败，已保留原稿")?;
    }
    Ok(lines)
}

impl App {
    pub fn transcribe_recording(&mut self) {
        if self.busy || self.stop.is_some() {
            return;
        }
        let note = self.notes[self.selected].clone();
        let c = self.config.clone();
        let tracks = std::mem::take(&mut self.ui_state.tracks);
        let tx = self.tx.clone();
        self.busy = true;
        self.status = "正在转写本场录音…".into();
        std::thread::spawn(move || {
            let result = transcribe(&note, tracks, c).map_err(|e| e.to_string());
            let _ = tx.send(Event::Transcribed(note.id, result));
        });
    }
    pub fn transcribed(&mut self, key: &str, result: Result<Vec<Line>, String>) {
        self.busy = false;
        let Some(n) = self.notes.iter_mut().find(|n| n.id == key && !n.active) else {
            return;
        };
        match result {
            Ok(lines) => {
                n.lines = lines;
                n.names.clear();
                n.candidates.clear();
                let message = if n.points.is_empty() {
                    "录音已转写"
                } else {
                    "转写已更新，可重新生成纪要"
                };
                let _ = self.writer.send(n.clone());
                self.dirty = true;
                self.status.clear();
                self.feedback(message);
            }
            Err(e) => self.status = e,
        }
    }
}
