//! `kavverna-shell --apply-update <package> <signature> <version>`, run as root through pkexec.
//!
//! The staged files belong to the user, who could swap one between the check and pacman, and
//! pacman's LocalFileSigLevel here is Optional, so it would not notice. Root therefore copies
//! both into a directory only root can write, verifies the copy with the key built into this
//! binary, and installs that copy. Nothing here touches Qt, the bus or the settings.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use updates::Version;
use updates::staging::{self, MAX_PACKAGE_BYTES, MAX_SIGNATURE_BYTES};

pub const FLAG: &str = "--apply-update";
pub const PUBLIC_KEY: &str = include_str!("../../../packaging/kavverna.pub");
const WORK_ROOT: &str = "/var/cache";
const PACMAN: &str = "/usr/bin/pacman";
const PACKAGE_NAME: &str = "kavverna-x86_64.pkg.tar.zst";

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
        apply(&arguments[2..], euid, Path::new(WORK_ROOT), PUBLIC_KEY, &mut |package| {
            Command::new(PACMAN).args(["-U", "--noconfirm"]).arg(package).status()
        })
    })
}

pub fn apply(
    arguments: &[String],
    euid: u32,
    work_root: &Path,
    public_key: &str,
    pacman: &mut dyn FnMut(&Path) -> io::Result<std::process::ExitStatus>,
) -> Applied {
    let [package, signature, version] = arguments else {
        eprintln!("usage: kavverna-shell {FLAG} <package> <signature> <version>");
        return Applied::Usage;
    };
    let Some(version) = Version::parse(version) else {
        eprintln!("not a version: {version}");
        return Applied::Usage;
    };
    if euid != 0 {
        eprintln!("{FLAG} installs a package and runs only as root, through pkexec");
        return Applied::NotRoot;
    }
    let work = match Work::create(work_root) {
        Ok(work) => work,
        Err(err) => {
            eprintln!("no private directory under {}: {err}", work_root.display());
            return Applied::Disk;
        }
    };
    let package_copy = work.0.join(PACKAGE_NAME);
    let signature_copy = staging::signature_of(&package_copy);
    let copied = copy_capped(Path::new(package), &package_copy, MAX_PACKAGE_BYTES)
        .and_then(|()| copy_capped(Path::new(signature), &signature_copy, MAX_SIGNATURE_BYTES));
    if let Err(err) = copied {
        eprintln!("could not copy the update: {err}");
        return Applied::Disk;
    }
    if let Err(err) = staging::verify(&package_copy, &signature_copy, version, public_key) {
        eprintln!("refused: {err}");
        return Applied::Unverified;
    }
    match pacman(&package_copy) {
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
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::ExitStatusExt;

    struct Release {
        dir: tempfile::TempDir,
        work_root: tempfile::TempDir,
        key: String,
        package: PathBuf,
        signature: PathBuf,
    }

    fn release(version: &str, bytes: &[u8]) -> Release {
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join(PACKAGE_NAME);
        let signature = staging::signature_of(&package);
        fs::write(&package, bytes).unwrap();
        let comment = format!("kavverna {version} x86_64");
        let signed =
            minisign::sign(Some(&keys.pk), &keys.sk, Cursor::new(bytes), Some(&comment), None)
                .unwrap();
        fs::write(&signature, signed.into_string()).unwrap();
        Release {
            dir,
            work_root: tempfile::tempdir().unwrap(),
            key: keys.pk.to_base64(),
            package,
            signature,
        }
    }

    fn arguments(release: &Release, version: &str) -> Vec<String> {
        vec![
            release.package.display().to_string(),
            release.signature.display().to_string(),
            version.to_owned(),
        ]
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
        apply(arguments, euid, release.work_root.path(), &release.key, &mut |p| pacman.run(p))
    }

    fn work_root_is_empty(release: &Release) -> bool {
        fs::read_dir(release.work_root.path()).unwrap().next().is_none()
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
        let release = release("0.8.0", b"new package");
        let mut pacman = Pacman::default();

        let applied = run(&release, &arguments(&release, "0.8.0"), 0, &mut pacman);

        assert_eq!(applied, Applied::Installed);
        let [(installed, bytes, mode)] = pacman.installed.as_slice() else {
            panic!("{:?}", pacman.installed);
        };
        assert!(installed.starts_with(release.work_root.path()), "{}", installed.display());
        assert_ne!(installed, &release.package);
        assert_eq!(bytes, b"new package");
        assert_eq!(*mode, 0o700);
        assert!(work_root_is_empty(&release), "the copy is cleaned up");
    }

    #[test]
    fn anyone_but_root_is_refused_before_anything_is_copied() {
        let release = release("0.8.0", b"new package");
        let mut pacman = Pacman::default();

        assert_eq!(
            run(&release, &arguments(&release, "0.8.0"), 1000, &mut pacman),
            Applied::NotRoot
        );
        assert!(pacman.installed.is_empty());
        assert!(work_root_is_empty(&release));
    }

    #[test]
    fn missing_or_malformed_arguments_are_a_usage_error() {
        let release = release("0.8.0", b"new package");
        let mut pacman = Pacman::default();
        let mut wrong_version = arguments(&release, "0.8.0");
        wrong_version[2] = "latest".into();

        assert_eq!(run(&release, &[], 0, &mut pacman), Applied::Usage);
        assert_eq!(
            run(&release, &arguments(&release, "0.8.0")[..2], 0, &mut pacman),
            Applied::Usage
        );
        assert_eq!(run(&release, &wrong_version, 0, &mut pacman), Applied::Usage);
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_package_changed_after_staging_is_never_installed() {
        let release = release("0.8.0", b"new package");
        fs::write(&release.package, b"swapped package").unwrap();
        let mut pacman = Pacman::default();

        assert_eq!(
            run(&release, &arguments(&release, "0.8.0"), 0, &mut pacman),
            Applied::Unverified
        );
        assert!(pacman.installed.is_empty());
        assert!(work_root_is_empty(&release));
    }

    #[test]
    fn a_signature_for_another_version_is_never_installed() {
        let release = release("0.8.0", b"new package");
        let mut pacman = Pacman::default();

        assert_eq!(
            run(&release, &arguments(&release, "0.9.0"), 0, &mut pacman),
            Applied::Unverified
        );
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_signature_from_another_key_is_never_installed() {
        let release = release("0.8.0", b"new package");
        let other = KeyPair::generate_unencrypted_keypair().unwrap().pk.to_base64();
        let mut pacman = Pacman::default();

        let applied =
            apply(&arguments(&release, "0.8.0"), 0, release.work_root.path(), &other, &mut |p| {
                pacman.run(p)
            });
        assert_eq!(applied, Applied::Unverified);
        assert!(pacman.installed.is_empty());
    }

    #[test]
    fn a_link_in_place_of_the_package_is_not_followed() {
        let release = release("0.8.0", b"new package");
        let real = release.dir.path().join("real");
        fs::rename(&release.package, &real).unwrap();
        std::os::unix::fs::symlink(&real, &release.package).unwrap();
        let mut pacman = Pacman::default();

        assert_eq!(run(&release, &arguments(&release, "0.8.0"), 0, &mut pacman), Applied::Disk);
        assert!(pacman.installed.is_empty());
        assert!(work_root_is_empty(&release));
    }

    #[test]
    fn a_pacman_failure_is_its_own_answer_and_still_cleans_up() {
        let release = release("0.8.0", b"new package");
        let mut pacman = Pacman { exit: 1, ..Pacman::default() };

        assert_eq!(
            run(&release, &arguments(&release, "0.8.0"), 0, &mut pacman),
            Applied::PacmanFailed
        );
        assert_eq!(pacman.installed.len(), 1);
        assert!(work_root_is_empty(&release));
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
