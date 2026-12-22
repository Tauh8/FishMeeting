use crate::model::*;
use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};
use std::collections::BTreeMap;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
pub type Voices = BTreeMap<String, Vec<f32>>;
#[cfg(target_os = "macos")]
pub type Voices = BTreeMap<String, Vec<Vec<f32>>>;
#[cfg(target_os = "macos")]
fn decode(bytes: &[u8]) -> Result<Voices> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Samples {
        One(Vec<f32>),
        Multiple(Vec<Vec<f32>>),
    }
    let raw: BTreeMap<String, Samples> = serde_json::from_slice(bytes)?;
    let mut voices = Voices::new();
    for (name, v) in raw {
        let samples = match v {
            Samples::One(v) => vec![v],
            Samples::Multiple(v) => v,
        };
        ensure!(
            (1..=5).contains(&samples.len()) && samples.iter().all(|s| valid_vector(s)),
            "「{name}」的声纹样本不完整"
        );
        voices.insert(name, samples);
    }
    Ok(voices)
}
#[cfg(windows)]
pub fn load() -> Result<Voices> {
    let f = root().join("voices.json");
    if !f.exists() {
        return Ok(Voices::default());
    }
    Ok(serde_json::from_slice(&fs::read(f)?)?)
}
#[cfg(windows)]
pub fn save(v: &Voices) -> Result<()> {
    write(&root().join("voices.json"), v)
}

#[cfg(target_os = "macos")]
fn shared_file() -> std::path::PathBuf {
    crate::shared::support().join("Voiceprints/redimnet2-plus-v1.json")
}
#[cfg(target_os = "macos")]
fn read_voices(path: &std::path::Path) -> Result<Voices> {
    let Some(bytes) = crate::shared::read_file(path)? else {
        return Ok(Voices::default());
    };
    let voices = decode(&bytes)?;
    for name in voices.keys() {
        validate_name(name)?;
    }
    Ok(voices)
}
#[cfg(target_os = "macos")]
pub fn load() -> Result<Voices> {
    read_voices(&shared_file())
}
#[cfg(target_os = "macos")]
pub fn save(v: &Voices) -> Result<()> {
    write(&shared_file(), v)
}
#[cfg(target_os = "macos")]
pub fn merge_legacy(src: &std::path::Path, dest: &std::path::Path) -> Result<usize> {
    // Leave a conflicting set intact under a distinct name rather than
    // folding possibly different people into one voiceprint.
    if !src.try_exists()? {
        return Ok(0);
    }
    let mut all = read_voices(dest)?;
    let mut conflicts = 0;
    let original = all.clone();
    for (key, samples) in read_voices(src)? {
        let mut next = all.clone();
        let fits = samples.iter().all(|sample| {
            if let Some(v) = next.get(&key) {
                if v.iter().any(|s| dot(s, sample) > 0.995) {
                    return true;
                }
                if v.len() >= 5 {
                    return false;
                }
            }
            add_sample(&mut next, &key, sample.clone()).is_ok()
        });
        if fits {
            all = next;
            continue;
        }
        conflicts += 1;
        for i in 1..=10000 {
            let suffix = format!(" (Rust {i})");
            let alias = format!(
                "{}{suffix}",
                key.chars()
                    .take(40 - suffix.chars().count())
                    .collect::<String>()
            );
            if all.get(&alias) == Some(&samples) {
                break;
            }
            if let std::collections::btree_map::Entry::Vacant(e) = all.entry(alias) {
                e.insert(samples);
                break;
            }
            ensure!(i < 10000, "同名声纹过多，已保留原文件");
        }
    }
    if all != original {
        write(dest, &all)?
    }
    Ok(conflicts)
}
fn model() -> Result<Session> {
    #[cfg(target_os = "macos")]
    let path = {
        let bin = std::env::current_exe()?;
        let contents = bin
            .parent()
            .and_then(|p| p.parent())
            .context("应用目录不可用")?;
        let runtime = contents.join("Frameworks/libonnxruntime.dylib");
        ensure!(runtime.is_file(), "应用包缺少声纹运行库");
        ort::init_from(runtime.to_string_lossy()).commit()?;
        contents.join("Resources/redimnet2_plus_fp32.onnx")
    };
    #[cfg(windows)]
    let path = std::env::current_exe()?
        .parent()
        .context("应用目录不可用")?
        .join("redimnet2_plus_fp32.onnx");
    ensure!(path.is_file(), "应用目录中缺少 ReDimNet2+ 模型");
    Ok(Session::builder()?
        .with_intra_threads(1)?
        .with_inter_threads(1)?
        .commit_from_file(path)?)
}
fn vector(session: &mut Session, key: &str, l: &Line) -> Result<Vec<f32>> {
    ensure!(
        l.end - l.start >= 2. && l.speaker != "我",
        "选择至少两秒的单人系统录音"
    );

    ensure!(l.start >= 0. && l.end < 864000., "声纹片段时间无效");
    let length = (l.end - l.start).min(5.);
    let start = l.start + (l.end - l.start - length) / 2.;
    #[cfg(target_os = "macos")]
    let samples = {
        use rodio::Source;
        let path = crate::library::track(&folder(key), false);
        let mut source = crate::audio::decoder(&path)?;
        source
            .try_seek(std::time::Duration::try_from_secs_f64(start)?)
            .map_err(|_| anyhow::anyhow!("录音无法定位"))?;
        crate::audio::mono16k(source)?
            .take((length * 16000.) as usize)
            .map(|s| s as f32 / 32768.)
            .collect::<Vec<_>>()
    };
    #[cfg(windows)]
    let samples = {
        let mut file = hound::WavReader::open(folder(key).join("system.wav"))?;
        file.seek((start * 16000.).round() as u32)?;
        let samples = file
            .samples::<i16>()
            .take(((l.end - l.start).min(5.) * 16000.) as usize)
            .map(|v| v.map(|s| s as f32 / 32768.))
            .collect::<Result<Vec<_>, _>>()?;
        samples
    };
    ensure!(
        samples.len() >= 32000
            && samples.iter().map(|v| v * v).sum::<f32>() > samples.len() as f32 * 0.000001,
        "没有足够的语音"
    );
    embedding(session, samples)
}

