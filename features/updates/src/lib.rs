//! Finds Kavverna's latest release, stages it with the running version as a fallback, and
//! remembers the versions that failed to start.

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use https_download::DownloadError;
use serde::{Deserialize, Serialize};

pub mod release;
pub mod staging;
pub mod watch;

pub use staging::Staged;
pub use watch::{Outcome, Watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Takes `v0.7.1` or `0.7.1` and nothing looser: no prerelease, no build metadata.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| {
            // `u64::from_str` would also take `+1`.
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        });
        let version = Self { major: parts.next()??, minor: parts.next()??, patch: parts.next()?? };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl TryFrom<String> for Version {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or_else(|| format!("not a version: {text}"))
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Download(#[from] DownloadError),
    #[error("the latest release points somewhere unexpected: {0}")]
    UnexpectedRelease(String),
    #[error("version {latest} is not newer than the running {current}")]
    NotNewer { current: Version, latest: Version },
    #[error("version {0} has no signature")]
    Unsigned(Version),
    #[error("the signature of version {0} does not match")]
    BadSignature(Version),
    #[error("the signature at version {expected} is for another release: {signed_for}")]
    SignedForAnotherRelease { expected: Version, signed_for: String },
    #[error("the built-in public key is not a minisign key")]
    InvalidKey,
    #[error("the update record is unreadable: {0}")]
    Record(String),
    #[error("could not write the update: {0}")]
    Disk(#[from] io::Error),
}

const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// A last check in the future means the clock went back; waiting for it to catch up could
/// silence updates for days.
pub fn due(last_check: Option<SystemTime>, now: SystemTime, enabled: bool) -> bool {
    enabled
        && last_check
            .is_none_or(|last| now.duration_since(last).map_or(true, |age| age >= CHECK_INTERVAL))
}

/// The versions that failed to start, and when a release was last looked for. One file holds
/// both so that neither save overwrites the other.
#[derive(Debug)]
pub struct UpdateRecord {
    path: PathBuf,
    contents: RecordFile,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RecordFile {
    #[serde(default)]
    bad_versions: BTreeSet<Version>,
    #[serde(default)]
    last_check_unix: Option<u64>,
}

impl UpdateRecord {
    /// A missing file is an empty record. An unreadable one is an error: treating it as empty
    /// would offer a version that already failed.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, UpdateError> {
        let path = path.into();
        let contents = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<RecordFile>(&bytes)
                .map_err(|error| UpdateError::Record(error.to_string()))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => RecordFile::default(),
            Err(error) => return Err(error.into()),
        };
        if contents.last_check_unix.is_some_and(|secs| time_of(secs).is_none()) {
            return Err(UpdateError::Record("the last check time is out of range".into()));
        }
        Ok(Self { path, contents })
    }

    pub fn is_bad(&self, version: Version) -> bool {
        self.contents.bad_versions.contains(&version)
    }

    /// Saved before it returns, since the caller replaces the process straight after.
    pub fn mark_bad(&mut self, version: Version) -> io::Result<()> {
        self.contents.bad_versions.insert(version);
        self.save()
    }

    pub fn last_check(&self) -> Option<SystemTime> {
        self.contents.last_check_unix.and_then(time_of)
    }

    pub fn mark_checked(&mut self, at: SystemTime) -> io::Result<()> {
        self.contents.last_check_unix =
            Some(at.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()));
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.contents).map_err(io::Error::other)?;
        write_private(&self.path, &bytes)
    }
}

fn time_of(unix_secs: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(unix_secs))
}

/// Through a temporary file in the same directory, so an interrupted save keeps the old record.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::other("record path has no directory"))?;
    fs::create_dir_all(parent)?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    let staging = path.with_extension("json.tmp");
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            // A link planted at the temporary name would otherwise redirect the write.
            .custom_flags(libc::O_NOFOLLOW)
            .open(&staging)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&staging, path)?;
    // The rename itself is durable only once the directory is.
    File::open(parent)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_parse_with_or_without_the_tag_prefix() {
        assert_eq!(version("v0.7.1"), Version { major: 0, minor: 7, patch: 1 });
        assert_eq!(version("12.0.30"), Version { major: 12, minor: 0, patch: 30 });
    }

    #[test]
    fn anything_but_three_plain_numbers_is_refused() {
        for text in [
            "",
            "v",
            "0.7",
            "0.7.1.2",
            "v0.7.1-rc1",
            "0.7.1+build",
            "0.+7.1",
            "0.7.",
            "0..1",
            "vv0.7.1",
            " 0.7.1",
            "0.7.1 ",
            "a.b.c",
        ] {
            assert_eq!(Version::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn versions_order_by_number_not_by_text() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version("0.7.2") > version("0.7.1"));
        assert_eq!(version("v0.7.1"), version("0.7.1"));
    }

    #[test]
    fn a_check_is_due_once_a_day_and_never_when_off() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let hours = |h: u64| Duration::from_secs(h * 3600);
        let table = [
            (None, true, true),
            (None, false, false),
            (Some(now - hours(1)), true, false),
            (Some(now - hours(23)), true, false),
            (Some(now - hours(24)), true, true),
            (Some(now - hours(48)), true, true),
            (Some(now - hours(48)), false, false),
            (Some(now), true, false),
            (Some(now + hours(5)), true, true),
        ];
        for (last_check, enabled, expected) in table {
            assert_eq!(due(last_check, now, enabled), expected, "{last_check:?} {enabled}");
        }
    }

    #[test]
    fn the_record_survives_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kavverna/updates.json");
        let checked = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

        let mut record = UpdateRecord::load(&path).unwrap();
        assert!(!record.is_bad(version("0.7.1")));
        assert_eq!(record.last_check(), None);
        record.mark_bad(version("0.7.1")).unwrap();
        record.mark_checked(checked).unwrap();

        let record = UpdateRecord::load(&path).unwrap();
        assert!(record.is_bad(version("0.7.1")));
        assert!(!record.is_bad(version("0.7.2")));
        assert_eq!(record.last_check(), Some(checked));
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"0.7.1\""), "{text}");
    }

    #[test]
    fn an_unreadable_record_is_an_error_rather_than_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("updates.json");
        fs::write(&path, "{ not json").unwrap();
        assert!(matches!(UpdateRecord::load(&path), Err(UpdateError::Record(_))));
    }

    #[test]
    fn a_last_check_out_of_range_is_an_error_rather_than_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("updates.json");
        fs::write(&path, format!("{{\"last_check_unix\": {}}}", u64::MAX)).unwrap();
        assert!(matches!(UpdateRecord::load(&path), Err(UpdateError::Record(_))));
    }

    #[test]
    fn a_link_at_the_temporary_name_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("updates.json");
        let target = dir.path().join("elsewhere");
        fs::write(&target, "untouched").unwrap();
        std::os::unix::fs::symlink(&target, path.with_extension("json.tmp")).unwrap();

        let mut record = UpdateRecord::load(&path).unwrap();
        assert!(record.mark_bad(Version::parse("0.7.1").unwrap()).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");
    }
}
