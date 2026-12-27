use super::{index, load, validate_name, Voices, LIMIT};
use crate::{
    audio,
    model::{folder, id, write, Line},
    shared,
};
use anyhow::{bail, ensure, Context, Result};
use reqwest::{blocking::Client, Url};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const SERVICE: &str = "https://openspeech.bytedance.com/api/proxy/invoke/";
const TTL: Duration = Duration::from_secs(300);

#[derive(Default, serde::Deserialize, serde::Serialize)]
pub struct Storage {
    pub bucket: String,
    pub region: String,
    pub access: String,
    pub secret: String,
}

impl Storage {
    fn path() -> PathBuf {
        shared::support().join("Credentials/voice-tos.json")
    }
    pub fn read() -> Result<Self> {
        match shared::read_file(&Self::path())? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Self {
                region: "cn-beijing".into(),
                ..Default::default()
            }),
        }
    }
    pub fn save(&self) -> Result<()> {
        self.connection()?;
        write(&Self::path(), self)
    }
    pub fn clear() -> Result<()> {
        let file = Self::path();
        if file.try_exists()? {
            std::fs::remove_file(file)?;
        }
        Ok(())
    }
    fn connection(&self) -> Result<(Bucket, Credentials)> {
        let region = self.region.trim();
        let name = self.bucket.trim();
        let label = |s: &str| {
            (3..=63).contains(&s.len())
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        ensure!(
            label(name)
                && label(region)
                && !self.access.trim().is_empty()
                && !self.secret.trim().is_empty(),
            "请在声纹库配置火山引擎 TOS 私有桶、地域和访问密钥，或使用录音链接"
        );
        let host = format!("https://tos-s3-{region}.volces.com").parse()?;
        let bucket = Bucket::new(
            host,
            UrlStyle::VirtualHost,
            name.to_owned(),
            region.to_owned(),
        )?;
        let credentials = Credentials::new(
            self.access.trim().to_string(),
            self.secret.trim().to_string(),
        );
        Ok((bucket, credentials))
    }
}

pub enum Sample {
    File(PathBuf),
    Meeting(String, Line),
    Url(String),
}
pub enum Change {
    Register {
        name: String,
        sample: Sample,
        replace: bool,
    },
    Rename(String, String),
    Delete(String),
    Link(String),
    Unlink(String),
}

fn clip(path: &Path, range: Option<(f64, f64)>) -> Result<Vec<u8>> {
    use rodio::Source;
    let mut decoder = audio::decoder(path).context("无法读取这段录音")?;
    let (start, length) = range.unwrap_or((0., 30.));
    ensure!(
        (0.0..864000.).contains(&start) && (5.0..=30.).contains(&length),
        "请选择至少 5 秒的独立发言"
    );
    if start > 0. {
        decoder
            .try_seek(Duration::try_from_secs_f64(start)?)
            .map_err(|_| anyhow::anyhow!("无法定位录音"))?;
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut out = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let mut energy = 0_i64;
    for value in audio::mono16k(decoder)?.take((length * 16000.) as usize) {
        energy += i64::from(value).pow(2);
        out.write_sample(value)?;
    }
    ensure!(
        out.duration() >= 80000 && energy > i64::from(out.duration()) * 1024,
        "请选择至少 5 秒的清晰单人录音"
    );
    out.finalize()?;
    Ok(bytes.into_inner())
}

fn checked_link(link: &str) -> Result<&str> {
    let s = link.trim();
    let valid = Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
    });
    ensure!(valid, "请填写火山引擎可读取的 HTTPS 录音链接");
    Ok(s)
}

fn response(http: u16, body: &Value) -> Result<&Value> {
    let code = body["Result"]["Code"].as_i64().unwrap_or_default();
    let err = &body["ResponseMetadata"]["Error"];
    if http == 401 || http == 403 || code == 1002 {
        bail!("请检查豆包语音 API Key 和声纹服务权限")
    }
    if code == 1004 {
        bail!("火山引擎声纹数量已达上限")
    }
    if http == 429 || code == 1003 {
        bail!("声纹请求过于频繁，请稍后再试")
    }
    if code == 1001 || code == 1022 {
        bail!("请检查声纹 ID 或录音链接，确保是可读取的 5～30 秒单人录音")
    }
    ensure!(
        (200..300).contains(&http) && err.is_null() && code == 1000,
        "火山引擎声纹请求失败（HTTP {http}，服务代码 {code}）"
    );
    Ok(&body["Result"])
}