pub fn self_test() -> Result<()> {
    let samples = (0..48000).map(|i| (i as f32 * 0.09).sin() * 0.2).collect();
    embedding(&mut model()?, samples)?;
    Ok(())
}

fn embedding(session: &mut Session, samples: Vec<f32>) -> Result<Vec<f32>> {
    let tensor = Tensor::from_array(([1usize, samples.len()], samples.into_boxed_slice()))?;
    let out = session.run(ort::inputs![tensor])?;
    let (_, v) = out["embeddings"].try_extract_tensor::<f32>()?;
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    ensure!(
        v.len() == 192 && norm.is_finite() && norm > 0.,
        "无法提取声纹"
    );
    Ok(v.iter().map(|x| x / norm).collect())
}
pub fn enroll(key: &str, l: &Line, name: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    validate_name(name)?;
    #[cfg(windows)]
    let mut voices = load()?;
    #[cfg(windows)]
    ensure!(
        !name.trim().is_empty() && !voices.contains_key(name),
        "请使用未登记的姓名"
    );
    let v = vector(&mut model()?, key, l)?;
    #[cfg(windows)]
    voices.insert(name.to_owned(), v);
    #[cfg(target_os = "macos")]
    let mut voices = load()?;
    #[cfg(target_os = "macos")]
    add_sample(&mut voices, name, v)?;
    save(&voices)
}
pub fn identify(n: &Note) -> Result<BTreeMap<String, String>> {
    let voices = load()?;
    let mut found = BTreeMap::new();
    if voices.is_empty() {
        return Ok(found);
    }
    let mut ort = model()?;
    let mut counts = BTreeMap::new();
    for l in &n.lines {
        if n.names.contains_key(&l.speaker)
            || l.end - l.start < 2.
            || l.speaker == "我"
            || l.speaker == "其他人"
        {
            continue;
        }
        let count = counts.entry(l.speaker.clone()).or_insert(0);
        if *count >= 3 || found.contains_key(&l.speaker) {
            continue;
        }
        *count += 1;
        let Ok(v) = vector(&mut ort, &n.id, l) else {
            continue;
        };
        #[cfg(target_os = "macos")]
        if let Some(name) = known_name(&voices, &v) {
            found.insert(l.speaker.clone(), name);
        }
        #[cfg(windows)]
        {
            let mut scores = voices
                .iter()
                .map(|(name, b)| (name, dot(b, &v)))
                .collect::<Vec<_>>();
            scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            if scores[0].1 >= 0.54 && scores[0].1 - scores.get(1).map(|i| i.1).unwrap_or(0.) >= 0.12
            {
                found.insert(l.speaker.clone(), scores[0].0.clone());
            }
        }
    }
    Ok(found)
}

