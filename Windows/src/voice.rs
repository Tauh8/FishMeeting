use crate::model::*;
use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};
use std::{collections::BTreeMap, fs};
pub type Voices = BTreeMap<String, Vec<f32>>;
pub fn load() -> Result<Voices> {
    let f = root().join("voices.json");
    if !f.exists() {
        return Ok(Voices::default());
    }
    Ok(serde_json::from_slice(&fs::read(f)?)?)
}
pub fn save(v: &Voices) -> Result<()> {
    write(&root().join("voices.json"), v)
}
fn model() -> Result<Session> {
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
    let mut file = hound::WavReader::open(folder(key).join("system.wav"))?;
    file.seek((l.start * 16000.) as u32)?;
    let samples = file
        .samples::<i16>()
        .take(((l.end - l.start).min(5.) * 16000.) as usize)
        .map(|v| v.map(|s| s as f32 / 32768.))
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(
        samples.len() >= 24000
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
    let mut voices = load()?;
    ensure!(
        !name.trim().is_empty() && !voices.contains_key(name),
        "请使用未登记的姓名"
    );
    let v = vector(&mut model()?, key, l)?;
    voices.insert(name.to_owned(), v);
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
        let mut scores = voices
            .iter()
            .map(|(name, b)| {
                (
                    name.clone(),
                    b.iter().zip(&v).map(|(x, y)| x * y).sum::<f32>(),
                )
            })
            .collect::<Vec<_>>();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        if scores[0].1 >= 0.54 && scores[0].1 - scores.get(1).map(|i| i.1).unwrap_or(0.) >= 0.12 {
            found.insert(l.speaker.clone(), scores[0].0.clone());
        }
    }
    Ok(found)
}