// Deliberately ignore provider messages, embeddings, media URLs and request
// bodies in errors. A failed create is never silently submitted a second time.
fn invoke(
    client: &Client,
    endpoint: &str,
    key: &str,
    action: &str,
    payload: Value,
) -> Result<Value> {
    let reply = client
        .post(endpoint)
        .query(&[("Action", action)])
        .header("X-Api-Key", key.trim())
        .json(&payload)
        .send()
        .map_err(|_| anyhow::anyhow!("声纹服务连接中断，请先核对火山引擎中的登记结果"))?;
    let http = reply.status().as_u16();
    let mut body = reply.json::<Value>().unwrap_or(Value::Null);
    response(http, &body)?;
    Ok(body["Result"].take())
}

// The registration API fetches AudioUrl. Only the selected excerpt is placed
// in TOS. The private object has a random key and its read URL expires in 5 min.
fn with_sample(
    client: &Client,
    sample: Sample,
    register: impl FnOnce(&str) -> Result<Value>,
) -> Result<(Value, Option<String>)> {
    let bytes = match sample {
        Sample::Url(link) => return Ok((register(checked_link(&link)?)?, None)),
        Sample::File(path) => clip(&path, None)?,
        Sample::Meeting(key, line) => {
            ensure!(
                !matches!(line.speaker.as_str(), "我" | "其他人" | ""),
                "请选择单人发言"
            );
            let path = crate::library::track(&folder(&key), false);
            ensure!(path.symlink_metadata()?.is_file(), "会议录音不可用");
            clip(&path, Some(super::interval(&line)))?
        }
    };
    let (bucket, cred) = Storage::read()?.connection()?;
    let object = format!("fishmeeting/voice/{}.wav", id());
    let upload = bucket.put_object(Some(&cred), &object).sign(TTL);
    let read = bucket.get_object(Some(&cred), &object).sign(TTL);
    let result = match client
        .put(upload)
        .header("Content-Type", "audio/wav")
        .body(bytes)
        .send()
    {
        Ok(r) if r.status().is_success() => register(read.as_str()),
        _ => Err(anyhow::anyhow!(
            "样本上传失败，请检查 TOS 存储桶、地域和写入权限"
        )),
    };
    let delete = bucket.delete_object(Some(&cred), &object).sign(TTL);
    let cleaned = client
        .delete(delete)
        .send()
        .is_ok_and(|r| r.status().is_success());
    if !cleaned && result.is_err() {
        bail!("登记未完成，请检查并清理 TOS 临时对象 {object}")
    }
    Ok((result?, (!cleaned).then_some(object)))
}

pub fn change(key: &str, op: Change) -> Result<Voices> {
    static WRITER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITER
        .try_lock()
        .map_err(|_| anyhow::anyhow!("声纹库正在更新，请稍后再试"))?;
    ensure!(
        !key.trim().is_empty(),
        "请先在设置的「实时转写」或「录音导入」中填写豆包语音 API Key"
    );
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut voices = load(key)?;
    let cleanup = apply(&client, SERVICE, key, &mut voices, op)?;
    write(&index(key), &voices).context("云端已更新，本机声纹索引保存失败")?;
    if let Some(path) = cleanup {
        bail!("已登记，请手动清理 TOS 临时对象 {path}")
    }
    Ok(voices)
}