#[cfg(target_os = "macos")]
pub fn import_sample(path: &std::path::Path) -> Result<Vec<f32>> {
    let decoder = crate::audio::decoder(path).context("无法读取这段录音")?;
    let samples: Vec<f32> = crate::audio::mono16k(decoder)?
        .take(80000)
        .map(|s| s as f32 / 32768.)
        .collect();
    ensure!(
        samples.len() >= 32000
            && samples.iter().map(|x| x * x).sum::<f32>() > samples.len() as f32 * 0.000001,
        "请选择至少 2 秒的清晰单人录音"
    );
    embedding(&mut model()?, samples)
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(target_os = "macos")]
pub fn validate_name(name: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty()
            && name != "我"
            && name.chars().count() <= 40
            && !name.contains(['\n', '\r', ':', '：', '\u{2028}', '\u{2029}']),
        "请填写 40 字以内的姓名，不能使用换行、冒号或「我」"
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn valid_vector(v: &[f32]) -> bool {
    v.len() == 192 && (dot(v, v) - 1.).abs() < 0.002
}

#[cfg(target_os = "macos")]
pub fn add_sample(voices: &mut Voices, name: &str, sample: Vec<f32>) -> Result<()> {
    validate_name(name)?;
    ensure!(valid_vector(&sample), "声纹样本不完整");
    let samples = voices.entry(name.to_owned()).or_default();
    if let Some(best) = samples.iter().map(|s| dot(&sample, s)).reduce(f32::max) {
        ensure!(
            best > 0.32,
            "这段声音与同名声纹差异较大，请换一段录音或使用不同姓名"
        );
        if best > 0.995 {
            return Ok(());
        }
    }
    samples.push(sample);
    if samples.len() > 5 {
        samples.remove(0);
    }
    Ok(())
}

type Profiles = BTreeMap<String, Vec<Vec<f32>>>;

fn best_match<'a>(profiles: &'a Profiles, v: &[f32]) -> Option<(&'a str, f32, f32)> {
    let mut winner: Option<(&str, f32)> = None;
    let mut runner_up = -1f32;
    for (name, refs) in profiles {
        let best = refs.iter().map(|s| dot(s, v)).fold(-1f32, f32::max);
        if winner.is_none_or(|(_, score)| best > score) {
            if let Some((_, score)) = winner {
                runner_up = score;
            }
            winner = Some((name, best));
        } else {
            runner_up = runner_up.max(best);
        }
    }
    winner.map(|(name, score)| {
        (
            name,
            score,
            score - if profiles.len() > 1 { runner_up } else { 0. },
        )
    })
}

#[cfg(target_os = "macos")]
fn known_name(voices: &Voices, v: &[f32]) -> Option<String> {
    let (name, score, margin) = best_match(voices, v)?;
    (score >= 0.54 && margin >= 0.12).then(|| name.to_owned())
}

// Persistent embeddings require explicit enrollment. Session profiles never
// leave memory, while the provider's IDs are valid only on their own socket.
#[derive(Default)]
pub(crate) struct LiveSpeakers {
    next: usize,
    samples: Profiles,
    session: std::cell::OnceCell<Option<Session>>,
    #[cfg(target_os = "macos")]
    library: std::cell::OnceCell<Voices>,
}
#[derive(Default, Copy, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Counts {
    created: u64,
    matched_by_voice: u64,
    reused_on_socket: u64,
    uncertain: u64,
}
#[derive(Default)]
pub(crate) struct Channel {
    pub counts: Counts,
    mapping: BTreeMap<String, String>,
    resumed: Option<bool>,
}

impl LiveSpeakers {
    fn allocate(&mut self, raw: &str, channel: &mut Channel) -> String {
        self.next += 1;
        channel.counts.created += 1;
        let label = format!("说话人 {}", self.next);
        channel.mapping.insert(raw.to_owned(), label.clone());
        label
    }
    fn resolve(
        &mut self,
        raw: &str,
        vector: Option<&[f32]>,
        channel: &mut Channel,
    ) -> Option<String> {
        let resumed = *channel.resumed.get_or_insert(self.next > 0);
        let existing = channel.mapping.get(raw).cloned();
        let Some(v) = vector else {
            if existing.is_some() {
                channel.counts.reused_on_socket += 1;
                return existing;
            }
            if !resumed && !raw.is_empty() {
                return Some(self.allocate(raw, channel));
            }
            channel.counts.uncertain += 1;
            return None;
        };
        let (winner, score, margin) = best_match(&self.samples, v).unwrap_or(("", -1., 0.));
        let threshold = if resumed && existing.is_none() {
            0.49
        } else {
            0.65
        };
        let (label, confident) = if score >= threshold && margin >= 0.10 {
            channel.counts.matched_by_voice += 1;
            (winner.to_owned(), score >= 0.55 && margin >= 0.12)
        } else if let Some(label) = existing {
            channel.counts.reused_on_socket += 1;
            let confident = label == winner && score >= 0.55 && margin >= 0.12;
            (label, confident)
        } else if raw.is_empty() || resumed && score >= 0.33 {
            channel.counts.uncertain += 1;
            return None;
        } else {
            (self.allocate(raw, channel), false)
        };
        if !raw.is_empty() {
            channel.mapping.insert(raw.into(), label.clone());
        }
        let refs = self.samples.entry(label.clone()).or_default();
        if refs.is_empty() || confident && refs.len() < 16 {
            refs.push(v.to_vec());
        }
        Some(label)
    }

