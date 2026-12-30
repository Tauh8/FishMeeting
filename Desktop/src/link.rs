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
fn is_direct_lan_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            !v4.is_unspecified()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_multicast()
                && !v4.is_broadcast()
                && !(o[0] == 198 && (o[1] == 18 || o[1] == 19))
                && !(o[0] == 100 && (o[1] & 0xC0) == 64)
        }
        std::net::IpAddr::V6(v6) => !v6.is_unspecified() && !v6.is_loopback(),
    }
}

fn local_ip() -> Result<std::net::IpAddr> {
    let probed = UdpSocket::bind("0.0.0.0:0")
        .and_then(|probe| {
            probe.connect("192.0.2.1:9")?;
            Ok(probe.local_addr()?.ip())
        })
        .ok();
    if let Some(ip) = probed.filter(|ip| is_direct_lan_ip(*ip)) {
        return Ok(ip);
    }
    if let Some(ip) = crate::platform::lan_ipv4() {
        return Ok(std::net::IpAddr::V4(ip));
    }
    probed.ok_or_else(|| anyhow!("无法获取局域网地址"))
}

impl Share {
    pub fn start(n: &Note, audio: bool) -> Result<Self> {
        let listener = TcpListener::bind((local_ip()?, 0))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn direct_lan_filter_rejects_virtual_tun_and_link_local() {
        assert!(!is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(198, 18, 0, 1))));
        assert!(!is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(
            198, 19, 255, 1
        ))));
        assert!(!is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1))));
        assert!(!is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1))));
        assert!(!is_direct_lan_ip(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(
            192, 168, 0, 108
        ))));
        assert!(is_direct_lan_ip(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5))));
    }
}
