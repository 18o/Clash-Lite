use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};

fn fixture() -> (Vec<u8>, Vec<u8>, Package) {
    let mut data = vec![42; 512 * 1024];
    data[..4].copy_from_slice(b"PK\x03\x04");
    let sha = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let json = serde_json::json!({"tag_name":"v9.10.0","draft":false,"prerelease":false,
        "assets":[{"name":filename("9.10.0").unwrap(),"size":data.len(),"digest":format!("sha256:{sha}")}]}).to_string().into_bytes();
    let State::Available(p) = select(&json, "9.9.0").unwrap() else {
        panic!()
    };
    (data, json, p)
}

fn mock(
    responses: Vec<(String, Vec<u8>)>,
) -> (
    Worker,
    mpsc::Receiver<State>,
    thread::JoinHandle<Vec<String>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let repository = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let (events, rx) = mpsc::channel();
    let server = thread::spawn(move || {
        responses
            .into_iter()
            .map(|(header, body)| {
                let start = Instant::now();
                let mut stream = loop {
                    if let Ok((s, _)) = listener.accept() {
                        break s;
                    }
                    assert!(start.elapsed() < Duration::from_secs(10));
                    thread::sleep(Duration::from_millis(10));
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let req = BufReader::new(&stream)
                    .lines()
                    .map(|l| l.unwrap())
                    .take_while(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                write!(stream, "HTTP/1.1 {header}\r\nConnection: close\r\n\r\n").unwrap();
                let _ = stream.write_all(&body);
                if body.len() == 131072 {
                    thread::sleep(Duration::from_millis(650));
                }
                req.to_ascii_lowercase()
            })
            .collect()
    });
    (
        Worker {
            port: None,
            repository,
            events,
            cancel: Arc::default(),
        },
        rx,
        server,
    )
}
fn full(data: Vec<u8>) -> (String, Vec<u8>) {
    (format!("200 OK\r\nContent-Length: {}", data.len()), data)
}

#[test]
fn exit_then_restart_or_cancel() {
    for discard in [false, true] {
        let (data, json, p) = fixture();
        let tmp = tempfile::tempdir().unwrap();
        let mut manager = Manager::new(tmp.path(), false);
        let dir = manager.dir.clone();
        fs::create_dir(&dir).unwrap();
        let (worker, rx, server) = mock(vec![(full(data.clone()).0, data[..131072].to_vec())]);
        let cancel = worker.cancel.clone();
        let dest = dir.clone();
        let pkg = p.clone();
        let handle = thread::spawn(move || {
            let _ = worker.download(&dest, &pkg);
        });
        while !matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            State::Downloading { received: 1.., .. }
        ) {}
        manager.job = Some(Job { cancel, rx, handle });
        if discard {
            manager.command(Action::Cancel);
        }
        drop(manager);
        server.join().unwrap();
        assert!(!p.path(&dir).unwrap().exists());
        if discard {
            assert!(!p.partial(&dir).exists());
            continue;
        }
        let n = fs::metadata(p.partial(&dir)).unwrap().len() as usize;
        assert!(n > 0 && n < data.len());
        let header = format!(
            "206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {n}-{}/{}",
            data.len() - n,
            data.len() - 1,
            data.len()
        );
        let (worker, _, server) = mock(vec![full(json), (header, data[n..].to_vec())]);
        assert!(matches!(
            worker.check(&dir, &worker.repository).unwrap(),
            State::Ready(_)
        ));
        assert!(server.join().unwrap()[1].contains(&format!("range: bytes={n}-")));
        assert!(verified(&p.path(&dir).unwrap(), &p));
    }
}

#[test]
fn ignored_range_restarts_and_bad_digest_is_discarded() {
    let (data, _, p) = fixture();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(p.partial(dir), &data[..500]).unwrap();
    let (worker, _, server) = mock(vec![full(data.clone()), full(data.clone())]);
    assert!(matches!(worker.download(dir, &p).unwrap(), State::Ready(_)));
    let requests = server.join().unwrap();
    assert!(requests[0].contains("range: bytes=500-"));
    assert!(!requests[1].contains("range:"));
    let mut corrupt = data;
    corrupt[10] = 0;
    fs::remove_file(p.path(dir).unwrap()).unwrap();
    let (worker, _, server) = mock(vec![full(corrupt)]);
    assert!(matches!(worker.download(dir, &p), Err(BAD_FILE)));
    server.join().unwrap();
    assert!(!p.partial(dir).exists() && !p.path(dir).unwrap().exists());
}

#[test]
fn only_resume_matching_stable_package() {
    let (_, json, mut p) = fixture();
    assert!(matches!(select(&json, "10.0.0"), Ok(State::Current)));
    let mut info: serde_json::Value = serde_json::from_slice(&json).unwrap();
    info["assets"][0]["digest"] = serde_json::Value::Null;
    assert!(select(info.to_string().as_bytes(), "1.0.0").is_err());
    info["prerelease"] = true.into();
    assert!(matches!(
        select(info.to_string().as_bytes(), "1.0.0"),
        Ok(State::Empty)
    ));
    let tmp = tempfile::tempdir().unwrap();
    p.sha256 = "0".repeat(64);
    fs::write(p.partial(tmp.path()), b"old").unwrap();
    let (worker, _, server) = mock(vec![full(json)]);
    assert!(matches!(
        worker.check(tmp.path(), &worker.repository),
        Ok(State::Available(_))
    ));
    server.join().unwrap();
}

#[test]
fn release_notes_skip_download_and_install_sections() {
    let (_, json, _) = fixture();
    let mut info: serde_json::Value = serde_json::from_slice(&json).unwrap();
    info["body"] = "## 下载\r\n| Windows | ZIP |\r\n## 本版更新\r\n- **测速** 提速\n- 新图标\n## 安装与升级\n其他".into();
    let State::Available(pkg) = select(info.to_string().as_bytes(), "1.0.0").unwrap() else {
        panic!()
    };
    assert_eq!(pkg.notes, "- 测速 提速\n- 新图标");
    assert_eq!(changelog("Fixes"), "Fixes");
    assert!(!changelog("").is_empty());
}

#[test]
fn speed_excludes_partial_and_drops_to_zero() {
    let at = Instant::now();
    let mut meter = Meter {
        at,
        baseline: 1_000_000,
        speed: None,
    };
    assert_eq!(meter.sample(at, 1_000_000), None);
    assert_eq!(
        meter.sample(at + Duration::from_secs(2), 1_004_000),
        Some(2000)
    );
    assert_eq!(
        meter.sample(at + Duration::from_secs(3), 1_004_000),
        Some(0)
    );
}

#[test]
fn check_prompts_once_and_details_can_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Manager::new(dir.path(), false);
    let (_, _, pkg) = fixture();
    let (tx, rx) = mpsc::channel();
    m.state = State::Checking;
    m.job = Some(Job {
        rx,
        cancel: Arc::default(),
        handle: thread::spawn(|| {}),
    });
    tx.send(State::Available(pkg.clone())).unwrap();
    assert!(m.tick(false) && m.prompt);
    m.command(Action::Dismiss);
    tx.send(State::Available(pkg)).unwrap();
    assert!(m.tick(false) && !m.prompt);
    m.command(Action::Details);
    assert!(m.prompt);
}

#[test]
fn github_requests_use_selected_local_proxy() {
    let (mut worker, _, server) = mock(vec![
        ("403 Forbidden".into(), vec![]),
        ("403 Forbidden".into(), vec![]),
    ]);
    worker.port = Some(
        worker
            .repository
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let (_, _, pkg) = fixture();
    assert!(worker.check(dir.path(), API).is_err());
    assert!(
        worker
            .download_from(dir.path(), &pkg, "https://github.com/test.zip")
            .is_err()
    );
    let requests = server.join().unwrap();
    assert!(requests[0].starts_with("connect api.github.com:443 "));
    assert!(requests[1].starts_with("connect github.com:443 "));
}
