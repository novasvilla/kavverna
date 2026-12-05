use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use https_download::DownloadError;
use minisign_verify::{PublicKey, Signature};

use crate::{UpdateError, Version};

const PACKAGE: &str = "kavverna-x86_64.pkg.tar.zst";

/// Both packages verified on disk: the new one to install and the running one to go back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub version: Version,
    pub package: PathBuf,
    pub previous: PathBuf,
}

/// Keeps both packages under `<cache>/updates/<version>/`. The running version is staged too
/// because a rollback installs only a package verified here, never whatever pacman has cached.
/// `public_key` is minisign's base64 key, alone or as the whole `.pub` file.
pub fn stage(
    cache: &Path,
    base: &str,
    current: Version,
    latest: Version,
    public_key: &str,
    cancel: &AtomicBool,
) -> Result<Staged, UpdateError> {
    stage_with(cache, base, current, latest, public_key, &mut |url, part| {
        https_download::download(url, part, None, |_, _| {}, cancel)
    })
}

type Fetch<'a> = dyn FnMut(&str, &Path) -> Result<(), DownloadError> + 'a;

fn stage_with(
    cache: &Path,
    base: &str,
    current: Version,
    latest: Version,
    public_key: &str,
    fetch: &mut Fetch,
) -> Result<Staged, UpdateError> {
    let key = public_key_from(public_key)?;
    let updates = cache.join("updates");
    let package = stage_version(&updates, base, latest, &key, fetch)?;
    let previous = stage_version(&updates, base, current, &key, fetch)?;
    forget_others(&updates, &[current, latest]);
    Ok(Staged { version: latest, package, previous })
}

fn public_key_from(text: &str) -> Result<PublicKey, UpdateError> {
    let line = text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or_default();
    PublicKey::from_base64(line).map_err(|_| UpdateError::InvalidKey)
}

fn stage_version(
    updates: &Path,
    base: &str,
    version: Version,
    key: &PublicKey,
    fetch: &mut Fetch,
) -> Result<PathBuf, UpdateError> {
    let dir = updates.join(version.to_string());
    fs::create_dir_all(&dir)?;
    let package = dir.join(PACKAGE);
    let signature_file = dir.join(format!("{PACKAGE}.minisig"));

    if package.exists() {
        if let Ok(signature) = Signature::from_file(&signature_file)
            && signed_for(&signature, version).is_ok()
            && verifies(key, &signature, &package)?
        {
            return Ok(package);
        }
        remove_if_present(&package)?;
        remove_if_present(&signature_file)?;
    }

    let url = format!("{base}/releases/download/v{version}/{PACKAGE}");
    let signature = fetch_signature(&url, &signature_file, version, fetch)?;

    let part = dir.join(format!("{PACKAGE}.part"));
    // A part completed just before an interruption resumes at its own end and earns a 416.
    if !(part.exists() && verifies(key, &signature, &part)?) {
        match fetch(&url, &part) {
            Err(DownloadError::Status(416)) => {
                remove_if_present(&part)?;
                fetch(&url, &part)?;
            }
            other => other?,
        }
        if !verifies(key, &signature, &part)? {
            remove_if_present(&part)?;
            remove_if_present(&signature_file)?;
            return Err(UpdateError::BadSignature(version));
        }
    }
    fs::rename(&part, &package)?;
    Ok(package)
}

fn fetch_signature(
    package_url: &str,
    signature_file: &Path,
    version: Version,
    fetch: &mut Fetch,
) -> Result<Signature, UpdateError> {
    let part = signature_file.with_extension("minisig.part");
    // A signature is small; resuming a stale one could splice two of them together.
    remove_if_present(&part)?;
    match fetch(&format!("{package_url}.minisig"), &part) {
        Err(DownloadError::Status(404)) => return Err(UpdateError::Unsigned(version)),
        other => other?,
    }
    fs::rename(&part, signature_file)?;
    let checked = Signature::from_file(signature_file)
        .map_err(|_| UpdateError::BadSignature(version))
        .and_then(|signature| signed_for(&signature, version).map(|()| signature));
    if checked.is_err() {
        remove_if_present(signature_file)?;
    }
    checked
}

/// The signed trusted comment is exactly `kavverna <X.Y.Z> x86_64` (`minisign -S -t`), so an
/// older signed package served under a newer release's address is refused. Checked here before
/// the download and authenticated when the package itself verifies.
fn signed_for(signature: &Signature, version: Version) -> Result<(), UpdateError> {
    let comment = signature.trusted_comment();
    if comment == trusted_comment(version) {
        Ok(())
    } else {
        Err(UpdateError::SignedForAnotherRelease {
            expected: version,
            signed_for: comment.to_owned(),
        })
    }
}

fn trusted_comment(version: Version) -> String {
    format!("kavverna {version} x86_64")
}

