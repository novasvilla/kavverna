//! `kavverna-shell --apply-update <package> <signature> <version> <previous package>
//! <previous signature> <previous version>`, run as root through pkexec by the version running.
//!
//! The staged files belong to the user, who could swap one between the check and pacman, and
//! pacman's LocalFileSigLevel here is Optional, so it would not notice. Root therefore copies
//! them into a directory only root can write, verifies the copies with the key built into this
//! binary, keeps the previous package where only root can reach it, and installs the new copy.
//! Going back is plain pacman on that kept package, so a new binary that cannot even start is
//! no obstacle. Nothing here touches Qt, the bus or the settings.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use updates::Version;
use updates::staging::{self, MAX_PACKAGE_BYTES, MAX_SIGNATURE_BYTES};

pub const FLAG: &str = "--apply-update";
pub const PUBLIC_KEY: &str = include_str!("../../../packaging/kavverna.pub");
pub const WORK_ROOT: &str = "/var/cache";
pub const PACMAN_LOCAL: &str = "/var/lib/pacman/local";
const PACMAN: &str = "/usr/bin/pacman";
const PACKAGE_NAME: &str = "kavverna-x86_64.pkg.tar.zst";
const ARGUMENTS: &str =
    "<package> <signature> <version> <previous package> <previous signature> <previous version>";

/// The exit code is the whole answer the unprivileged side gets. None of these is 126 or 127,
/// which pkexec keeps for a dismissed prompt and a refused authorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Installed = 0,
    Usage = 2,
    NotRoot = 3,
    Unverified = 4,
    PacmanFailed = 5,
    Disk = 6,
    /// Not newer than the version pacman has installed, or that version is not the one the
    /// running process says it is.
    Mismatch = 7,
}

impl Applied {
    pub fn from_code(code: i32) -> Option<Self> {
        [
            Self::Installed,
            Self::Usage,
            Self::NotRoot,
            Self::Unverified,
            Self::PacmanFailed,
            Self::Disk,
            Self::Mismatch,
        ]
        .into_iter()
        .find(|applied| *applied as i32 == code)
    }
}

/// `None` unless the arguments ask for this path, so `main` can answer before anything starts.
pub fn from_arguments(arguments: &[String]) -> Option<Applied> {
    (arguments.get(1).map(String::as_str) == Some(FLAG)).then(|| {
        // SAFETY: geteuid has no preconditions and cannot fail.
        let euid = unsafe { libc::geteuid() };
        let roots = Roots { work: Path::new(WORK_ROOT), pacman_local: Path::new(PACMAN_LOCAL) };
        apply(&arguments[2..], euid, roots, PUBLIC_KEY, &mut |package| {
            Command::new(PACMAN).args(["-U", "--noconfirm"]).arg(package).status()
        })
    })
}

/// The system directories, as parameters so tests can stand in for them.
#[derive(Clone, Copy)]
pub struct Roots<'a> {
    pub work: &'a Path,
    pub pacman_local: &'a Path,
}