    pub(crate) fn assign(
        &mut self,
        raw: &str,
        samples: Vec<f32>,
        channel: &mut Channel,
    ) -> Option<(String, Option<String>)> {
        let vector = if samples.len() >= 24000
            && dot(&samples, &samples) > samples.len() as f32 * 0.000001
        {
            self.session.get_or_init(|| model().ok());
            self.session
                .get_mut()
                .and_then(Option::as_mut)
                .and_then(|session| embedding(session, samples).ok())
        } else {
            None
        };
        let label = self.resolve(raw, vector.as_deref(), channel)?;
        #[cfg(target_os = "macos")]
        let name = vector
            .as_deref()
            .and_then(|v| known_name(self.library.get_or_init(|| load().unwrap_or_default()), v));
        #[cfg(windows)]
        let name = None;
        Some((label, name))
    }
}
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn existing_single_voice_can_gain_samples() {
        let data = serde_json::to_vec(&BTreeMap::from([("测试", sample(0))])).unwrap();
        let mut v = decode(&data).unwrap();
        v.get_mut("测试").unwrap().push(sample(1));
        assert_eq!(
            decode(&serde_json::to_vec(&v).unwrap()).unwrap()["测试"].len(),
            2
        );
        assert!(decode(br#"{"name":[0.1]}"#).is_err());
    }
    fn sample(i: usize) -> Vec<f32> {
        let mut v = vec![0.; 192];
        v[i] = 1.;
        v
    }
    #[test]
    fn enrollment_rejects_conflicts_ignores_duplicates_and_limits_to_five_samples() {
        let mut voices = Voices::default();
        assert!(add_sample(&mut voices, "我", sample(0)).is_err());
        assert!(add_sample(&mut voices, "新：名字", sample(0)).is_err());
        assert!(add_sample(&mut voices, "甲", vec![0.1; 192]).is_err());
        add_sample(&mut voices, "甲", sample(0)).unwrap();
        assert!(add_sample(&mut voices, "甲", sample(1)).is_err());
        add_sample(&mut voices, "甲", sample(0)).unwrap();
        assert_eq!(voices["甲"].len(), 1);
        for i in 1..8 {
            let mut v = sample(0);
            v[0] = 0.8;
            v[i] = 0.6;
            add_sample(&mut voices, "甲", v).unwrap();
        }
        assert_eq!(voices["甲"].len(), 5);
        assert_eq!(known_name(&voices, &sample(0)).as_deref(), Some("甲"));
        add_sample(&mut voices, "乙", voices_sample()).unwrap();
        assert_eq!(known_name(&voices, &sample(0)), None);
        fn voices_sample() -> Vec<f32> {
            let mut v = sample(0);
            v[0] = 0.8;
            v[9] = 0.6;
            v
        }
    }
    #[test]
    fn reconnect_uses_voice_not_socket_ids_and_defers_uncertainty() {
        let mut live = LiveSpeakers::default();
        let mut first = Channel::default();
        let a = live.resolve("10", Some(&sample(0)), &mut first).unwrap();
        let b = live.resolve("11", Some(&sample(1)), &mut first).unwrap();
        assert_ne!(a, b);
        for _ in 0..42 {
            let mut next = Channel::default();
            assert!(live.resolve("10", None, &mut next).is_none());
            assert_eq!(live.resolve("10", Some(&sample(1)), &mut next).unwrap(), b);
            assert_eq!(live.resolve("30", Some(&sample(0)), &mut next).unwrap(), a);
            assert_eq!(live.resolve("30", None, &mut next).unwrap(), a);
            assert_eq!(live.resolve("", Some(&sample(1)), &mut next).unwrap(), b);
            assert!(live.resolve("", Some(&sample(3)), &mut next).is_none());
            let mut ambiguous = sample(0);
            ambiguous[0] = 0.71;
            ambiguous[1] = 0.70;
            assert!(live.resolve("12", Some(&ambiguous), &mut next).is_none());
        }
        assert_eq!(live.next, 2);
        assert_eq!(live.samples[&a].len(), 16);
    }
}