fn apply(
    client: &Client,
    endpoint: &str,
    key: &str,
    voices: &mut Voices,
    op: Change,
) -> Result<Option<String>> {
    let update = |body| invoke(client, endpoint, key, "UpdateVoiceprint", body);
    let mut cleanup = None;
    match op {
        Change::Link(id) => {
            let id = uuid::Uuid::parse_str(id.trim())
                .context("请输入有效的声纹 ID")?
                .to_string();
            let result = invoke(
                client,
                endpoint,
                key,
                "GetVoiceprint",
                json!({"SpeakIdList":[id]}),
            )?;
            let row = result["AudioEmbedding"]
                .as_array()
                .and_then(|a| {
                    a.iter().find(|r| {
                        r["Status"] == 1
                            && r["SpeakId"]
                                .as_str()
                                .is_some_and(|v| v.eq_ignore_ascii_case(&id))
                    })
                })
                .context("没有找到这个声纹，请核对语音密钥和声纹 ID")?;
            let name = row["SpeakerName"].as_str().context("云端声纹缺少姓名")?;
            validate_name(name)?;
            ensure!(voices.len() < LIMIT, "最多可匹配 50 人");
            ensure!(
                !voices.contains_key(name) && !voices.values().any(|v| v.eq_ignore_ascii_case(&id)),
                "声纹或姓名已登记"
            );
            voices.insert(name.into(), id);
        }
        Change::Register {
            name,
            sample,
            replace,
        } => {
            validate_name(&name)?;
            let old = voices.get(&name);
            ensure!(
                replace == old.is_some(),
                "同名声纹已登记或已变更，请在声纹库中确认"
            );
            ensure!(replace || voices.len() < LIMIT, "最多可匹配 50 人");
            let (result, remaining) = with_sample(client, sample, |url| {
                let mut payload = json!({"SpeakerName":name,"Action":0,"AudioUrl":url});
                if let Some(id) = old {
                    payload["Action"] = json!(1);
                    payload["SpeakId"] = json!(id);
                }
                update(payload)
            })?;
            cleanup = remaining;
            let id = result["SpeakId"]
                .as_str()
                .or(old.map(String::as_str))
                .context("登记结果缺少声纹 ID")?;
            ensure!(
                uuid::Uuid::parse_str(id).is_ok()
                    && !voices
                        .iter()
                        .any(|(other, stored)| other != &name && stored.eq_ignore_ascii_case(id)),
                "服务返回的声纹 ID 无效或重复"
            );
            voices.insert(name, id.into());
        }
        Change::Rename(old, name) => {
            validate_name(&name)?;
            ensure!(!voices.contains_key(&name), "姓名已登记");
            let id = voices.get(&old).context("声纹不存在")?;
            update(json!({"Action":1,"SpeakId":id,"SpeakerName":name}))?;
            let id = voices.remove(&old).unwrap();
            voices.insert(name, id);
        }
        Change::Delete(name) => {
            let id = voices.get(&name).context("声纹不存在")?;
            update(json!({"Action":2,"SpeakId":id}))?;
            voices.remove(&name);
        }
        Change::Unlink(name) => {
            voices.remove(&name);
        }
    }
    Ok(cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};

    #[test]
    fn registration_and_management_follow_volc_protocol_without_storing_audio() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/api/proxy/invoke/",
            listener.local_addr().unwrap()
        );
        const ID: &str = "550e8400-e29b-41d4-a716-446655440000";
        let server = std::thread::spawn(move || {
            for i in 0..6 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let action = if i == 3 {
                    "GetVoiceprint"
                } else {
                    "UpdateVoiceprint"
                };
                assert_eq!(
                    first,
                    format!("POST /api/proxy/invoke/?Action={action} HTTP/1.1\r\n")
                );
                let mut auth = false;
                let mut size = 0;
                loop {
                    let mut s = String::new();
                    assert!(reader.read_line(&mut s).unwrap() > 0);
                    if s == "\r\n" {
                        break;
                    }
                    let (key, v) = s.trim_end().split_once(':').unwrap();
                    if key.eq_ignore_ascii_case("x-api-key") {
                        auth = v.trim() == "test-key"
                    }
                    if key.eq_ignore_ascii_case("content-length") {
                        size = v.trim().parse().unwrap();
                    }
                }
                assert!(auth && size < 2048);
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let expected = match i {
                    0 => {
                        json!({"Action":0,"SpeakerName":"甲","AudioUrl":"https://example.org/clip.wav"})
                    }
                    1 => {
                        json!({"Action":1,"SpeakId":ID,"SpeakerName":"甲","AudioUrl":"https://example.org/clip.wav"})
                    }
                    2 => json!({"Action":1,"SpeakId":ID,"SpeakerName":"乙"}),
                    3 => json!({"SpeakIdList":[ID]}),
                    _ => json!({"Action":2,"SpeakId":ID}),
                };
                assert_eq!(body, expected);
                let response=match i {
                    0=>json!({"Result":{"Code":1000,"SpeakId":ID}}),
                    3=>json!({"Result":{"Code":1000,"AudioEmbedding":[{"SpeakId":ID,"SpeakerName":"乙","Status":1,"Embedding":[42],"AudioUrl":"sensitive"}]}}),
                    4=>json!({"ResponseMetadata":{"Error":{"Message":"sensitive"}}}),
                    _=>json!({"Result":{"Code":1000}})
                }.to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
            }
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        let mut voices = Voices::new();
        let call = |voices: &mut Voices, op| apply(&client, &endpoint, "test-key", voices, op);
        for replace in [false, true] {
            call(
                &mut voices,
                Change::Register {
                    name: "甲".into(),
                    sample: Sample::Url("https://example.org/clip.wav".into()),
                    replace,
                },
            )
            .unwrap();
            assert_eq!(voices["甲"], ID);
        }
        call(&mut voices, Change::Rename("甲".into(), "乙".into())).unwrap();
        assert_eq!(voices["乙"], ID);
        call(&mut voices, Change::Unlink("乙".into())).unwrap();
        assert!(voices.is_empty());
        call(&mut voices, Change::Link(ID.into())).unwrap();
        assert_eq!(voices, Voices::from([("乙".into(), ID.into())]));
        let error = call(&mut voices, Change::Delete("乙".into()))
            .unwrap_err()
            .to_string();
        assert!(!error.contains("sensitive"));
        assert_eq!(voices["乙"], ID);
        call(&mut voices, Change::Delete("乙".into())).unwrap();
        assert!(voices.is_empty());
        server.join().unwrap();
    }

    #[test]
    fn only_valid_tos_host_and_short_lived_read_url() {
        let mut storage = Storage {
            bucket: "fm-fixture".into(),
            region: "cn-beijing".into(),
            access: "test-id".into(),
            secret: "test-secret".into(),
        };
        let (bucket, cred) = storage.connection().unwrap();
        let url = bucket
            .get_object(Some(&cred), "fishmeeting/voice/clip.wav")
            .sign(TTL);
        assert_eq!(
            url.host_str(),
            Some("fm-fixture.tos-s3-cn-beijing.volces.com")
        );
        assert_eq!(url.path(), "/fishmeeting/voice/clip.wav");
        assert!(url
            .query_pairs()
            .any(|(k, v)| k == "X-Amz-Expires" && v == "300"));
        assert!(!url.as_str().contains("test-secret"));
        storage.region = "cn-beijing.example.org/".into();
        assert!(storage.connection().is_err());
        for bad in [
            "file:///tmp/fake",
            "http://example.org/clip.wav",
            "https://me:pass@example.org/clip",
        ] {
            assert!(checked_link(bad).is_err());
        }
    }

    #[test]
    fn only_selected_turn_is_encoded_and_invalid_samples_are_rejected() {
        let path = std::env::temp_dir().join(format!("{}.wav", id()));
        let mut w = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 16000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..(16000 * 32) {
            w.write_sample(if (80000..160000).contains(&i) {
                8000i16
            } else {
                0
            })
            .unwrap();
        }
        w.finalize().unwrap();
        assert!(clip(&path, Some((0., 5.))).is_err());
        assert!(clip(&path, Some((5., 4.))).is_err());
        let wav = clip(&path, Some((5., 5.))).unwrap();
        let mut read = hound::WavReader::new(std::io::Cursor::new(wav)).unwrap();
        assert_eq!(read.duration(), 80000);
        assert_eq!(read.spec().sample_rate, 16000);
        assert!(read.samples::<i16>().all(|s| s.unwrap() == 8000));
        let bytes = clip(&path, None).unwrap();
        assert_eq!(
            hound::WavReader::new(std::io::Cursor::new(bytes))
                .unwrap()
                .duration(),
            480000
        );
        std::fs::remove_file(path).unwrap();
    }
}