pub fn apply(
    arguments: &[String],
    euid: u32,
    roots: Roots,
    public_key: &str,
    pacman: &mut dyn FnMut(&Path) -> io::Result<std::process::ExitStatus>,
) -> Applied {
    let [package, signature, version, previous, previous_signature, previous_version] = arguments
    else {
        eprintln!("usage: kavverna-shell {FLAG} {ARGUMENTS}");
        return Applied::Usage;
    };
    let (Some(version), Some(previous_version)) =
        (Version::parse(version), Version::parse(previous_version))
    else {
        eprintln!("not a version: {version} or {previous_version}");
        return Applied::Usage;
    };
    if euid != 0 {
        eprintln!("{FLAG} installs a package and runs only as root, through pkexec");
        return Applied::NotRoot;
    }
    let installed = installed_version_in(roots.pacman_local);
    if version <= previous_version || installed != Some(previous_version) {
        eprintln!(
            "refused: {version} over {previous_version}, while pacman has {}",
            installed.map_or_else(|| "no kavverna package".to_owned(), |v| v.to_string())
        );
        return Applied::Mismatch;
    }
    let work_root = roots.work;
    let work = match Work::create(work_root) {
        Ok(work) => work,
        Err(err) => {
            eprintln!("no private directory under {}: {err}", work_root.display());
            return Applied::Disk;
        }
    };
    let new = work.0.join(PACKAGE_NAME);
    let old = work.0.join(format!("previous-{PACKAGE_NAME}"));
    let copied = [(package, signature, &new), (previous, previous_signature, &old)]
        .into_iter()
        .try_for_each(|(package, signature, copy)| {
            copy_capped(Path::new(package), copy, MAX_PACKAGE_BYTES).and_then(|()| {
                copy_capped(Path::new(signature), &staging::signature_of(copy), MAX_SIGNATURE_BYTES)
            })
        });
    if let Err(err) = copied {
        eprintln!("could not copy the update: {err}");
        return Applied::Disk;
    }
    // Without a package to go back to there is no update: a release that fails to start would
    // leave nothing to roll back with.
    for (copy, version) in [(&new, version), (&old, previous_version)] {
        if let Err(err) = staging::verify(copy, &staging::signature_of(copy), version, public_key) {
            eprintln!("refused: {err}");
            return Applied::Unverified;
        }
    }
    if let Err(err) = keep_for_rollback(&old, work_root, previous_version) {
        eprintln!("could not keep the package to go back to: {err}");
        return Applied::Disk;
    }
    match pacman(&new) {
        Ok(status) if status.success() => Applied::Installed,
        Ok(status) => {
            eprintln!("pacman failed: {status}");
            Applied::PacmanFailed
        }
        Err(err) => {
            eprintln!("pacman could not run: {err}");
            Applied::PacmanFailed
        }
    }
}

/// The version pacman's local database records for exactly the package `kavverna`, read from
/// its `desc` rather than guessed from a directory name another package could share a prefix
/// with. An epoch and the package release are dropped.
pub fn installed_version_in(pacman_local: &Path) -> Option<Version> {
    fs::read_dir(pacman_local).ok()?.flatten().find_map(|entry| {
        if !entry.file_name().to_string_lossy().starts_with("kavverna-") {
            return None;
        }
        let desc = fs::read_to_string(entry.path().join("desc")).ok()?;
        if field(&desc, "%NAME%")? != "kavverna" {
            return None;
        }
        let full = field(&desc, "%VERSION%")?;
        let without_epoch = full.rsplit_once(':').map_or(full, |(_, rest)| rest);
        Version::parse(without_epoch.rsplit_once('-')?.0)
    })
}

fn field<'a>(desc: &'a str, name: &str) -> Option<&'a str> {
    let mut lines = desc.lines();
    lines.by_ref().find(|line| *line == name)?;
    lines.next()
}

/// Where the verified package of the version being replaced waits, root-owned, so going back
/// needs nothing from the new binary and nothing a same-user process could swap.
pub fn rollback_package(work_root: &Path, version: Version) -> PathBuf {
    work_root.join("kavverna/rollback").join(format!("rollback-{version}.pkg.tar.zst"))
}

/// Only the latest is kept. A link where a directory belongs is refused rather than followed.
fn keep_for_rollback(verified: &Path, work_root: &Path, version: Version) -> io::Result<()> {
    let target = rollback_package(work_root, version);
    let dir = target.parent().ok_or_else(|| io::Error::other("no rollback directory"))?;
    for level in [dir.parent().unwrap_or(dir), dir] {
        match fs::symlink_metadata(level) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(io::Error::other(format!("{} is not a directory", level.display())));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                DirBuilder::new().mode(0o700).create(level)?;
            }
            Err(err) => return Err(err),
        }
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(dir)?.flatten() {
        fs::remove_file(entry.path())?;
    }
    fs::rename(verified, &target)?;
    File::open(dir)?.sync_all()
}

