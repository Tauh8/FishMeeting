use crate::{model::*, Event};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::{Duration, Instant},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
};

pub fn record(note: Note, config: Config, mic: bool, stop: Arc<AtomicBool>, tx: Sender<Event>) {
    std::thread::spawn(move || {
        let origin = Instant::now();
        let mut tracks = vec![];
        for me in [false, true] {
            if me && !mic {
                continue;
            }
            let (n, c, s, sender) = (note.clone(), config.clone(), stop.clone(), tx.clone());
            tracks.push(std::thread::spawn(move || {
                if let Err(e) = track(n, c, me, s.clone(), sender.clone(), origin) {
                    let _ = sender.send(Event::Notice(format!(
                        "{}录音失败：{}",
                        if me { "麦克风" } else { "系统" },
                        e
                    )));
                    if !me {
                        s.store(true, Ordering::Release)
                    }
                }
            }));
        }
        for handle in tracks {
            let _ = handle.join();
        }
        let _ = tx.send(Event::Stopped);
    });
}

fn track(
    n: Note,
    c: Config,
    me: bool,
    stop: Arc<AtomicBool>,
    tx: Sender<Event>,
    origin: Instant,
) -> Result<()> {
    let host = cpal::default_host();
    let device = if me {
        host.default_input_device()
    } else {
        host.default_output_device()
    }
    .context("没有可用设备")?;
    let format = if me {
        device.default_input_config()?
    } else {
        device.default_output_config()?
    };
    let input: cpal::StreamConfig = format.clone().into();
    let channels = input.channels as usize;
    let rate = input.sample_rate.0;
    ensure!(channels > 0 && rate >= 16000, "需要 16 kHz 或更高采样率");
    let path = folder(&n.id).join(if me { "mic.wav" } else { "system.wav" });
    let mut file = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 16000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    let (push, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(200);
    let error = stop.clone();
    let overrun = stop.clone();
    let err_tx = tx.clone();
    let fail = move |e: cpal::StreamError| {
        let _ = err_tx.send(Event::Notice(format!("设备断开：{e}")));
        error.store(true, Ordering::Release)
    };
    let full_tx = tx.clone();
    let post = move |v: Vec<f32>| {
        if push.try_send(v).is_err() && !overrun.swap(true, Ordering::AcqRel) {
            let _ = full_tx.send(Event::Notice("磁盘写入速度不足，已停止记录".into()));
        }
    };
    // The WASAPI backend opens the rendering endpoint in loopback mode.
    let stream = match format.sample_format() {
        SampleFormat::F32 => device.build_input_stream(
            &input,
            move |data: &[f32], _| post(data.to_vec()),
            fail,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            &input,
            move |data: &[i16], _| post(data.iter().map(|s| *s as f32 / 32768.).collect()),
            fail,
            None,
        )?,
        _ => bail!("暂不支持的音频设备格式"),
    };
    let (network, frames) = tokio::sync::mpsc::channel(128);
    let mut network = Some(network);
    stream.play()?;
    let mut clock = 0u32;
    let mut sum = 0f32;
    let mut samples = 0;
    let mut pcm = Vec::with_capacity(6400);
    let mut sent = 0u64;
    let worker = if !c.speech.trim().is_empty() {
        let asr = tx.clone();
        let words = c.terms(&n.project);
        Some(std::thread::spawn(move || {
            let r = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(transcribe(frames, c.speech, words, me, asr.clone())));
            if let Err(e) = r {
                let _ = asr.send(Event::Notice(format!("转写中断，录音仍保存在本机。{e}")));
            }
        }))
    } else {
        network = None;
        None
    };
    loop {
        let ended = stop.load(Ordering::Acquire);
        if ended {
            let _ = stream.pause();
        }
        let data = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(v) => v,
            Err(_) if ended => break,
            Err(_) if !me => {
                // Loopback may deliver no frames while the endpoint is silent. Keep timestamps in sync.
                let elapsed = origin.elapsed().as_secs_f64();
                if elapsed - (sent as f64 / 16000.) < 0.20 {
                    continue;
                }
                vec![0.; channels * (rate / 20) as usize]
            }
            Err(_) => continue,
        };
        for row in data.chunks_exact(channels) {
            sum += row.iter().sum::<f32>() / channels as f32;
            samples += 1;
            clock += 16000;
            if clock >= rate {
                clock -= rate;
                let sample = ((sum / samples as f32).clamp(-1., 1.) * 32767.) as i16;
                sum = 0.;
                samples = 0;
                file.write_sample(sample)?;
                sent += 1;
                if sent % 32000 == 0 {
                    file.flush()?;
                }
                if let Some(sender) = &network {
                    pcm.extend(sample.to_le_bytes());
                    if pcm.len() >= 6400 && sender.try_send(std::mem::take(&mut pcm)).is_err() {
                        network = None;
                        let _ = tx.send(Event::Notice("转写连接落后，已保留原始录音".into()));
                    }
                }
            }
        }
    }
    drop(stream);
    if let Some(s) = network.take() {
        if !pcm.is_empty() {
            let _ = s.try_send(pcm);
        }
    }
    file.finalize()?;
    if let Some(thread) = worker {
        let _ = thread.join();
    }
    Ok(())
}

