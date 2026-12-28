use super::{diagnostics::Report, timeline::Timeline, window::Feed, LiveOptions};
use crate::{
    model::id,
    voice::{Channel, LiveSpeakers},
    Event,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    sync::{mpsc::Sender, Arc},
    time::Duration,
};
use tokio::{
    net::TcpStream,
    time::{sleep, timeout, Instant},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Error, Message},
    MaybeTlsStream, WebSocketStream,
};

pub(super) const ENDPOINT: &str = "wss://openspeech.bytedance.com/api/v3/speech-to-text/realtime";
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Issue {
    Connection,
    Timeout,
    Offline,
    Secure,
    Service,
    Malformed,
    Backlog,
    Billing,
    Quota,
    Concurrency,
    RateLimit,
    Auth,
    Permission,
    Rejected,
    Request,
}
impl Issue {
    fn hint(self) -> &'static str {
        match self {
            Self::Connection => "连接中断",
            Self::Timeout => "连接超时",
            Self::Offline => "网络不可用",
            Self::Secure => "无法建立安全连接",
            Self::Service => "服务暂不可用",
            Self::Malformed => "服务响应异常",
            Self::Backlog => "音频积压超过 60 秒，部分转写可能缺失",
            Self::Billing => "请检查火山引擎账户余额和欠费记录",
            Self::Quota => "请检查语音识别额度",
            Self::Concurrency => "已达到并发上限，电脑声音和麦克风各占一路",
            Self::RateLimit => "请求过于频繁",
            Self::Auth => "请检查语音 API Key",
            Self::Permission => "请确认项目已开通豆包流式语音识别 2.0",
            Self::Rejected => "请检查服务权限、语音密钥和用量限制",
            Self::Request => "部分音频未被服务接受",
        }
    }
    fn retries(self) -> bool {
        matches!(
            self,
            Self::Connection
                | Self::Timeout
                | Self::Offline
                | Self::Secure
                | Self::Service
                | Self::Malformed
                | Self::Backlog
        )
    }
    pub(super) fn transport(err: Error) -> Self {
        match err {
            Error::Http(resp) => match resp.status().as_u16() {
                401 => Self::Auth,
                402 => Self::Billing,
                403 => Self::Permission,
                408 | 504 => Self::Timeout,
                429 => Self::RateLimit,
                500..=599 => Self::Service,
                _ => Self::Rejected,
            },
            Error::Tls(_) => Self::Secure,
            Error::Io(e) if e.kind() == std::io::ErrorKind::TimedOut => Self::Timeout,
            Error::Io(e) if e.kind() == std::io::ErrorKind::NetworkUnreachable => Self::Offline,
            _ => Self::Connection,
        }
    }
    // Never display provider free text or identifiers. They may contain the
    // request payload, transcripts or credentials.
    fn event(v: &Value) -> Option<Self> {
        let kind = v["type"].as_str()?;
        if kind != "error" && !kind.ends_with(".failed") {
            return None;
        }
        let err = &v["error"];
        let code = err["code"].as_str().unwrap_or_default();
        let reason = err["message"]
            .as_str()
            .or_else(|| err.as_str())
            .or_else(|| v["message"].as_str())
            .unwrap_or_default();
        let summary = format!(
            "{} {} {}",
            code,
            err["type"].as_str().unwrap_or_default(),
            reason
        )
        .to_lowercase()
        .replace(['_', '-'], " ");
        let has = |patterns: &[&str]| patterns.iter().any(|s| summary.contains(s));
        Some(
            if has(&[
                "insufficient balance",
                "balance not enough",
                "balance is insufficient",
                "payment required",
                "arrears",
                "欠费",
                "余额不足",
            ]) {
                Self::Billing
            } else if has(&[
                "concurrency limit",
                "concurrent limit",
                "concurrent requests",
                "并发超限",
                "并发数超",
                "并发限制",
            ]) {
                Self::Concurrency
            } else if has(&["rate limit", "too many requests", "限流", "请求过于频繁"]) {
                Self::RateLimit
            } else if has(&[
                "insufficient quota",
                "quota exceeded",
                "quota exhausted",
                "额度不足",
                "配额不足",
                "额度用尽",
            ]) {
                Self::Quota
            } else if has(&[
                "invalid api key",
                "authentication error",
                "unauthorized",
                "密钥无效",
                "鉴权失败",
            ]) {
                Self::Auth
            } else if has(&[
                "permission denied",
                "access denied",
                "forbidden",
                "未开通",
                "无权限",
            ]) {
                Self::Permission
            } else if matches!(
                code,
                "server_error" | "internal_error" | "service_unavailable"
            ) {
                Self::Service
            } else if kind.ends_with(".input_audio_transcription.failed")
                || matches!(
                    code,
                    "audio_input_timeout" | "session_expired" | "session_conflict"
                )
            {
                Self::Connection
            } else if kind == "error" {
                Self::Request
            } else {
                Self::Rejected
            },
        )
    }
}
async fn receive(socket: &mut Socket, report: &mut Report, key: &str) -> Result<Value, Issue> {
    loop {
        let msg = socket
            .next()
            .await
            .ok_or(Issue::Connection)?
            .map_err(|e| report.transport(e, key))?;
        if let Message::Close(frame) = &msg {
            report.close_code = frame.as_ref().map(|f| u16::from(f.code));
            return Err(Issue::Connection);
        }
        if msg.is_text() || msg.is_binary() {
            let v: Value =
                serde_json::from_slice(&msg.into_data()).map_err(|_| Issue::Malformed)?;
            if !v["type"].is_string() {
                return Err(Issue::Malformed);
            }
            report.observe(&v, key);
            return Ok(v);
        }
    }
}