/// Removed on every way out, verified or not.
struct Work(PathBuf);

impl Work {
    /// `mkdir` fails on anything already there, a planted link included.
    fn create(root: &Path) -> io::Result<Self> {
        let path = root.join(format!("kavverna-update-{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A link or anything but a regular file is refused, and so is a file past `cap`, so a planted
/// FIFO or a huge file cannot hold root up.
fn copy_capped(from: &Path, to: &Path, cap: u64) -> io::Result<()> {
    let source = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(from)?;
    if !source.metadata()?.is_file() {
        return Err(io::Error::other(format!("{} is not a regular file", from.display())));
    }
    let mut target = OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    let copied = io::copy(&mut source.take(cap + 1), &mut target)?;
    if copied > cap {
        return Err(io::Error::other(format!(
            "{} is larger than an update can be",
            from.display()
        )));
    }
    target.flush()?;
    File::sync_all(&target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign::KeyPair;
    use std::io::Cursor;
    use std::os::unix::process::ExitStatusExt;

    struct Signed {
        package: PathBuf,
        signature: PathBuf,
    }

    /// The running 0.7.0 and the new 0.8.0, staged the way the user's cache holds them.
    struct Release {
        dir: tempfile::TempDir,
        work_root: tempfile::TempDir,
        pacman_local: tempfile::TempDir,
        keys: KeyPair,
        new: Signed,
        old: Signed,
    }

    fn sign(keys: &KeyPair, version: &str, bytes: &[u8]) -> String {
        let comment = format!("kavverna {version} x86_64");
        minisign::sign(Some(&keys.pk), &keys.sk, Cursor::new(bytes), Some(&comment), None)
            .unwrap()
            .into_string()
    }

    fn staged(dir: &Path, keys: &KeyPair, version: &str, bytes: &[u8]) -> Signed {
        let folder = dir.join(version);
        fs::create_dir_all(&folder).unwrap();
        let package = folder.join(PACKAGE_NAME);
        let signature = staging::signature_of(&package);
        fs::write(&package, bytes).unwrap();
        fs::write(&signature, sign(keys, version, bytes)).unwrap();
        Signed { package, signature }
    }

    fn release() -> Release {
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let new = staged(dir.path(), &keys, "0.8.0", b"new package");
        let old = staged(dir.path(), &keys, "0.7.0", b"old package");
        let pacman_local = tempfile::tempdir().unwrap();
        record(pacman_local.path(), "kavverna-0.7.0-1", "kavverna", "0.7.0-1");
        Release { dir, work_root: tempfile::tempdir().unwrap(), pacman_local, keys, new, old }
    }

    impl Release {
        fn roots(&self) -> Roots<'_> {
            Roots { work: self.work_root.path(), pacman_local: self.pacman_local.path() }
        }

        fn key(&self) -> String {
            self.keys.pk.to_base64()
        }

        fn arguments(&self, version: &str, previous_version: &str) -> Vec<String> {
            vec![
                self.new.package.display().to_string(),
                self.new.signature.display().to_string(),
                version.to_owned(),
                self.old.package.display().to_string(),
                self.old.signature.display().to_string(),
                previous_version.to_owned(),
            ]
        }

        fn kept(&self) -> PathBuf {
            rollback_package(self.work_root.path(), Version::parse("0.7.0").unwrap())
        }

        fn no_work_left(&self) -> bool {
            fs::read_dir(self.work_root.path())
                .unwrap()
                .flatten()
                .all(|entry| !entry.file_name().to_string_lossy().starts_with("kavverna-update-"))
        }
    }

    /// Records what pacman was handed and what the copy held at that moment.
    #[derive(Default)]
    struct Pacman {
        installed: Vec<(PathBuf, Vec<u8>, u32)>,
        exit: i32,
    }

    impl Pacman {
        fn run(&mut self, package: &Path) -> io::Result<std::process::ExitStatus> {
            let mode = fs::metadata(package.parent().unwrap()).unwrap().permissions().mode();
            self.installed.push((package.to_owned(), fs::read(package).unwrap(), mode & 0o777));
            Ok(std::process::ExitStatus::from_raw(self.exit << 8))
        }
    }

    fn run(release: &Release, arguments: &[String], euid: u32, pacman: &mut Pacman) -> Applied {
        let key = release.key();
        apply(arguments, euid, release.roots(), &key, &mut |p| pacman.run(p))
    }

    fn record(local: &Path, folder: &str, name: &str, version: &str) {
        let dir = local.join(folder);
        fs::create_dir_all(&dir).unwrap();
        let desc = format!("%NAME%\n{name}\n\n%VERSION%\n{version}\n\n%BASE%\n{name}\n");
        fs::write(dir.join("desc"), desc).unwrap();
    }

    #[test]
    fn only_the_flag_asks_for_this_path() {
        let ask = |list: &[&str]| {
            from_arguments(&list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(ask(&["kavverna-shell"]), None);
        assert_eq!(ask(&["kavverna-shell", "--settings"]), None);
    }

    #[test]
    fn a_verified_copy_in_a_private_directory_is_what_pacman_installs() {
        let release = release();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);

        assert_eq!(applied, Applied::Installed);
        let [(installed, bytes, mode)] = pacman.installed.as_slice() else {
            panic!("{:?}", pacman.installed);
        };
        assert!(installed.starts_with(release.work_root.path()), "{}", installed.display());
        assert_ne!(installed, &release.new.package);
        assert_eq!(bytes, b"new package");
        assert_eq!(*mode, 0o700);
        assert!(release.no_work_left(), "the copy is cleaned up");
    }

    #[test]
    fn the_verified_previous_package_is_kept_where_only_root_reaches_it() {
        let release = release();
        let mut pacman = Pacman::default();
        let stale = rollback_package(release.work_root.path(), Version::parse("0.6.0").unwrap());
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, b"older").unwrap();

        run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);

        assert_eq!(fs::read(release.kept()).unwrap(), b"old package");
        assert!(!stale.exists(), "only the latest is kept");
        let dir = release.kept().parent().unwrap().to_owned();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert!(!release.kept().starts_with(release.dir.path()));
    }

    #[test]
    fn no_package_to_go_back_to_means_no_update() {
        let release = release();
        fs::write(&release.old.package, b"swapped old package").unwrap();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);

        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
        assert!(!release.kept().exists());
        assert!(release.no_work_left());
    }

    #[test]
    fn a_previous_package_signed_for_another_version_means_no_update() {
        let release = release();
        record(release.pacman_local.path(), "kavverna-0.7.0-1", "kavverna", "0.7.1-1");
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.1"), 0, &mut pacman);

        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
        assert!(!release.kept().exists());
    }

    #[test]
    fn a_link_where_the_rollback_folder_belongs_is_not_followed() {
        let release = release();
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), release.work_root.path().join("kavverna"))
            .unwrap();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);

