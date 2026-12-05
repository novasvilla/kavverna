use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("download failed: {0}")]
    Network(String),
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the download ended early; it resumes from where it stopped")]
    Interrupted,
    #[error("the source is not https")]
    Insecure,
    #[error("the download was cancelled")]
    Cancelled,
    #[error("the download is larger than {0} bytes")]
    TooLarge(u64),
    #[error("the download took too long")]
    TimedOut,
    #[error("could not write the download: {0}")]
    Disk(#[from] io::Error),
}

impl From<ureq::Error> for DownloadError {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Status(code),
            ureq::Error::RequireHttpsOnly(_) => Self::Insecure,
            other => Self::Network(other.to_string()),
        }
    }
}

const CHUNK: usize = 64 * 1024;

/// Fetches `url` into `part`, resuming what it already holds. With `expected_bytes` the transfer
/// stops there, and a part already that long is left alone without a request. A file past
/// `max_bytes` is refused and its part deleted; past `deadline` the transfer stops and keeps its
/// part. `progress` gets bytes held and bytes expected, 0 when neither the caller nor the server
/// knows. Only https is followed, redirects included. Checking what arrived is the caller's job.
pub fn download(
    url: &str,
    part: &Path,
    expected_bytes: Option<u64>,
    max_bytes: Option<u64>,
    deadline: Option<Duration>,
    mut progress: impl FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), DownloadError> {
    let bounds = Bounds {
        expected: expected_bytes,
        max: max_bytes,
        deadline: deadline.map(|budget| Instant::now() + budget),
    };
    transfer(url, part, &bounds, &mut progress, cancel, true)
}

struct Bounds {
    expected: Option<u64>,
    max: Option<u64>,
    deadline: Option<Instant>,
}

impl Bounds {
    fn overdue(&self) -> bool {
        self.deadline.is_some_and(|deadline| Instant::now() >= deadline)
    }

    fn exceeded_by(&self, bytes: u64) -> Option<u64> {
        self.max.filter(|&max| bytes > max)
    }
}

/// Sends one HEAD to `url` without following a redirect and returns where it points.
/// Anything but a redirect is answered with its status.
pub fn head_redirect(url: &str) -> Result<String, DownloadError> {
    redirect_of(url, true)
}

fn agent(https_only: bool, max_redirects: u32) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(https_only)
        .max_redirects(max_redirects)
        .user_agent(format!("Kavverna/{}", env!("CARGO_PKG_VERSION")))
        .timeout_resolve(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // Only per-read: a total budget would cut off a multi-gigabyte download on a slow link.
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// `https_only` is off only for the plain-HTTP server the tests run.
fn redirect_of(url: &str, https_only: bool) -> Result<String, DownloadError> {
    let response = agent(https_only, 0).head(url).call()?;
    let status = response.status();
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .filter(|_| status.is_redirection())
        .ok_or(DownloadError::Status(status.as_u16()))?;
    if https_only && !location.starts_with("https://") {
        return Err(DownloadError::Insecure);
    }
    Ok(location.to_owned())
}

/// `https_only` is off only for the plain-HTTP server the tests run.
fn transfer(
    url: &str,
    part: &Path,
    bounds: &Bounds,
    progress: &mut impl FnMut(u64, u64),
    cancel: &AtomicBool,
    https_only: bool,
) -> Result<(), DownloadError> {
    let expected = bounds.expected;
    let mut held = fs::metadata(part).map_or(0, |meta| meta.len());
    if expected.is_some_and(|expected| held > expected) || bounds.exceeded_by(held).is_some() {
        fs::remove_file(part)?;
        held = 0;
    }
    // A range starting at the end of the file would only earn a 416.
    if expected.is_some_and(|expected| held == expected) {
        return Ok(());
    }
    held = fetch(url, part, bounds, held, progress, cancel, https_only)?;
    if expected.is_some_and(|expected| held < expected) {
        return Err(DownloadError::Interrupted);
    }
    Ok(())
}

fn fetch(
    url: &str,
    part: &Path,
    bounds: &Bounds,
    mut held: u64,
    progress: &mut impl FnMut(u64, u64),
    cancel: &AtomicBool,
    https_only: bool,
) -> Result<u64, DownloadError> {
    let expected = bounds.expected;
    let mut request = agent(https_only, 10).get(url);
    if held > 0 {
        request = request.header("Range", format!("bytes={held}-"));
    }
    if let Some(deadline) = bounds.deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(DownloadError::TimedOut);
        }
        request = request.config().timeout_global(Some(remaining)).build();
    }
    let mut response = request
        .call()
        .map_err(|error| if bounds.overdue() { DownloadError::TimedOut } else { error.into() })?;
    let resumed = match response.status().as_u16() {
        206 if held > 0 && resumes_at(&response, held) => true,
        // Keeping the part would meet the same mismatch on every retry.
        206 if held > 0 => {
            drop(response);
            fs::remove_file(part)?;
            return fetch(url, part, bounds, 0, progress, cancel, https_only);
        }
        200 => false,
        code => return Err(DownloadError::Status(code)),
    };
    let mut file =
        OpenOptions::new().create(true).write(true).truncate(!resumed).mode(0o600).open(part)?;
    if resumed {
        file.seek(SeekFrom::End(0))?;
    } else {
        held = 0;
    }
    let announced = response.body().content_length().map(|length| held + length);
    if let Some(max) = announced.and_then(|announced| bounds.exceeded_by(announced)) {
        drop(file);
        fs::remove_file(part)?;
        return Err(DownloadError::TooLarge(max));
    }
    let total = expected.unwrap_or(announced.unwrap_or(0));

    let mut body = response.body_mut().as_reader();
    let mut buffer = vec![0; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            file.sync_all()?;
            return Err(DownloadError::Cancelled);
        }
        if bounds.overdue() {
            file.sync_all()?;
            return Err(DownloadError::TimedOut);
        }
        let wanted = expected.map_or(CHUNK, |expected| CHUNK.min((expected - held) as usize));
        if wanted == 0 {
            break;
        }
        let read = match body.read(&mut buffer[..wanted]) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                file.sync_all()?;
                if bounds.overdue() {
                    return Err(DownloadError::TimedOut);
                }
                return Err(DownloadError::Network(e.to_string()));
            }
        };
        // Enforced before the write, so an endless stream never reaches the disk.
        if let Some(max) = bounds.exceeded_by(held + read as u64) {
            drop(file);
            fs::remove_file(part)?;
            return Err(DownloadError::TooLarge(max));
        }
        file.write_all(&buffer[..read])?;
        held += read as u64;
        progress(held, total);
    }
    file.sync_all()?;
    Ok(held)
}

/// A 206 whose range starts anywhere else would splice the wrong bytes onto the part.
fn resumes_at(response: &ureq::http::Response<ureq::Body>, held: u64) -> bool {
    response
        .headers()
        .get("content-range")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|range| range.starts_with(&format!("bytes {held}-")))
}

#[cfg(test)]
mod served;
