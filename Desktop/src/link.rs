use crate::model::*;
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use anyhow::{anyhow, ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::{rngs::OsRng, RngCore};
use serde_json::{json, Value};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, RwLock,
    },
    time::Duration,
};

pub struct Share {
    pub code: String,
    pub snapshot: Arc<RwLock<Note>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl Share {
    pub fn start(n: &Note, audio: bool) -> Result<Self> {
        let probe = UdpSocket::bind("0.0.0.0:0")?;
        probe.connect("192.0.2.1:9")?;
        let listener = TcpListener::bind((probe.local_addr()?.ip(), 0))?;
        listener.set_nonblocking(true)?;
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        let code = format!("FM1:{}:{}", listener.local_addr()?, STANDARD.encode(secret));
        let out = Self {
            code,
            snapshot: Arc::new(RwLock::new(n.clone())),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let stop = out.stop.clone();
        let notes = out.snapshot.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                if let Ok((mut c, _)) = listener.accept() {
                    let _ = serve(&mut c, &notes, &secret, audio, &stop);
                } else {
                    std::thread::sleep(Duration::from_millis(90))
                }
            }
        });
        Ok(out)
    }
}
fn send(s: &mut TcpStream, bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() <= 32 * 1024 * 1024, "会议过大");
    s.write_all(&(bytes.len() as u32).to_be_bytes())?;
    s.write_all(bytes)?;
    Ok(())
}
fn serve(
    c: &mut TcpStream,
    notes: &RwLock<Note>,
    secret: &[u8; 32],
    audio: bool,
    stop: &AtomicBool,
) -> Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(4)))?;
    c.set_write_timeout(Some(Duration::from_secs(8)))?;
    let mut challenge = [0u8; 32];
    OsRng.fill_bytes(&mut challenge);
    send(c, &challenge)?;
    let mut len = [0u8; 4];
    c.read_exact(&mut len)?;
    let size = u32::from_be_bytes(len) as usize;
    ensure!((28..=2048).contains(&size), "无效请求");
    let mut input = vec![0; size];
    c.read_exact(&mut input)?;
    let aes = Aes256Gcm::new_from_slice(secret).map_err(|_| anyhow!("连接失败"))?;
    let aad = [challenge.as_slice(), b"request"].concat();
    let raw = aes
        .decrypt(
            Nonce::from_slice(&input[..12]),
            Payload {
                msg: &input[12..],
                aad: &aad,
            },
        )
        .map_err(|_| anyhow!("连接码无效"))?;
    let req: Value = serde_json::from_slice(&raw)?;
    let mut note = notes.read().unwrap().clone();
    // Attachment files stay on the desktop. Do not share their names or hashes.
    note.materials.clear();
    ensure!(
        req["version"] == 1 && (req["meeting"].is_null() || req["meeting"] == note.id),
        "连接已过期"
    );

    let file = crate::library::track(&folder(&note.id), false);
    note.audio_bytes = if audio && !note.active {
        std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let reply = match req["action"].as_str() {
        Some("note") => {
            let mut response = json!({"note":note});
            response["note"]["audioFormat"] = json!(file
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("wav"));
            response
        }
        Some("audio") if note.audio_bytes > 0 && req["meeting"] == note.id => {
            let mut f = std::fs::File::open(file)?;
            let offset = req["offset"].as_u64().unwrap_or(u64::MAX);
            ensure!(offset < note.audio_bytes, "无效位置");
            f.seek(SeekFrom::Start(offset))?;
            let mut data = vec![0; 1048576];
            let n = f.read(&mut data)?;
            json!({"audio":STANDARD.encode(&data[..n])})
        }
        _ => return Err(anyhow!("未共享录音")),
    };
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let aad = [challenge.as_slice(), b"reply"].concat();
    let encrypted = aes
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &serde_json::to_vec(&reply)?,
                aad: &aad,
            },
        )
        .map_err(|_| anyhow!("发送失败"))?;
    ensure!(!stop.load(Ordering::Acquire), "共享已关闭");
    send(c, &[nonce.as_slice(), encrypted.as_slice()].concat())
}
