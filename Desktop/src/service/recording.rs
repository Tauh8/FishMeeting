use super::{client, Config, Line};
use crate::model::id;
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{Body, Response};
use serde_json::Value;
use std::{
    fs::File,
    io::{self, Cursor, Read},
    path::Path,
    time::{Duration, Instant},
};

mod prepare;

pub(crate) use prepare::import_note;

pub(crate) fn import(path: &Path, c: &Config, project: &str) -> Result<Vec<Line>> {
    ensure!(!c.speech.trim().is_empty(), "请先填写豆包 API Key");

    {
        prepare::Recording::new(path, c.file_asr.streaming)?.transcribe(c, project)
    }
}

// A sized, single-pass request body. Keep only one block in memory and
// ensure intermediate blocks end on a Base64 triplet, even after short reads.
struct Base64File {
    file: File,
    remaining: u64,
    output: Cursor<Vec<u8>>,
}
impl Read for Base64File {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.remaining > 0 && self.output.position() >= self.output.get_ref().len() as u64 {
            let mut data = vec![0u8; self.remaining.min(384 * 1024) as usize];
            self.file.read_exact(&mut data)?;
            self.remaining -= data.len() as u64;
            self.output = Cursor::new(STANDARD.encode(data).into_bytes());
        }
        self.output.read(buf)
    }
}
fn body(path: &Path, ext: &str, options: &Value) -> Result<(impl Read + Send + 'static, u64)> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    let size = meta.len();
    ensure!(meta.is_file() && size > 0, "没有可识别的录音");
    let prefix = format!(
        r#"{{"user":{{"uid":"meeting-companion"}},"request":{options},"audio":{{"format":{},"data":""#,
        serde_json::to_string(ext)?
    );
    let suffix = b"\"}}";
    let length = prefix.len() as u64 + size.div_ceil(3) * 4 + suffix.len() as u64;
    let encoded = Base64File {
        file,
        remaining: size,
        output: Cursor::default(),
    };
    Ok((
        Cursor::new(prefix.into_bytes())
            .chain(encoded)
            .chain(&suffix[..]),
        length,
    ))
}

fn lines(v: &Value, speakers: bool, voices: crate::voice::Voices) -> Result<Vec<Line>> {
    let mut rows = v["result"]["utterances"]
        .as_array()
        .context("转写结果缺少语句时间")?
        .iter()
        .filter_map(|u| {
            let start = u["start_time"].as_f64()? / 1000.;
            let end = u["end_time"].as_f64()? / 1000.;
            let text = u["text"]
                .as_str()?
                .lines()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .trim()
                .to_owned();
            if text.is_empty() || start < 0. || end < start {
                return None;
            }
            let speaker = crate::audio::turn_speaker(&u["additions"])
                .or_else(|| crate::audio::turn_speaker(u))
                .unwrap_or_default();
            Some(Line {
                words: Default::default(),
                id: id(),
                start,
                end,
                speaker,
                text,
            })
        })
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut labels = crate::voice::LiveSpeakers::new(voices);
    let mut channel = crate::voice::Channel::default();
    for row in &mut rows {
        row.speaker = if speakers {
            labels.assign(&row.speaker, &mut channel)
        } else {
            "其他人".into()
        };
    }
    ensure!(
        !rows.is_empty(),
        "没有识别到说话内容，请检查录音。原文件已保留。"
    );
    Ok(rows)
}

#[derive(Debug, PartialEq, Eq)]
enum Status {
    Complete,
    Pending,
    Retry,
}
fn status(http: u16, code: &str, query: bool) -> Result<Status> {
    if matches!(http, 401 | 403) || code == "45000030" {
        bail!("请在录音导入设置中检查语音 API Key 和录音文件识别 2.0 权限")
    }
    if http == 402 {
        bail!("请检查火山引擎账户余额和欠费记录")
    }
    if http == 413 {
        bail!("录音过长，请分段导入")
    }
    if query && (matches!(http, 408 | 429 | 500..=599) || code == "55000031" || code.is_empty()) {
        return Ok(Status::Retry);
    }
    if http == 429 {
        bail!("录音文件识别服务繁忙或额度不足，请稍后重试")
    }
    if (200..300).contains(&http) {
        match code {
            "20000000" => return Ok(Status::Complete),
            "20000001" | "20000002" if query => return Ok(Status::Pending),
            "20000003" => bail!("没有识别到说话内容，请检查录音。原文件已保留。"),
            _ => {}
        }
    }
    let safe = if (3..=9).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit()) {
        format!("，服务代码 {code}")
    } else {
        String::new()
    };
    bail!("录音文件识别失败（HTTP {http}{safe}）。已保留原文件，未重复提交。")
}
fn state(r: &Response, query: bool) -> Result<Status> {
    let code = r
        .headers()
        .get("X-Api-Status-Code")
        .and_then(|c| c.to_str().ok())
        .unwrap_or_default();
    status(r.status().as_u16(), code, query)
}

