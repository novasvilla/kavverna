use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::{DownloadError, Model, ModelStore, transfer};

/// What the fake server does with one connection.
enum Reply {
    /// Honours a `Range` header like a real file host, otherwise sends the whole body.
    File(Vec<u8>),
    /// Promises the whole body, sends only the first bytes and hangs up.
    Cut(Vec<u8>, usize),
    /// Sends the first bytes and then holds the connection open without sending more.
    Stall(Vec<u8>, usize),
    /// Ignores `Range` and always sends the whole body with a 200.
    Whole(Vec<u8>),
    /// Answers a `Range` with a 206 that starts at the wrong offset.
    Misplaced(Vec<u8>),
    /// Sends the client elsewhere, as Hugging Face does to its CDN.
    Redirect,
}

struct Server {
    base: String,
    requests: Arc<Mutex<Vec<String>>>,
}

fn serve(replies: Vec<Reply>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for reply in replies {
            let (stream, _) = listener.accept().unwrap();
            let request = read_request(&stream);
            seen.lock().unwrap().push(request.clone());
            answer(stream, &request, reply);
        }
    });
    Server { base, requests }
}

fn read_request(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line == "\r\n" || line.is_empty() {
            return request;
        }
        request.push_str(&line.to_ascii_lowercase());
    }
}

fn answer(mut stream: TcpStream, request: &str, reply: Reply) {
    match reply {
        Reply::File(body) => {
            let from = request
                .lines()
                .find_map(|line| line.strip_prefix("range: bytes="))
                .map(|range| range.trim().trim_end_matches('-').parse::<usize>().unwrap());
            let head = match from {
                Some(from) => format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\n",
                    body.len() - 1,
                    body.len(),
                    body.len() - from
                ),
                None => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n", body.len()),
            };
            stream.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes()).unwrap();
            let _ = stream.write_all(&body[from.unwrap_or(0)..]);
        }
        Reply::Cut(body, sent) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body[..sent]).unwrap();
        }
        Reply::Stall(body, sent) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body[..sent]).unwrap();
            thread::sleep(Duration::from_secs(5));
        }
        Reply::Whole(body) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            let _ = stream.write_all(&body);
        }
        Reply::Misplaced(body) => {
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 1-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len() - 1,
                body.len(),
                body.len() - 1
            );
            stream.write_all(head.as_bytes()).unwrap();
            let _ = stream.write_all(&body[1..]);
        }
        Reply::Redirect => {
            let file = request.split_whitespace().nth(1).unwrap().trim_start_matches('/');
            let head = format!(
                "HTTP/1.1 302 Found\r\nLocation: /cdn/{file}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).unwrap();
        }
    }
}