pub(super) struct Transcriber<'a> {
    pub meeting: u64,
    pub endpoint: &'a str,
    pub feed: Arc<Feed>,
    pub key: String,
    pub words: Vec<String>,
    pub options: LiveOptions,
    pub me: bool,
    pub tx: Sender<Event>,
}

impl Transcriber<'_> {
    fn notice(&self, text: &str) {
        let label = if self.me { "麦克风" } else { "电脑声音" };
        let _ = self
            .tx
            .send(Event::Notice(format!("豆包实时转写 · {label} · {text}")));
    }
    async fn open(&self, report: &mut Report, speakers: &LiveSpeakers) -> Result<Socket, Issue> {
        let mut request = self
            .endpoint
            .into_client_request()
            .map_err(|_| Issue::Malformed)?;
        request.headers_mut().insert(
            "X-Api-Key",
            self.key.trim().parse().map_err(|_| Issue::Auth)?,
        );
        let (mut socket, response) = connect_async(request)
            .await
            .map_err(|e| report.transport(e, &self.key))?;
        report.handshake(
            response.status().as_u16(),
            response
                .headers()
                .get("X-Tt-Logid")
                .and_then(|v| v.to_str().ok()),
            &self.key,
        );
        let mut setup = self.options.setup(&self.words);
        crate::voice::configure(&mut setup["extension"]["request"], &speakers.voices, true);
        socket
            .send(Message::Text(setup.to_string()))
            .await
            .map_err(|e| report.transport(e, &self.key))?;
        let first = receive(&mut socket, report, &self.key).await?;
        if let Some(issue) = Issue::event(&first) {
            return Err(if issue == Issue::Request {
                Issue::Rejected
            } else {
                issue
            });
        }
        if first["type"] != "session.created" {
            return Err(Issue::Malformed);
        }
        Ok(socket)
    }

    pub async fn run(self) {
        // A hard end-of-meeting deadline covers opening, backoff, sending and
        // receipt of the last final, even if the peer never responds.
        let deadline = async {
            self.feed.closed().await;
            sleep(Duration::from_secs(7)).await;
        };
        let mut report = Report::default();
        tokio::select! {
            _=deadline=>{
                report.log("drainTimeout",Some(Issue::Timeout));
                self.notice("尾句未能确认，原录音已保留");
            },
            _=self.retry(&mut report)=>{}
        }
    }
    async fn retry(&self, report: &mut Report) {
        let mut speakers = if !self.me && self.options.speakers() {
            LiveSpeakers::new(crate::voice::load(&self.key).unwrap_or_else(|_| {
                self.notice("声纹库读取失败，继续区分说话人");
                Default::default()
            }))
        } else {
            LiveSpeakers::default()
        };
        let mut delay = 0u64;
        let mut last = None;
        let mut drain_failures = 0;
        loop {
            let (available, finished, confirmed) = {
                let mut w = self.feed.state.lock().unwrap();
                w.advance();
                (w.available(), w.finished, w.confirmed)
            };
            if !available {
                if finished {
                    return;
                }
                self.feed.changed.notified().await;
                continue;
            }
            report.start(self.meeting, self.me, &self.feed.state.lock().unwrap());
            let Err(issue) = self.stream(&mut speakers, last.is_some(), report).await else {
                report.log("closed", None);
                // Pausing drains the current socket. Resume with a fresh clock
                // and provider labels. Only cloud identities survive across sessions.
                let mut w = self.feed.state.lock().unwrap();
                w.advance();
                if w.finished && !w.available() {
                    return;
                }
                delay = 0;
                last = None;
                drain_failures = 0;
                continue;
            };
            let _ = self.tx.send(Event::Draft(self.me, String::new()));
            report.failure(issue);
            if !issue.retries() {
                self.notice(&format!("{}。本地录音继续保存。", issue.hint()));
                return;
            }
            let (finished, progress) = {
                let mut w = self.feed.state.lock().unwrap();
                w.rewind();
                report.rewind(&w);
                (w.finished, w.confirmed > confirmed)
            };
            if progress {
                delay = 0;
                last = None;
            }
            if finished {
                drain_failures += 1;
                if drain_failures >= 2 {
                    report.log("drainFailed", Some(issue));
                    self.notice("尾句未能确认，原录音已保留");
                    return;
                }
                report.log("drainRetry", Some(issue));
            } else {
                report.log("reconnecting", Some(issue));
                if last != Some(issue) {
                    self.notice(&format!("{}，正在重连并补传。原录音已保留。", issue.hint()));
                }
                delay = (delay + 250).min(3000);
                let pause = sleep(Duration::from_millis(delay));
                tokio::pin!(pause);
                while !self.feed.state.lock().unwrap().finished {
                    tokio::select! {
                        _=&mut pause=>break,
                        _=self.feed.changed.notified()=>{}
                    }
                }
            }
            last = Some(issue);
        }
    }
    async fn stream(
        &self,
        speakers: &mut LiveSpeakers,
        mut recovering: bool,
        report: &mut Report,
    ) -> Result<(), Issue> {
        let mut socket = match timeout(Duration::from_secs(10), self.open(report, speakers))
            .await
            .map_err(|_| Issue::Timeout)?
        {
            Err(Issue::Rejected | Issue::Permission) if !speakers.voices.is_empty() => {
                // Handshake failed before any audio was sent. Keep transcription
                // available even if a cloud print expired or lacks permission.
                self.notice("声纹匹配未获接受，本场改用普通说话人分离");
                speakers.voices.clear();
                timeout(Duration::from_secs(10), self.open(report, speakers))
                    .await
                    .map_err(|_| Issue::Timeout)??
            }
            result => result?,
        };
        let rate = self.options.rate() as f64;
        let (origin, replay_to, mut reserved, truncated) = {
            let mut w = self.feed.state.lock().unwrap();
            // Audio continues during backoff and socket setup. Rebase only
            // while the new socket is empty, before taking its first packet.
            let truncated = w.lost() || w.cursor > w.confirmed;
            if w.lost() {
                w.rewind();
                w.advance();
            }
            report.rebase(&w);
            if truncated {
                report.rewind(&w)
            }
            (w.cursor, w.high_water, w.reserve_head(), truncated)
        };
        report.log("opened", None);
        if truncated {
            report.log("windowTruncated", Some(Issue::Backlog));
            self.notice(Issue::Backlog.hint());
        }
        let mut timeline = Timeline::new(origin as f64 / rate, self.options.word_timestamps);
        let mut channel = Channel::default();
        let mut closing = None;
        let mut warned_request = false;
        let mut warned_draft = false;
        let mut warned_empty = false;
        loop {
            let (available, finished, cursor) = {
                let w = self.feed.state.lock().unwrap();
                if w.lost() && reserved.is_empty() {
                    return Err(Issue::Backlog);
                }
                (
                    !reserved.is_empty() || w.available(),
                    w.draining(),
                    w.cursor,
                )
            };
            let sending = closing.is_none() && (available || finished);
            report.phase = if closing.is_some() {
                "drain"
            } else {
                "receive"
            };
            let event = tokio::select! {
                packet=receive(&mut socket,report,&self.key)=>packet?,
                _=self.feed.changed.notified(), if !finished && !available=>continue,
                _=async {if let Some(d)=closing {tokio::time::sleep_until(d).await;}},if closing.is_some()=>return Err(Issue::Timeout),
                _=std::future::ready(()),if sending=>{
                    let (message,len)=if available {
                        let bytes=if let Some(saved)=reserved.pop_front(){saved}else{
                            let w=self.feed.state.lock().unwrap();
                            if w.lost(){return Err(Issue::Backlog);}
                            w.packet()
                        };
                        (json!({"type":"input_audio_buffer.append","event_id":id(),"audio":STANDARD.encode(&bytes)}),bytes.len())
                    }else{
                        closing=Some(Instant::now()+Duration::from_secs(4));
                        (json!({"type":"session.close","event_id":id()}),0)
                    };
                    report.phase=if len>0{"append"}else{"close"};
                    timeout(Duration::from_secs(7),socket.send(Message::Text(message.to_string()))).await
                        .map_err(|_|Issue::Timeout)?.map_err(|e|report.transport(e,&self.key))?;
                    let mut w=self.feed.state.lock().unwrap();
                    w.sent(len);
                    report.progress(&w);
                    continue;
                }
            };
            if event["type"] == "session.closed" {
                report.phase = if closing.is_none() {
                    "remoteClose"
                } else if timeline.pending() {
                    "missingFinal"
                } else {
                    "closed"
                };
                return if closing.is_some() && !timeline.pending() {
                    Ok(())
                } else {
                    Err(Issue::Connection)
                };
            }
            if let Some(issue) = Issue::event(&event) {
                if issue != Issue::Request {
                    report.phase = "server";
                    return Err(issue);
                }
                if !warned_request {
                    report.log("requestError", Some(issue));
                    self.notice(issue.hint());
                    warned_request = true;
                }
                continue;
            }
            let update = timeline.accept(&event, (cursor - origin) as f64 / rate);
            report.pending = timeline.pending();
            report.partial_fallbacks += u64::from(update.recovered);
            report.empty_finals += u64::from(update.empty);
            if update.recovered && !warned_draft {
                report.log("partialFallback", None);
                self.notice("部分句子未收到定稿，已保留实时草稿");
                warned_draft = true;
            } else if update.empty && !warned_empty {
                report.log("emptyFinal", None);
                self.notice("部分语音未返回文字，原录音已保留");
                warned_empty = true;
            }
            if let Some(draft) = update.draft {
                let _ = self.tx.send(Event::Draft(self.me, draft));
            }
            for mut line in update.lines {
                let end = line.end;
                if self.me {
                    line.speaker = "我".into();
                } else {
                    line.speaker = if self.options.speakers() {
                        speakers.assign(&line.speaker, &mut channel)
                    } else {
                        "其他人".into()
                    };
                }
                let _ = self.tx.send(Event::Line(self.me, line));
                report.speakers = channel.counts;
                report.emitted += 1;
                let through = {
                    let mut w = self.feed.state.lock().unwrap();
                    w.acknowledge(end);
                    report.progress(&w);
                    w.confirmed
                };
                if recovering && through >= replay_to {
                    report.log("recovered", None);
                    self.notice("转写已恢复");
                    recovering = false;
                }
            }
        }
    }
}

