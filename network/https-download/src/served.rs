use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::{Bounds, DownloadError, download, head_redirect, redirect_of, transfer};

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
    /// Sends the whole body without announcing its length, ending it by closing.
    Unsized(Vec<u8>),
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
        Reply::Unsized(body) => {
            stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").unwrap();
            let _ = stream.write_all(&body);
        }
    }
}

/// Larger than one read, so cancelling and cutting land part-way through.
fn body() -> Vec<u8> {
    (0..300 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

const FILE: &str = "ggml-fake.bin";

fn fetch(
    server: &Server,
    part: &Path,
    expected: Option<u64>,
    progress: &mut impl FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    let bounds = Bounds { expected, max: None, deadline: None };
    transfer(&format!("{}{FILE}", server.base), part, &bounds, progress, cancel, false)
}

fn bounded(
    server: &Server,
    part: &Path,
    max: Option<u64>,
    deadline: Option<Duration>,
) -> Result<(), DownloadError> {
    let bounds =
        Bounds { expected: None, max, deadline: deadline.map(|budget| Instant::now() + budget) };
    transfer(
        &format!("{}{FILE}", server.base),
        part,
        &bounds,
        &mut |_, _| {},
        &AtomicBool::new(false),
        false,
    )
}

fn whole(server: &Server, part: &Path, body: &[u8]) -> Result<(), DownloadError> {
    fetch(server, part, Some(body.len() as u64), &mut |_, _| {}, &AtomicBool::new(false))
}

#[test]
fn a_full_download_lands_in_a_private_part() {
    let body = body();
    let server = serve(vec![Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("ggml-fake.bin.part");
    let expected = body.len() as u64;
    let mut last = (0, 0);

    fetch(
        &server,
        &part,
        Some(expected),
        &mut |held, total| last = (held, total),
        &AtomicBool::new(false),
    )
    .unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    assert_eq!(last, (expected, expected));
    assert_eq!(fs::metadata(&part).unwrap().permissions().mode() & 0o777, 0o600);
    let request = &server.requests.lock().unwrap()[0];
    assert!(request.starts_with("get /ggml-fake.bin "), "{request}");
    assert!(request.contains("user-agent: kavverna/"), "{request}");
}

#[test]
fn an_unknown_size_is_read_to_the_end_and_learnt_from_the_server() {
    let body = body();
    let server = serve(vec![Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("release.part");
    let mut last = (0, 0);

    fetch(&server, &part, None, &mut |held, total| last = (held, total), &AtomicBool::new(false))
        .unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    assert_eq!(last, (body.len() as u64, body.len() as u64));
}

#[test]
fn a_dropped_connection_leaves_a_part_that_resumes_through_a_redirect() {
    let body = body();
    let half = body.len() / 2;
    let server =
        serve(vec![Reply::Cut(body.clone(), half), Reply::Redirect, Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("ggml-fake.bin.part");

    let first = whole(&server, &part, &body);
    assert!(
        matches!(first, Err(DownloadError::Network(_) | DownloadError::Interrupted)),
        "{first:?}"
    );
    let held = fs::metadata(&part).unwrap().len();
    assert!(held > 0 && held <= half as u64, "{held}");

    whole(&server, &part, &body).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    let requests = server.requests.lock().unwrap();
    let range = format!("range: bytes={held}-");
    assert!(requests[1].contains(&range), "{}", requests[1]);
    assert!(requests[2].starts_with("get /cdn/ggml-fake.bin "), "{}", requests[2]);
    assert!(requests[2].contains(&range), "the redirect lost the range: {}", requests[2]);
}

#[test]
fn cancelling_stops_and_keeps_the_part() {
    let body = body();
    let server = serve(vec![Reply::Stall(body.clone(), body.len() / 2)]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("ggml-fake.bin.part");
    let cancel = AtomicBool::new(false);

    let result = fetch(
        &server,
        &part,
        Some(body.len() as u64),
        &mut |_, _| cancel.store(true, Ordering::Relaxed),
        &cancel,
    );

    assert!(matches!(result, Err(DownloadError::Cancelled)), "{result:?}");
    assert!(fs::metadata(&part).unwrap().len() > 0);
}

fn holding(body: &[u8], held: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("ggml-fake.bin.part");
    fs::write(&part, &body[..held]).unwrap();
    (dir, part)
}

#[test]
fn a_server_ignoring_the_range_restarts_the_file_from_zero() {
    let body = body();
    let server = serve(vec![Reply::Whole(body.clone())]);
    let (_dir, part) = holding(&body, 1000);

    whole(&server, &part, &body).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    assert!(server.requests.lock().unwrap()[0].contains("range: bytes=1000-"));
}

#[test]
fn a_range_at_the_wrong_offset_drops_the_part_and_starts_over() {
    let body = body();
    let server = serve(vec![Reply::Misplaced(body.clone()), Reply::File(body.clone())]);
    let (_dir, part) = holding(&body, 1000);

    whole(&server, &part, &body).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    let requests = server.requests.lock().unwrap();
    assert!(requests[0].contains("range: bytes=1000-"), "{}", requests[0]);
    assert!(!requests[1].contains("range:"), "{}", requests[1]);
}

#[test]
fn a_complete_part_is_left_alone_without_a_request() {
    let body = body();
    let server = serve(vec![]);
    let (_dir, part) = holding(&body, body.len());

    whole(&server, &part, &body).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    assert!(server.requests.lock().unwrap().is_empty());
}

#[test]
fn a_part_longer_than_expected_is_fetched_again() {
    let body = body();
    let server = serve(vec![Reply::File(body.clone())]);
    let (_dir, part) = holding(&[body.as_slice(), b"extra"].concat(), body.len() + 5);

    whole(&server, &part, &body).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
    assert!(!server.requests.lock().unwrap()[0].contains("range:"));
}

#[test]
fn a_redirect_is_read_from_one_head_without_following_it() {
    let server = serve(vec![Reply::Redirect]);

    let location = redirect_of(&format!("{}{FILE}", server.base), false).unwrap();

    assert_eq!(location, "/cdn/ggml-fake.bin");
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("head /ggml-fake.bin "), "{}", requests[0]);
}

#[test]
fn an_answer_that_is_not_a_redirect_reports_its_status() {
    let server = serve(vec![Reply::File(body())]);

    let result = redirect_of(&format!("{}{FILE}", server.base), false);

    assert!(matches!(result, Err(DownloadError::Status(200))), "{result:?}");
}

fn plain_http_listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/{FILE}", listener.local_addr().unwrap());
    (listener, url)
}

#[test]
fn plain_http_is_refused_before_any_request() {
    let (listener, url) = plain_http_listener();
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("ggml-fake.bin.part");

    let download = download(&url, &part, None, None, None, |_, _| {}, &AtomicBool::new(false));
    let head = head_redirect(&url);

    assert!(matches!(download, Err(DownloadError::Insecure)), "{download:?}");
    assert!(matches!(head, Err(DownloadError::Insecure)), "{head:?}");
    assert!(listener.accept().is_err(), "a request reached the plain-http server");
    assert!(!part.exists());
}

#[test]
fn an_announced_length_past_the_limit_is_refused_before_reading() {
    let body = body();
    let server = serve(vec![Reply::File(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("release.part");

    let result = bounded(&server, &part, Some(4096), None);

    assert!(matches!(result, Err(DownloadError::TooLarge(4096))), "{result:?}");
    assert!(!part.exists());
}

#[test]
fn an_unannounced_stream_is_cut_at_the_limit_while_it_arrives() {
    let body = body();
    let server = serve(vec![Reply::Unsized(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("release.part");

    let result = bounded(&server, &part, Some(100 * 1024), None);

    assert!(matches!(result, Err(DownloadError::TooLarge(_))), "{result:?}");
    assert!(!part.exists());
}

#[test]
fn a_file_within_the_limit_arrives_whole() {
    let body = body();
    let server = serve(vec![Reply::Unsized(body.clone())]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("release.part");

    bounded(&server, &part, Some(body.len() as u64), None).unwrap();

    assert_eq!(fs::read(&part).unwrap(), body);
}

#[test]
fn a_stalled_transfer_stops_at_its_deadline_and_keeps_the_part() {
    let body = body();
    let server = serve(vec![Reply::Stall(body.clone(), body.len() / 2)]);
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("release.part");
    let started = Instant::now();

    let result = bounded(&server, &part, None, Some(Duration::from_secs(1)));

    assert!(matches!(result, Err(DownloadError::TimedOut)), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    assert!(fs::metadata(&part).unwrap().len() > 0);
}