fn recognize(path: &Path, ext: &str, c: &Config, project: &str) -> Result<Vec<Line>> {
    let options = &c.file_asr;
    let mut request_options = options.request(&c.terms(project));
    let voices = if options.text.speakers {
        crate::voice::load(&c.speech)?
    } else {
        Default::default()
    };
    crate::voice::configure(&mut request_options, &voices, false);
    let (data, len) = body(path, ext, &request_options)?;
    let api = client()?;
    let req = id();
    #[cfg(not(test))]
    let endpoint = "https://openspeech.bytedance.com/api/v3/auc/bigmodel";
    #[cfg(test)]
    let endpoint = {
        ensure!(
            c.base.starts_with("http://127.0.0.1:"),
            "test requires loopback"
        );
        c.base.as_str()
    };
    let request = |action: &str| {
        api.post(format!("{endpoint}/{action}"))
            .header("X-Api-Resource-Id", "volc.seedasr.auc")
            .header("X-Api-Request-Id", &req)
            .header("X-Api-Key", c.speech.trim())
    };
    // Submission is potentially billed. Retry queries only, never the submit.
    let response = request("submit")
        .header("X-Api-Sequence", "-1")
        .header("Content-Type", "application/json")
        .timeout(Duration::from_secs(180))
        .body(Body::sized(data, len))
        .send()
        .context("请求中断，请核对火山引擎用量后再试。未重复提交。")?;
    state(&response, false)?;
    let deadline = Instant::now() + Duration::from_secs(3 * 3600);
    let mut failures = 0;
    let mut polls = 0;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(if polls < 5 { 3 } else { 10 }));
        polls += 1;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        if let Ok(r) = request("query")
            .json(&serde_json::json!({}))
            .timeout(left.min(Duration::from_secs(150)))
            .send()
        {
            match state(&r, true)? {
                Status::Pending => {
                    failures = 0;
                    continue;
                }
                Status::Complete => {
                    if let Ok(v) = r.json::<Value>() {
                        if v["result"]["utterances"].is_array() {
                            return lines(&v, options.text.speakers, voices);
                        }
                    }
                }
                Status::Retry => {}
            }
        }
        failures += 1;
        ensure!(
            failures <= 4,
            "多次查询录音识别结果失败，任务可能仍在处理。已保留原文件，未重复提交。"
        );
    }
    bail!("等待录音识别结果超时。任务可能仍在处理，请核对火山引擎用量。")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn upload_round_trips_across_base64_block_boundary() {
        let p = std::env::temp_dir().join(id());
        let bytes = vec![243u8; 384 * 1024 + 7];
        std::fs::write(&p, &bytes).unwrap();
        let (mut encoded, len) = body(&p, "m4a", &json!({"show_utterances":true})).unwrap();
        let mut value = String::new();
        encoded.read_to_string(&mut value).unwrap();
        drop(encoded);
        std::fs::remove_file(p).unwrap();
        assert_eq!(value.len() as u64, len);
        let v: Value = serde_json::from_str(&value).unwrap();
        assert_eq!(v["request"]["show_utterances"], true);
        assert_eq!(v["audio"]["format"], "m4a");
        assert_eq!(
            STANDARD
                .decode(v["audio"]["data"].as_str().unwrap())
                .unwrap(),
            bytes
        );
    }
    #[test]
    fn import_assigns_dense_chronological_labels_and_filters_invalid_turns() {
        let v = json!({"result":{"utterances":[
            {"text":"  第二位  ","start_time":2000,"end_time":3000,"additions":{"speaker":"98"}},
            {"text":"？","start_time":0,"end_time":1000,"additions":{"speaker":-1}},
            {"text":"第一\n位","start_time":1000,"end_time":2000,"additions":{"speaker":0}},
            {"text":"第一位","start_time":3000,"end_time":4000,"additions":{"speaker":"0"}},
            {"text":"未知","start_time":4000,"end_time":4500},
            {"text":"倒序","start_time":100,"end_time":60},
            {"text":"空白","start_time":-1,"end_time":500},
            {"text":" ","start_time":0,"end_time":2}
        ]}});
        let result = lines(&v, true, Default::default()).unwrap();
        assert_eq!(result[1].text, "第一 位");
        assert_eq!(result[2].text, "第二位");
        assert_eq!(
            result
                .iter()
                .map(|l| l.speaker.as_str())
                .collect::<Vec<_>>(),
            ["其他人", "说话人 1", "说话人 2", "说话人 1", "其他人"]
        );
        assert!(lines(&v, false, Default::default())
            .unwrap()
            .iter()
            .all(|l| l.speaker == "其他人"));
    }
    #[test]
    fn file_recognition_preserves_registered_names_and_maps_unknowns() {
        let id = crate::model::id();
        let input = json!({"result":{"utterances":[
            {"text":"a","start_time":0,"end_time":500,"additions":{"speaker_id":"林老师"}},
            {"text":"b","start_time":500,"end_time":1500,"additions":{"speaker":10}},
            {"text":"c","start_time":1500,"end_time":2500,"speaker_id":id}]}});
        let rows = lines(
            &input,
            true,
            crate::voice::Voices::from([("林老师".into(), id)]),
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|l| l.speaker.as_str()).collect::<Vec<_>>(),
            ["林老师", "说话人 1", "林老师"]
        );
    }
    #[test]
    fn only_status_queries_retry_and_auth_errors_stop() {
        assert!(status(502, "", false).is_err());
        assert_eq!(status(502, "", true).unwrap(), Status::Retry);
        assert_eq!(status(200, "20000002", true).unwrap(), Status::Pending);
        assert_eq!(status(200, "55000031", true).unwrap(), Status::Retry);
        assert!(status(200, "45000030", true)
            .unwrap_err()
            .to_string()
            .contains("权限"));
        assert!(status(200, "20000003", true)
            .unwrap_err()
            .to_string()
            .contains("说话内容"));
    }
}