        assert_eq!(applied, Applied::Disk);
        assert!(pacman.installed.is_empty());
        assert!(fs::read_dir(elsewhere.path()).unwrap().next().is_none());
    }

    #[test]
    fn anyone_but_root_is_refused_before_anything_is_copied() {
        let release = release();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 1000, &mut pacman);
        assert_eq!(applied, Applied::NotRoot);
        assert!(pacman.installed.is_empty());
        assert!(fs::read_dir(release.work_root.path()).unwrap().next().is_none());
    }

    #[test]
    fn missing_or_malformed_arguments_are_a_usage_error() {
        let release = release();
        let mut pacman = Pacman::default();
        let all = release.arguments("0.8.0", "0.7.0");

        assert_eq!(run(&release, &[], 0, &mut pacman), Applied::Usage);
        assert_eq!(run(&release, &all[..3], 0, &mut pacman), Applied::Usage);
        assert_eq!(
            run(&release, &release.arguments("latest", "0.7.0"), 0, &mut pacman),
            Applied::Usage
        );
        assert_eq!(
            run(&release, &release.arguments("0.8.0", "previous"), 0, &mut pacman),
            Applied::Usage
        );
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_package_changed_after_staging_is_never_installed() {
        let release = release();
        fs::write(&release.new.package, b"swapped package").unwrap();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);
        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
        assert!(release.no_work_left());
    }

    #[test]
    fn a_signature_for_another_version_is_never_installed() {
        let release = release();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.9.0", "0.7.0"), 0, &mut pacman);
        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_signature_from_another_key_is_never_installed() {
        let release = release();
        let other = KeyPair::generate_unencrypted_keypair().unwrap().pk.to_base64();
        let mut pacman = Pacman::default();

        let applied =
            apply(&release.arguments("0.8.0", "0.7.0"), 0, release.roots(), &other, &mut |p| {
                pacman.run(p)
            });
        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_link_in_place_of_the_package_is_not_followed() {
        let release = release();
        let real = release.dir.path().join("real");
        fs::rename(&release.new.package, &real).unwrap();
        std::os::unix::fs::symlink(&real, &release.new.package).unwrap();
        let mut pacman = Pacman::default();

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);
        assert_eq!(applied, Applied::Disk);
        assert!(pacman.installed.is_empty());
        assert!(release.no_work_left());
    }

    #[test]
    fn a_pacman_failure_is_its_own_answer_and_still_cleans_up() {
        let release = release();
        let mut pacman = Pacman { exit: 1, ..Pacman::default() };

        let applied = run(&release, &release.arguments("0.8.0", "0.7.0"), 0, &mut pacman);
        assert_eq!(applied, Applied::PacmanFailed);
        assert_eq!(pacman.installed.len(), 1);
        assert!(release.no_work_left());
    }

    #[test]
    fn only_a_newer_version_over_what_pacman_has_installed_is_applied() {
        let release = release();
        let mut pacman = Pacman::default();

        for (version, previous) in [("0.7.0", "0.7.0"), ("0.6.0", "0.7.0"), ("0.9.0", "0.8.0")] {
            let applied = run(&release, &release.arguments(version, previous), 0, &mut pacman);
            assert_eq!(applied, Applied::Mismatch, "{version} over {previous}");
        }
        assert!(pacman.installed.is_empty());
        assert!(fs::read_dir(release.work_root.path()).unwrap().next().is_none());
    }

    #[test]
    fn the_installed_version_is_read_for_exactly_the_kavverna_package() {
        let local = tempfile::tempdir().unwrap();
        assert_eq!(installed_version_in(local.path()), None);

        record(local.path(), "kavverna-git-0.9.0-1", "kavverna-git", "0.9.0-1");
        record(local.path(), "kavverna-extras-1.0.0-1", "kavverna-extras", "1.0.0-1");
        assert_eq!(installed_version_in(local.path()), None);

        record(local.path(), "kavverna-1:0.7.2-3", "kavverna", "1:0.7.2-3");
        assert_eq!(installed_version_in(local.path()), Version::parse("0.7.2"));
        assert_eq!(installed_version_in(&local.path().join("missing")), None);
    }

    #[test]
    fn the_built_in_key_is_the_release_key() {
        assert!(PUBLIC_KEY.contains("802AEDC5C8496066"), "{PUBLIC_KEY}");
    }

    #[test]
    fn every_answer_reads_back_and_none_is_one_pkexec_keeps() {
        for code in 0..=255 {
            if let Some(applied) = Applied::from_code(code) {
                assert_eq!(applied as i32, code);
            }
        }
        assert_eq!(Applied::from_code(126), None);
        assert_eq!(Applied::from_code(127), None);
    }
}
