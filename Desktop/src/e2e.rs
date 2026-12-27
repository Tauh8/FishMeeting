// End-to-end tests use the real import worker, HTTP requests, event loop, AI
// processing, background writer and archive reader. Only the remote endpoints
// are replaced. No external audio, provider accounts or active devices.
use super::*;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
};

fn source() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("synthetic-{}.wav", id()));
    let mut wav = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..144000 {
        wav.write_sample(0_i16).unwrap();
        wav.write_sample(((i as f32 * 0.1).sin() * 18000.) as i16)
            .unwrap();
    }
    wav.finalize().unwrap();
    path
}
fn service(reject: bool) -> (String, thread::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let mut requests = vec![];
        let mut job = String::new();
        let start = Instant::now();
        for route in ["/submit", "/query", "/chat/completions"] {
            let mut stream = loop {
                if let Ok((s, _)) = listener.accept() {
                    break s;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(25),
                    "timeout waiting for {route}"
                );
                thread::sleep(Duration::from_millis(10));
            };
            // Accepted sockets can inherit the nonblocking listener on macOS.
            // Read the complete request, even when it arrives after accept().
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(6)))
                .unwrap();
            let mut input = BufReader::new(&stream);
            let mut line = String::new();
            input.read_line(&mut line).unwrap();
            assert!(line.starts_with(&format!("POST {route} ")), "{line}");
            let mut size = 0;
            loop {
                line.clear();
                assert!(input.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.trim_end().split_once(':').unwrap();
                match key.to_lowercase().as_str() {
                    "content-length" => size = value.trim().parse::<usize>().unwrap(),
                    "x-api-request-id" if route == "/submit" => job = value.to_string(),
                    "x-api-request-id" => assert_eq!(job, value),
                    "x-api-key" => assert_eq!(value.trim(), "file-fixture"),
                    "authorization" => assert_eq!(value.trim(), "Bearer model-fixture"),
                    _ => {}
                }
            }
            assert!(size > 0 && size < 1_000_000);
            let mut bytes = vec![0; size];
            input.read_exact(&mut bytes).unwrap();
            requests.push(serde_json::from_slice(&bytes).unwrap());
            let reply=match route {
                "/submit"=>json!({}),
                "/query"=>json!({"result":{"utterances":[
                    {"text":"潮汐计划安排在周五上线。","start_time":1000,"end_time":2400,"additions":{"speaker":"97"}},
                    {"text":"今天讨论上线安排。","start_time":0,"end_time":950,"additions":{"speaker":"林老师"}}
                ]}}),
                _=>json!({"choices":[{"message":{"content":json!({"suggestedTitle":"潮汐计划上线安排","coreConclusions":[{"text":"周五上线","anchor":"00:00:01"}]}).to_string()}}]})
            }.to_string();
            let status = if reject {
                "402 Payment Required"
            } else {
                "200 OK"
            };
            write!(stream,"HTTP/1.1 {status}\r\nX-Api-Status-Code: 20000000\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
            if reject {
                break;
            }
        }
        if !reject {
            assert!(!job.is_empty())
        }
        requests
    });
    (base, server)
}

fn exercise(reject: bool) {
    let (base, server) = service(reject);
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx);
    app.config = Config {
        detect: false,
        base,
        key: "model-fixture".into(),
        speech: "live-fixture".into(),
        file_key: "file-fixture".into(),
        ..Default::default()
    };
    app.config.file_asr.streaming = false;
    app.voices.clear();
    app.project = "产品".into();
    app.config.words.insert("产品".into(), "潮汐计划".into());
    app.config
        .words
        .insert("其他项目".into(), "不应发送".into());
    let path = source();
    let original = fs::read(&path).unwrap();
    app.import_file(path.clone());
    let start = Instant::now();
    while app.busy {
        app.events(&ctx);
        assert!(start.elapsed() < Duration::from_secs(30), "{}", app.status);
        thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::remove_file(&path).unwrap();
    if reject {
        assert!(app.status.contains("余额"), "{}", app.status);
        assert!(app.notes.is_empty());
        assert_eq!(server.join().unwrap().len(), 1);
        return;
    }
    assert!(app.page == Page::Meeting, "{}", app.status);
    let n = &app.notes[app.selected];
    assert_eq!(n.title, "潮汐计划上线安排", "{}", app.status);
    assert_eq!(n.lines.len(), 2);
    assert_eq!(n.lines[0].speaker, "林老师");
    assert_eq!(n.lines[1].speaker, "说话人 1");
    assert_eq!(n.points[0].anchor.as_deref(), Some(n.lines[1].id.as_str()));
    let calls = server.join().unwrap();
    assert_eq!(
        calls[0]["request"]["voiceprints"],
        json!([{"id":"550e8400-e29b-41d4-a716-446655440000"}])
    );
    assert_eq!(calls[0]["request"]["ssd_version"], "300");
    let words = calls[0]["request"]["corpus"]["context"].as_str().unwrap();
    assert!(words.contains("潮汐计划") && !words.contains("不应发送"));
    assert!(calls[2]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("周五上线"));
    let dir = folder(&n.id);
    drop(app);
    let restored = library::reload_test_note(&dir).unwrap();
    assert_eq!(restored.project, "产品");
    assert_eq!(restored.lines[0].speaker, "林老师");
    assert_eq!(restored.points[0].text, "周五上线");
    assert_eq!(restored.title, "潮汐计划上线安排");
    assert!(restored.transcript().contains("潮汐计划"));
    let wav = hound::WavReader::open(library::track(&dir, false)).unwrap();
    assert_eq!(wav.spec().sample_rate, 16000);
    assert!(wav.duration() > 47000);
    drop(wav);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_speakers_minutes_and_reopen() {
    let path = crate::voice::index("file-fixture");
    crate::model::write(
        &path,
        &crate::voice::Voices::from([(
            "林老师".into(),
            "550e8400-e29b-41d4-a716-446655440000".into(),
        )]),
    )
    .unwrap();
    exercise(false);
    fs::remove_file(path).unwrap();
}
#[test]
fn out_of_credit_preserves_original_without_empty_meeting() {
    exercise(true)
}