// Explicit file streaming uses real-time cadence with backpressure, with no
// reconnect or resubmission. A missing final acknowledgement is a failure.

pub(crate) fn stream_file(
    path: &std::path::Path,
    c: &crate::model::Config,
    project: &str,
) -> anyhow::Result<Vec<crate::model::Line>> {
    use anyhow::{anyhow, ensure, Context};
    let mut file = hound::WavReader::open(path)?;
    ensure!(
        file.spec().sample_rate == 16000 && file.spec().channels == 1 && file.len() > 0,
        "录音格式不支持"
    );
    let me = Transcriber {
        meeting: 0,
        endpoint: ENDPOINT,
        feed: Arc::new(Feed::new(16000)),
        key: c.speech.clone(),
        words: c.terms(project),
        options: LiveOptions {
            rate: 16000,
            ..c.live_asr.clone()
        },
        me: false,
        tx: std::sync::mpsc::channel().0,
    };
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let mut report=Report::default();
        let mut labels=if me.options.speakers(){LiveSpeakers::new(crate::voice::load(&me.key)?)}else{LiveSpeakers::default()};
        let mut socket=timeout(Duration::from_secs(15),me.open(&mut report,&labels)).await.context("流式识别连接超时")?.map_err(|e|anyhow!(e.hint()))?;
        let mut timeline=Timeline::new(0.,me.options.word_timestamps);
        let mut channel=Channel::default();
        let mut rows=vec![];
        let mut sent=0u32;
        let mut tick=Instant::now();
        let mut closing=false;
        loop {
            tokio::select! {
                packet=receive(&mut socket,&mut report,&me.key)=>{
                    let event=packet.map_err(|e|anyhow!(e.hint()))?;
                    if let Some(issue)=Issue::event(&event){anyhow::bail!(issue.hint());}
                    if event["type"]=="session.closed"{
                        ensure!(closing && !timeline.pending(),"录音转写未完成，原文件已保留");
                        ensure!(!rows.is_empty(),"没有识别到说话内容，请检查录音");
                        return Ok(rows);
                    }
                    for mut line in timeline.accept(&event,sent as f64/16000.).lines {
                        line.speaker=if me.options.speakers() {
                            labels.assign(&line.speaker,&mut channel)
                        } else {"其他人".into()};
                        rows.push(line);
                    }
                }
                _=tokio::time::sleep_until(tick)=>{
                    ensure!(!closing,"等待尾句超时，未重复提交");
                    let message=if sent<file.len(){
                        let count=(file.len()-sent).min(1280);
                        let mut bytes=Vec::with_capacity(2560);
                        for sample in file.samples::<i16>().take(count as usize){bytes.extend(sample?.to_le_bytes());}
                        ensure!(bytes.len()==count as usize*2,"录音读取不完整");
                        sent+=count;
                        tick=tick.max(Instant::now().checked_sub(Duration::from_millis(5)).unwrap_or_else(Instant::now))+Duration::from_secs_f64(count as f64/16000.);
                        json!({"type":"input_audio_buffer.append","event_id":id(),"audio":STANDARD.encode(bytes)})
                    }else{
                        closing=true;
                        tick=Instant::now()+Duration::from_secs(30);
                        json!({"type":"session.close","event_id":id()})
                    };
                    timeout(Duration::from_secs(10),socket.send(Message::Text(message.to_string()))).await
                        .context("录音上传超时")?.context("录音转写中断，原文件已保留")?;
                }
            }
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    #[test]
    fn explicit_rejections_do_not_retry_or_expose_free_text() {
        for (code, issue) in [
            ("invalid_api_key", Issue::Auth),
            ("insufficient_balance", Issue::Billing),
            ("concurrency_limit_exceeded", Issue::Concurrency),
            ("insufficient_quota", Issue::Quota),
            ("rate_limit_exceeded", Issue::RateLimit),
            ("permission_denied", Issue::Permission),
        ] {
            let v =
                json!({"type":"session.failed","error":{"code":code,"message":"do-not-log-this"}});
            let cause = Issue::event(&v).unwrap();
            assert_eq!(cause, issue);
            assert!(!cause.retries());
            assert!(!cause.hint().contains("do-not-log-this"));
        }
        let v = json!({"type":"conversation.item.input_audio_transcription.failed"});
        assert!(Issue::event(&v).unwrap().retries());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn overflowing_audio_advances_during_reconnect_and_first_send() {
        super::super::diagnostics::take_test_rows();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("ws://{}", server.local_addr().unwrap());
        let feed = Arc::new(Feed::new(16000));
        // Force an overflow before the first connection, another during the
        // second handshake and a further two packets after the first send.
        feed.append(&vec![7; 16000 * 61]);
        let (tx, rx) = std::sync::mpsc::channel();
        let client = Transcriber {
            meeting: 1,
            endpoint: &endpoint,
            feed: feed.clone(),
            key: "sample".into(),
            words: vec![],
            options: LiveOptions::default(),
            me: false,
            tx,
        };
        let serve = async {
            for pass in 0..2 {
                let mut socket = accept_async(server.accept().await.unwrap().0)
                    .await
                    .unwrap();
                let _ = socket.next().await.unwrap().unwrap();
                if pass == 0 {
                    socket
                        .send(Message::Text(
                            json!({"type":"session.failed","error":{"code":"session_expired"}})
                                .to_string(),
                        ))
                        .await
                        .unwrap();
                    continue;
                }
                feed.append(&[8; 1280]);
                socket
                    .send(Message::Text(json!({"type":"session.created"}).to_string()))
                    .await
                    .unwrap();
                let mut first_bytes = vec![];
                while let Some(msg) = socket.next().await {
                    let m: Value = serde_json::from_slice(&msg.unwrap().into_data()).unwrap();
                    if m["type"] == "session.close" {
                        break;
                    }
                    let data = STANDARD.decode(m["audio"].as_str().unwrap()).unwrap();
                    first_bytes.push(data[0]);
                    if first_bytes.len() == 1 {
                        feed.append(&[9; 2560]);
                        feed.finish();
                        let row = json!({"type":"conversation.item.input_audio_transcription.completed","item_id":"test","transcript":"恢复第一句","audio_start_ms":0,"usage":{"audio_duration_ms":80}});
                        socket.send(Message::Text(row.to_string())).await.unwrap();
                    }
                }
                assert_eq!(first_bytes.len(), 752);
                assert_eq!(&first_bytes[748..], &[7, 8, 9, 9]);
                socket
                    .send(Message::Text(json!({"type":"session.closed"}).to_string()))
                    .await
                    .unwrap();
            }
        };
        timeout(Duration::from_secs(5), async {
            tokio::join!(client.run(), serve)
        })
        .await
        .unwrap();
        let lines = rx
            .try_iter()
            .filter_map(|e| {
                if let Event::Line(_, l) = e {
                    Some(l)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start, 1.08);
        let logs = super::super::diagnostics::take_test_rows();
        let row = logs
            .iter()
            .find(|v| v["stage"] == "windowTruncated")
            .unwrap();
        assert_eq!(row["liveASR"]["originMs"], 1080);
        assert_eq!(row["liveASR"]["discardedMs"], 1080);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn replay_recovers_only_unconfirmed_tail_pause_uses_new_socket_and_absolute_times() {
        super::super::diagnostics::take_test_rows();
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("ws://{}", server.local_addr().unwrap());
        let feed = Arc::new(Feed::new(16000));
        feed.append(&[1; 1280]);
        feed.append(&[2; 1280]);
        feed.pause();
        feed.append(&[3; 320]);
        feed.finish();
        let (tx, rx) = std::sync::mpsc::channel();
        let client = Transcriber {
            meeting: 1,
            endpoint: &endpoint,
            feed,
            key: "offline-test".into(),
            words: vec![],
            options: LiveOptions::default(),
            me: false,
            tx,
        };
        let serve = async {
            for (pass, expected) in [vec![(1, 1280), (2, 1280)], vec![(2, 1280)], vec![(3, 320)]]
                .into_iter()
                .enumerate()
            {
                let mut socket = accept_async(server.accept().await.unwrap().0)
                    .await
                    .unwrap();
                let mut received = vec![];
                while let Some(msg) = socket.next().await {
                    let v: Value = serde_json::from_slice(&msg.unwrap().into_data()).unwrap();
                    match v["type"].as_str().unwrap() {
                        "session.create" => socket
                            .send(Message::Text(json!({"type":"session.created"}).to_string()))
                            .await
                            .unwrap(),
                        "input_audio_buffer.append" => {
                            let bytes = STANDARD.decode(v["audio"].as_str().unwrap()).unwrap();
                            received.push((bytes[0], bytes.len() / 2));
                        }
                        "session.close" => break,
                        _ => unreachable!(),
                    }
                }
                assert_eq!(received, expected);
                let end = if pass == 2 { 20 } else { 80 };
                let row = json!({"type":"conversation.item.input_audio_transcription.completed","item_id":"same-id","extension":{"segments":[{"start_ms":0,"end_ms":end,"text":format!("发言{pass}"),"speaker":"A"}]}});
                socket.send(Message::Text(row.to_string())).await.unwrap();
                if pass == 0 {
                    let missing = json!({"type":"conversation.item.input_audio_transcription.partial","item_id":"missing","partial_transcript":"这一句尚未定稿"});
                    socket
                        .send(Message::Text(missing.to_string()))
                        .await
                        .unwrap();
                }
                socket
                    .send(Message::Text(json!({"type":"session.closed"}).to_string()))
                    .await
                    .unwrap();
                let _ = socket.close(None).await;
            }
        };
        timeout(Duration::from_secs(3), async {
            tokio::join!(client.run(), serve)
        })
        .await
        .unwrap();
        let lines = rx
            .try_iter()
            .filter_map(|e| match e {
                Event::Line(_, l) => Some(l),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines.iter().map(|l| l.start).collect::<Vec<_>>(),
            [0., 0.08, 0.16]
        );
        assert_eq!(lines[2].end, 0.18);
        assert_eq!(lines[0].speaker, "说话人 1");
        assert_eq!(lines[1].speaker, "其他人");
        let logs = super::super::diagnostics::take_test_rows();
        let stage =
            |stage: &str| logs.iter().find(|row| row["stage"] == stage).unwrap()["liveASR"].clone();
        let failure = stage("interrupted");
        assert_eq!(failure["phase"], "missingFinal");
        assert_eq!(failure["pending"], true);
        assert_eq!(failure["sentMs"], 160);
        assert_eq!(failure["finalizedThroughMs"], 80);
        assert_eq!(failure["speakers"]["created"], 1);
        let recovered = stage("recovered");
        assert_eq!(recovered["originMs"], 80);
        assert_eq!(recovered["replayMs"], 80);
        assert_eq!(recovered["finalizedThroughMs"], 160);
        assert_eq!(recovered["speakers"]["uncertain"], 1);
        let encoded = serde_json::to_string(&logs).unwrap();
        for secret in ["offline-test", "same-id", "发言", "尚未定稿"] {
            assert!(!encoded.contains(secret));
        }
    }
    #[tokio::test(flavor = "current_thread")]
    async fn cloud_session_sends_only_ids_keeps_names_and_falls_back_before_audio() {
        for (mic, reject) in [(false, false), (false, true), (true, false)] {
            let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("ws://{}", server.local_addr().unwrap());
            let feed = Arc::new(Feed::new(16000));
            feed.append(&[12; 1280]);
            feed.finish();
            let (tx, rx) = std::sync::mpsc::channel();
            let key = id();
            let speaker = id();
            let path = crate::voice::index(&key);
            crate::model::write(
                &path,
                &crate::voice::Voices::from([("林老师".into(), speaker.clone())]),
            )
            .unwrap();
            let client = Transcriber {
                meeting: 4,
                endpoint: &endpoint,
                feed,
                key,
                words: vec![],
                options: LiveOptions::default(),
                me: mic,
                tx,
            };
            let serve = async {
                for pass in 0..=usize::from(reject) {
                    let mut socket = accept_async(server.accept().await.unwrap().0)
                        .await
                        .unwrap();
                    let setup: Value =
                        serde_json::from_slice(&socket.next().await.unwrap().unwrap().into_data())
                            .unwrap();
                    let request = &setup["extension"]["request"];
                    if !mic && pass == 0 {
                        assert_eq!(request["voiceprints"], json!([{"id":speaker}]));
                        assert_eq!(request["ssd_mode"], 2);
                        assert!(!request.to_string().contains("林老师"));
                        if reject {
                            socket.send(Message::Text(json!({"type":"session.failed","error":{"code":"permission_denied"}}).to_string())).await.unwrap();
                            continue;
                        }
                    } else {
                        assert!(request.get("voiceprints").is_none());
                    }
                    socket
                        .send(Message::Text(json!({"type":"session.created"}).to_string()))
                        .await
                        .unwrap();
                    let mut count = 0;
                    while let Some(packet) = socket.next().await {
                        let input: Value =
                            serde_json::from_slice(&packet.unwrap().into_data()).unwrap();
                        if input["type"] == "session.close" {
                            break;
                        }
                        count += 1;
                    }
                    assert_eq!(count, 1);
                    let event = json!({"type":"conversation.item.input_audio_transcription.completed","item_id":"item","extension":{"segments":[{"start_ms":0,"end_ms":80,"speaker_id":"林老师","text":"你好"}]}});
                    socket.send(Message::Text(event.to_string())).await.unwrap();
                    socket
                        .send(Message::Text(json!({"type":"session.closed"}).to_string()))
                        .await
                        .unwrap();
                }
            };
            timeout(Duration::from_secs(4), async {
                tokio::join!(client.run(), serve)
            })
            .await
            .unwrap();
            let lines = rx
                .try_iter()
                .filter_map(|e| {
                    if let Event::Line(_, l) = e {
                        Some(l.speaker)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(
                lines,
                [if mic {
                    "我"
                } else if reject {
                    "说话人 1"
                } else {
                    "林老师"
                }]
            );
            std::fs::remove_file(path).unwrap();
        }
    }
}