async fn transcribe(
    mut audio: tokio::sync::mpsc::Receiver<Vec<u8>>,
    key: String,
    words: Vec<String>,
    me: bool,
    tx: Sender<Event>,
) -> Result<()> {
    use tokio::time::{sleep, timeout};
    let mut request =
        "wss://openspeech.bytedance.com/api/v3/speech-to-text/realtime".into_client_request()?;
    request
        .headers_mut()
        .insert("X-Api-Key", key.trim().parse()?);
    let (mut socket, _) = timeout(Duration::from_secs(12), connect_async(request)).await??;
    let mut asr = json!({"model":"seed-asr-realtime-2.0","delay":"high"});
    if !words.is_empty() {
        asr["keywords"] = json!(words)
    }
    let setup = json!({"type":"session.create","event_id":id(),"session":{"type":"transcription","audio":{"input":{"format":{"type":"pcm","rate":16000},"transcription":asr,"turn_detection":{"type":"server_vad","silence_duration_ms":800}}}},"extension":{"request":{"enable_speaker_info":true,"enable_punc":true,"enable_itn":true,"enable_ddc":true,"show_words_timestamps":true}}});
    socket.send(Message::Text(setup.to_string())).await?;
    let first = timeout(Duration::from_secs(12), socket.next())
        .await?
        .context("连接终止")??;
    ensure!(
        serde_json::from_slice::<Value>(&first.into_data())?["type"] == "session.created",
        "检查豆包权限和密钥"
    );
    let (mut writer, mut reader) = socket.split();
    let mut starts = HashMap::new();
    let mut seen = HashSet::new();
    let mut drafts = HashMap::new();
    let mut labels = HashMap::<String, String>::new();
    let mut closing = false;
    let timer = sleep(Duration::from_secs(10));
    tokio::pin!(timer);
    let mut sent = 0.0_f64;
    loop {
        tokio::select! {
          chunk=audio.recv(),if !closing=>{
            let cmd=if let Some(data)=chunk{
              sent+=data.len() as f64 /32000.;
              json!({"type":"input_audio_buffer.append","event_id":id(),"audio":STANDARD.encode(data)})
            }else{closing=true;timer.as_mut().reset(tokio::time::Instant::now()+Duration::from_secs(8));json!({"type":"session.close","event_id":id()})};
            timeout(Duration::from_secs(7),writer.send(Message::Text(cmd.to_string()))).await??;
          },
          _=&mut timer,if closing=>bail!("尾句等待超时"),
          packet=reader.next()=>{
            let msg=packet.context("转写连接已关闭")??;
            if !msg.is_text() && !msg.is_binary(){continue}
            let v:Value=serde_json::from_slice(&msg.into_data())?;
            let kind=v["type"].as_str().unwrap_or_default();
            if kind=="session.closed"{break}
            if kind=="error" || kind.ends_with(".failed"){bail!("服务端拒绝请求")}
            let Some(item)=v["item_id"].as_str() else{continue};
            if let Some(t)=v["audio_start_ms"].as_f64(){starts.insert(item.to_owned(),t/1000.);}
            if let Some(p)=v["partial_transcript"].as_str(){drafts.insert(item.to_owned(),p.to_string());let _=tx.send(Event::Draft(me,p.into()));}
            if !kind.ends_with(".completed")||!seen.insert(item.to_owned()){continue}
            let start=starts.remove(item).unwrap_or(sent);
            let backup=drafts.remove(item).unwrap_or_default();
            let turns=v["extension"]["segments"].as_array().filter(|rows|!rows.is_empty()&&rows.iter().all(|r|r["text"].as_str().is_some_and(|t|!t.is_empty())));
            let fallback=[json!({"text":v["transcript"].as_str().filter(|t|!t.is_empty()).unwrap_or(&backup)})];
            for row in turns.map(Vec::as_slice).unwrap_or(&fallback){
             let raw=row["speaker"].to_string();
             let k=labels.len()+1;
             let speaker=if me{"我".into()}else if raw=="null"||raw=="-1"{"其他人".into()}else{labels.entry(raw).or_insert_with(||format!("说话人 {k}")).clone()};
             let text=row["text"].as_str().unwrap_or_default().to_string();
             if !text.is_empty(){let _=tx.send(Event::Line(me,Line{id:id(),start:row["start_ms"].as_f64().map(|v|v/1000.).unwrap_or(start),end:row["end_ms"].as_f64().map(|v|v/1000.).unwrap_or(sent),speaker,text}));}
            }
          }
        }
    }
    Ok(())
}