/// Larger than one read, so cancelling and cutting land part-way through.
fn body() -> Vec<u8> {
    (0..300 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

fn model_of(bytes: &[u8]) -> &'static Model {
    let sha256: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    Box::leak(Box::new(Model {
        id: "fake",
        file: "ggml-fake.bin",
        bytes: bytes.len() as u64,
        sha256: Box::leak(sha256.into_boxed_str()),
        multilingual: true,
    }))
}

#[test]
fn a_full_download_is_verified_and_moved_into_place() {
    let body = body();
    let model = model_of(&body);
    let server = serve(vec![Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().join("models"));
    let mut last = (0, 0);

    transfer(
        &store,
        model,
        &server.base,
        |held, total| last = (held, total),
        &AtomicBool::new(false),
        false,
    )
    .unwrap();

    assert_eq!(fs::read(store.path(model)).unwrap(), body);
    assert!(!store.part(model).exists());
    assert_eq!(last, (model.bytes, model.bytes));
    let request = &server.requests.lock().unwrap()[0];
    assert!(request.starts_with("get /ggml-fake.bin "), "{request}");
    assert!(request.contains("user-agent: kavverna/"), "{request}");
    let mode = fs::metadata(store.root()).unwrap().permissions();
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777, 0o700);
}

#[test]
fn a_dropped_connection_leaves_a_part_that_resumes_through_a_redirect() {
    let body = body();
    let model = model_of(&body);
    let half = body.len() / 2;
    let server =
        serve(vec![Reply::Cut(body.clone(), half), Reply::Redirect, Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    let cancel = AtomicBool::new(false);

    let first = transfer(&store, model, &server.base, |_, _| {}, &cancel, false);
    assert!(
        matches!(first, Err(DownloadError::Network(_) | DownloadError::Interrupted)),
        "{first:?}"
    );
    let held = fs::metadata(store.part(model)).unwrap().len();
    assert!(held > 0 && held <= half as u64, "{held}");
    assert!(!store.path(model).exists());

    transfer(&store, model, &server.base, |_, _| {}, &cancel, false).unwrap();

    assert_eq!(fs::read(store.path(model)).unwrap(), body);
    let requests = server.requests.lock().unwrap();
    let range = format!("range: bytes={held}-");
    assert!(requests[1].contains(&range), "{}", requests[1]);
    assert!(requests[2].starts_with("get /cdn/ggml-fake.bin "), "{}", requests[2]);
    assert!(requests[2].contains(&range), "the redirect lost the range: {}", requests[2]);
}

#[test]
fn wrong_bytes_fail_the_checksum_and_leave_nothing() {
    let model = model_of(&body());
    let mut wrong = body();
    wrong[1000] ^= 0xff;
    let server = serve(vec![Reply::File(wrong)]);
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());

    let result = transfer(&store, model, &server.base, |_, _| {}, &AtomicBool::new(false), false);

    assert!(matches!(result, Err(DownloadError::Checksum)), "{result:?}");
    assert!(!store.path(model).exists());
    assert!(!store.part(model).exists());
}

#[test]
fn cancelling_stops_and_keeps_the_part() {
    let body = body();
    let model = model_of(&body);
    let server = serve(vec![Reply::Stall(body.clone(), body.len() / 2)]);
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    let cancel = AtomicBool::new(false);

    let result = transfer(
        &store,
        model,
        &server.base,
        |_, _| cancel.store(true, Ordering::Relaxed),
        &cancel,
        false,
    );

    assert!(matches!(result, Err(DownloadError::Cancelled)), "{result:?}");
    assert!(fs::metadata(store.part(model)).unwrap().len() > 0);
    assert!(!store.path(model).exists());
}

fn store_holding_a_part(body: &[u8], held: usize) -> (tempfile::TempDir, ModelStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::at(dir.path().to_path_buf());
    fs::write(dir.path().join("ggml-fake.bin.part"), &body[..held]).unwrap();
    (dir, store)
}

#[test]
fn a_server_ignoring_the_range_restarts_the_file_from_zero() {
    let body = body();
    let model = model_of(&body);
    let server = serve(vec![Reply::Whole(body.clone())]);
    let (_dir, store) = store_holding_a_part(&body, 1000);

    transfer(&store, model, &server.base, |_, _| {}, &AtomicBool::new(false), false).unwrap();

    assert_eq!(fs::read(store.path(model)).unwrap(), body);
    assert!(server.requests.lock().unwrap()[0].contains("range: bytes=1000-"));
}

#[test]
fn a_range_at_the_wrong_offset_drops_the_part_and_starts_over() {
    let body = body();
    let model = model_of(&body);
    let server = serve(vec![Reply::Misplaced(body.clone()), Reply::File(body.clone())]);
    let (_dir, store) = store_holding_a_part(&body, 1000);

    transfer(&store, model, &server.base, |_, _| {}, &AtomicBool::new(false), false).unwrap();

    assert_eq!(fs::read(store.path(model)).unwrap(), body);
    let requests = server.requests.lock().unwrap();
    assert!(requests[0].contains("range: bytes=1000-"), "{}", requests[0]);
    assert!(!requests[1].contains("range:"), "{}", requests[1]);
}