/// A key or algorithm mismatch is as much a refusal as a bad signature.
fn verifies(key: &PublicKey, signature: &Signature, file: &Path) -> io::Result<bool> {
    let Ok(mut verifier) = key.verify_stream(signature) else {
        return Ok(false);
    };
    let mut file = File::open(file)?;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => verifier.update(&buffer[..read]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(verifier.finalize().is_ok())
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Only the running and the newest version are ever needed again.
fn forget_others(updates: &Path, keep: &[Version]) {
    let Ok(entries) = fs::read_dir(updates) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let kept = name.to_str().and_then(Version::parse).is_some_and(|v| keep.contains(&v));
        if !kept {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::KeyPair;
    use std::collections::HashMap;
    use std::io::Cursor;

    const BASE: &str = "https://github.com/novasvilla/kavverna";

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    struct Signer(KeyPair);

    impl Signer {
        fn new() -> Self {
            Self(KeyPair::generate_unencrypted_keypair().unwrap())
        }

        fn public_key(&self) -> String {
            self.0.pk.to_base64()
        }

        fn sign(&self, version: &str, bytes: &[u8]) -> Vec<u8> {
            self.sign_as(&trusted_comment(Version::parse(version).unwrap()), bytes)
        }

        fn sign_as(&self, comment: &str, bytes: &[u8]) -> Vec<u8> {
            minisign::sign(Some(&self.0.pk), &self.0.sk, Cursor::new(bytes), Some(comment), None)
                .unwrap()
                .into_string()
                .into_bytes()
        }
    }

    fn package_url(version: &str) -> String {
        format!("{BASE}/releases/download/v{version}/{PACKAGE}")
    }

    /// Serves a release's files from memory, the way the real fetch would leave them in `part`.
    #[derive(Default)]
    struct Releases {
        files: HashMap<String, Vec<u8>>,
        asked: Vec<String>,
    }

    impl Releases {
        fn publish(&mut self, version: &str, package: &[u8], signature: Vec<u8>) {
            self.files.insert(package_url(version), package.to_vec());
            self.files.insert(format!("{}.minisig", package_url(version)), signature);
        }

        fn fetch(&mut self, url: &str, part: &Path) -> Result<(), DownloadError> {
            self.asked.push(url.to_owned());
            let bytes = self.files.get(url).ok_or(DownloadError::Status(404))?;
            fs::write(part, bytes)?;
            Ok(())
        }

        fn stage(
            &mut self,
            cache: &Path,
            current: &str,
            latest: &str,
            key: &str,
        ) -> Result<Staged, UpdateError> {
            stage_with(cache, BASE, version(current), version(latest), key, &mut |url, part| {
                self.fetch(url, part)
            })
        }
    }

    fn signed_releases(signer: &Signer) -> Releases {
        let mut releases = Releases::default();
        releases.publish("0.6.0", b"old package", signer.sign("0.6.0", b"old package"));
        releases.publish("0.7.0", b"new package", signer.sign("0.7.0", b"new package"));
        releases
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn both_packages_are_staged_once_their_signatures_verify() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);

        let staged = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        let updates = cache.path().join("updates");
        assert_eq!(staged.version, version("0.7.0"));
        assert_eq!(staged.package, updates.join("0.7.0").join(PACKAGE));
        assert_eq!(staged.previous, updates.join("0.6.0").join(PACKAGE));
        assert_eq!(fs::read(&staged.package).unwrap(), b"new package");
        assert_eq!(fs::read(&staged.previous).unwrap(), b"old package");
        let expected = vec![PACKAGE.to_owned(), format!("{PACKAGE}.minisig")];
        assert_eq!(files_in(&updates.join("0.7.0")), expected);
        assert_eq!(files_in(&updates.join("0.6.0")), expected);
    }

    #[test]
    fn a_package_with_one_byte_changed_is_refused_and_deleted() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.publish("0.7.0", b"new packagf", signer.sign("0.7.0", b"new package"));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(result, Err(UpdateError::BadSignature(v)) if v == version("0.7.0")));
        assert!(files_in(&cache.path().join("updates/0.7.0")).is_empty());
    }

    #[test]
    fn a_signature_from_another_key_is_refused() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.publish("0.7.0", b"new package", Signer::new().sign("0.7.0", b"new package"));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(result, Err(UpdateError::BadSignature(_))));
        assert!(files_in(&cache.path().join("updates/0.7.0")).is_empty());
    }

    #[test]
    fn the_running_version_must_verify_too_or_nothing_is_staged() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.publish("0.6.0", b"old package", Signer::new().sign("0.6.0", b"old package"));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(result, Err(UpdateError::BadSignature(v)) if v == version("0.6.0")));
    }

    #[test]
    fn an_unsigned_release_is_refused_before_its_package_is_downloaded() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.files.remove(&format!("{}.minisig", package_url("0.7.0")));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(result, Err(UpdateError::Unsigned(_))));
        assert!(!releases.asked.contains(&package_url("0.7.0")));
    }

    #[test]
    fn a_staged_package_that_still_verifies_is_not_downloaded_again() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();
        releases.asked.clear();

        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        assert!(releases.asked.is_empty(), "{:?}", releases.asked);
    }

    #[test]
    fn a_staged_package_changed_on_disk_is_downloaded_again() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        let staged = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();
        fs::write(&staged.package, b"tampered").unwrap();

        let staged = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        assert_eq!(fs::read(&staged.package).unwrap(), b"new package");
    }

    #[test]
    fn a_part_finished_before_an_interruption_is_kept_without_downloading() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        let dir = cache.path().join("updates/0.7.0");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{PACKAGE}.part")), b"new package").unwrap();

        let staged = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        assert!(!releases.asked.contains(&package_url("0.7.0")));
        assert_eq!(fs::read(&staged.package).unwrap(), b"new package");
    }

    #[test]
    fn a_resume_refused_with_416_starts_over() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        let dir = cache.path().join("updates/0.7.0");
        fs::create_dir_all(&dir).unwrap();
        let part = dir.join(format!("{PACKAGE}.part"));
        fs::write(&part, b"garbage of the same size").unwrap();

        let mut refused = false;
        let staged = stage_with(
            cache.path(),
            BASE,
            version("0.6.0"),
            version("0.7.0"),
            &signer.public_key(),
            &mut |url, part| {
                if url == package_url("0.7.0") && part.exists() {
                    refused = true;
                    return Err(DownloadError::Status(416));
                }
                releases.fetch(url, part)
            },
        )
        .unwrap();

        assert!(refused);
        assert_eq!(fs::read(&staged.package).unwrap(), b"new package");
    }

    #[test]
    fn versions_no_longer_needed_are_forgotten() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        fs::create_dir_all(cache.path().join("updates/0.5.0")).unwrap();
        fs::write(cache.path().join("updates/0.5.0").join(PACKAGE), b"older").unwrap();

        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        assert_eq!(files_in(&cache.path().join("updates")), ["0.6.0", "0.7.0"]);
    }

    #[test]
    fn the_key_may_come_as_the_whole_pub_file() {
        let signer = Signer::new();
        let file = signer.0.pk.to_box().unwrap().into_string();
        assert!(file.lines().count() >= 2, "{file}");
        assert!(public_key_from(&file).is_ok());
        assert!(public_key_from(&signer.public_key()).is_ok());
        assert!(matches!(public_key_from("not a key"), Err(UpdateError::InvalidKey)));
        assert!(matches!(public_key_from(""), Err(UpdateError::InvalidKey)));
    }

    #[test]
    fn the_real_stage_reuses_what_is_staged_without_a_request() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        // Nothing listens on the discard port, so any request would fail the stage.
        let staged = stage(
            cache.path(),
            "https://127.0.0.1:9",
            version("0.6.0"),
            version("0.7.0"),
            &signer.public_key(),
            &AtomicBool::new(false),
        )
        .unwrap();

        assert_eq!(fs::read(&staged.package).unwrap(), b"new package");
    }

    #[test]
    fn an_older_package_signed_for_its_own_version_is_refused_under_a_newer_address() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.publish("0.7.0", b"old package", signer.sign("0.6.0", b"old package"));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(
            result,
            Err(UpdateError::SignedForAnotherRelease { expected, ref signed_for })
                if expected == version("0.7.0") && signed_for == "kavverna 0.6.0 x86_64"
        ));
        assert!(!releases.asked.contains(&package_url("0.7.0")));
        assert!(files_in(&cache.path().join("updates/0.7.0")).is_empty());
    }

    #[test]
    fn a_trusted_comment_that_is_not_exactly_the_release_is_refused() {
        let signer = Signer::new();
        for comment in ["kavverna 0.7.0", "kavverna 0.7.0 x86_64 ", "timestamp:1700000000", ""] {
            let cache = tempfile::tempdir().unwrap();
            let mut releases = signed_releases(&signer);
            releases.publish("0.7.0", b"new package", signer.sign_as(comment, b"new package"));

            let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

            assert!(
                matches!(result, Err(UpdateError::SignedForAnotherRelease { .. })),
                "{comment:?}"
            );
        }
    }

    #[test]
    fn the_previous_package_must_be_signed_for_the_running_version() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.publish("0.6.0", b"old package", signer.sign("0.5.0", b"old package"));

        let result = releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key());

        assert!(matches!(
            result,
            Err(UpdateError::SignedForAnotherRelease { expected, .. }) if expected == version("0.6.0")
        ));
    }

    #[test]
    fn a_staged_package_whose_signature_names_another_release_is_not_reused() {
        let cache = tempfile::tempdir().unwrap();
        let signer = Signer::new();
        let mut releases = signed_releases(&signer);
        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();
        let signature = cache.path().join("updates/0.7.0").join(format!("{PACKAGE}.minisig"));
        fs::write(&signature, signer.sign_as("kavverna 0.6.0 x86_64", b"new package")).unwrap();
        releases.asked.clear();

        releases.stage(cache.path(), "0.6.0", "0.7.0", &signer.public_key()).unwrap();

        assert!(releases.asked.contains(&package_url("0.7.0")));
    }
}
