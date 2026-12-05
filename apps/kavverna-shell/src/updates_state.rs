//! Looks for a new release while updates are switched on, stages it, and applies it when asked:
//! pkexec installs it through `--apply-update`, the new process takes the name, and this one
//! watches it from outside and goes back to the previous package if it never reports healthy.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use preferences::Preferences;
use updates::{Outcome, Staged, UpdateError, UpdateRecord, Version, Watch, release, staging};

use crate::apply_update::{self, Applied};
use crate::dictation_state::{self, Phase};
use crate::switch::Running;
use crate::{features_view, panel, remote, settings, tray, updates_view, utilities};

const REPOSITORY: &str = "https://github.com/novasvilla/kavverna";
pub const INSTALLED_BINARY: &str = "/usr/bin/kavverna-shell";
const PKEXEC: &str = "/usr/bin/pkexec";
const PACMAN: &str = "/usr/bin/pacman";
/// How often the loop wakes to ask whether a check is due; `due` keeps it to once a day.
const RECHECK: Duration = Duration::from_secs(60 * 60);
const BETWEEN_LOOKS: Duration = Duration::from_millis(250);
const LEAVE_WAIT: Duration = Duration::from_secs(30);
/// pkexec's own answers, from its manual.
const PROMPT_DISMISSED: i32 = 126;
const NOT_AUTHORISED: i32 = 127;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The staged version "Restart to update" installs.
    pub ready: Option<Version>,
    pub busy: bool,
    pub result: String,
    /// Going back failed and the kept package can be tried again.
    pub rollback_failed: bool,
}

#[derive(Default)]
struct Wake {
    check_now: bool,
    stop: bool,
}

static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot {
    ready: None,
    busy: false,
    result: String::new(),
    rollback_failed: false,
});
/// Installed by an attempt that then could not make way for it.
static INSTALLED: Mutex<Option<Version>> = Mutex::new(None);
/// The version whose rollback failed, kept for "Try again".
static ROLLBACK_PENDING: Mutex<Option<Version>> = Mutex::new(None);
static STAGED: Mutex<Option<Staged>> = Mutex::new(None);
static ANNOUNCED: Mutex<Option<Version>> = Mutex::new(None);
static WAKE: Mutex<Wake> = Mutex::new(Wake { check_now: false, stop: false });
static WOKEN: Condvar = Condvar::new();
static CANCEL: AtomicBool = AtomicBool::new(false);
static APPLYING: AtomicBool = AtomicBool::new(false);
static PACMAN_INSTALL: OnceLock<bool> = OnceLock::new();

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version { major: 0, minor: 0, patch: 0 })
}

/// Read once at start: after an update the running binary reads as deleted.
pub fn is_pacman_install() -> bool {
    *PACMAN_INSTALL.get_or_init(|| {
        pacman_install_in(
            std::env::current_exe().ok().as_deref(),
            Path::new(apply_update::PACMAN_LOCAL),
        )
    })
}

/// A hand-copied binary or a build tree updates some other way, so only the packaged binary
/// with pacman's record of the package offers updates.
pub fn pacman_install_in(exe: Option<&Path>, pacman_local: &Path) -> bool {
    exe == Some(Path::new(INSTALLED_BINARY))
        && apply_update::installed_version_in(pacman_local).is_some()
}

pub fn switched_on_in(prefs: &Preferences) -> bool {
    prefs.bool(settings::UPDATES_ENABLED, settings::UPDATES_ENABLED_DEFAULT)
}

/// Whether the checking thread runs at all; while it does not, nothing touches the network.
pub fn runs(switched_on: bool, pacman_install: bool) -> bool {
    switched_on && pacman_install
}

pub fn get() -> Snapshot {
    held(&SNAPSHOT).clone()
}

fn change(edit: impl FnOnce(&mut Snapshot)) {
    let ready_changed = {
        let mut snapshot = held(&SNAPSHOT);
        let was = snapshot.ready;
        edit(&mut snapshot);
        was != snapshot.ready
    };
    updates_view::publish();
    if ready_changed {
        tray::refresh();
    }
}

fn say(result: impl Into<String>) {
    let result = result.into();
    change(|snapshot| {
        snapshot.busy = false;
        snapshot.result = result;
    });
}

pub fn start() -> Option<Running> {
    CANCEL.store(false, Ordering::SeqCst);
    *held(&WAKE) = Wake::default();
    Running::spawn("kavverna-update", stop, run)
}

/// Safe to run twice. Cancels a download under way and forgets the offer, so a switched-off
/// update shows nothing.
fn stop() {
    CANCEL.store(true, Ordering::SeqCst);
    held(&WAKE).stop = true;
    WOKEN.notify_all();
    if !APPLYING.load(Ordering::SeqCst) {
        *held(&STAGED) = None;
    }
    change(|snapshot| *snapshot = Snapshot::default());
}

pub fn check_now() {
    held(&WAKE).check_now = true;
    WOKEN.notify_all();
}

/// Waits for a check to be asked for, for `stop`, or for `timeout`. False once stopped.
fn wait(timeout: Duration) -> bool {
    let wake = held(&WAKE);
    let (wake, _) = WOKEN
        .wait_timeout_while(wake, timeout, |wake| !wake.stop && !wake.check_now)
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    !wake.stop
}

fn take_check_now() -> bool {
    std::mem::take(&mut held(&WAKE).check_now)
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("dev", "", "kavverna")
}

fn run() {
    let current = current();
    let Some(dirs) = dirs() else {
        say("No cache folder for updates");
        while wait(RECHECK) {}
        return;
    };
    let cache = dirs.cache_dir().to_owned();
    let record_path = dirs.state_dir().unwrap_or(dirs.data_local_dir()).join("updates.json");

    while !CANCEL.load(Ordering::SeqCst) {
        match UpdateRecord::load(&record_path) {
            Err(err) => {
                tracing::warn!(%err, "the update record is unreadable, so nothing is offered");
                *held(&STAGED) = None;
                take_check_now();
                change(|snapshot| {
                    snapshot.ready = None;
                    snapshot.busy = false;
                    snapshot.result =
                        format!("Update record unreadable: {}", record_path.display());
                });
            }
            Ok(mut record) => {
                let nothing_offered = held(&STAGED).is_none();
                if nothing_offered
                    && let Some(staged) =
                        restored(Some(&record), &cache, current, apply_update::PUBLIC_KEY)
                {
                    offer(staged, false);
                }
                let asked = take_check_now();
                // Applying writes a bad version into the record; a check saving its older copy
                // meanwhile would drop it.
                let applying = APPLYING.load(Ordering::SeqCst);
                if !applying
                    && (asked || updates::due(record.last_check(), SystemTime::now(), true))
                {
                    check(&mut record, &cache, current);
                }
            }
        }
        if !wait(RECHECK) {
            break;
        }
    }
}

/// What an earlier check left staged. Nothing at all without a readable record, since an
/// unreadable one may be hiding a version that already failed.
pub fn restored(
    record: Option<&UpdateRecord>,
    cache: &Path,
    current: Version,
    public_key: &str,
) -> Option<Staged> {
    let record = record?;
    staging::staged_in(cache, current, public_key, |version| !record.is_bad(version))
}

fn check(record: &mut UpdateRecord, cache: &Path, current: Version) {
    change(|snapshot| {
        snapshot.busy = true;
        snapshot.result = "Checking".into();
    });
    let latest = release::latest(REPOSITORY);
    // Kept to once a day whatever the answer, so an offline machine is not asking hourly.
    if let Err(err) = record.mark_checked(SystemTime::now()) {
        tracing::warn!(%err, "could not record the update check");
    }
    let offered = held(&STAGED).as_ref().map(|staged| staged.version);
    let found = latest.map(|latest| judge(current, latest, record.is_bad(latest), offered));
    match found {
        Err(err) => say(told(&err, current)),
        Ok(Found::UpToDate) => say("Up to date"),
        Ok(Found::FailedBefore(version)) => say(format!("{version} failed to start before")),
        Ok(Found::Offered(version)) => say(format!("{version} is ready")),
        Ok(Found::Stage(latest)) => {
            match staging::stage(
                cache,
                REPOSITORY,
                current,
                latest,
                apply_update::PUBLIC_KEY,
                &CANCEL,
            ) {
                Ok(staged) => offer(staged, true),
                Err(err) => say(told(&err, current)),
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    UpToDate,
    FailedBefore(Version),
    Offered(Version),
    Stage(Version),
}

pub fn judge(
    current: Version,
    latest: Version,
    failed_before: bool,
    offered: Option<Version>,
) -> Found {
    if latest <= current {
        Found::UpToDate
    } else if failed_before {
        Found::FailedBefore(latest)
    } else if offered == Some(latest) {
        Found::Offered(latest)
    } else {
        Found::Stage(latest)
    }
}

/// One short line for the Updates section.
pub fn told(error: &UpdateError, current: Version) -> String {
    match error {
        UpdateError::Unsigned(version) if *version == current => {
            format!(
                "{current} was released unsigned and cannot update itself; update it once with pacman"
            )
        }
        UpdateError::Unsigned(version) => format!("{version} is not signed"),
        UpdateError::BadSignature(version)
        | UpdateError::SignedForAnotherRelease { expected: version, .. } => {
            format!("{version} failed verification")
        }
        UpdateError::UnexpectedRelease(_) => "No release found".into(),
        UpdateError::NotNewer { .. } => "Up to date".into(),
        UpdateError::InvalidKey => "The built-in key is unreadable".into(),
        UpdateError::Record(_) => "Update record unreadable".into(),
        UpdateError::Download(err) => format!("Check failed: {err}"),
        UpdateError::Disk(err) => format!("Could not keep the update: {err}"),
    }
}

fn offer(staged: Staged, announce: bool) {
    let version = staged.version;
    *held(&STAGED) = Some(staged);
    change(|snapshot| {
        snapshot.ready = Some(version);
        snapshot.busy = false;
        snapshot.result = format!("{version} is ready");
    });
    let mut announced = held(&ANNOUNCED);
    if announce && *announced != Some(version) {
        *announced = Some(version);
        announce_ready(version);
    }
}

fn announce_ready(version: Version) {
    let shown = notify_rust::Notification::new()
        .summary(&format!("Kavverna {version} is ready"))
        .body("Restart to update from the tray or Settings.")
        .icon("system-software-update")
        .appname("Kavverna")
        .show();
    if let Err(err) = shown {
        tracing::warn!(%err, "could not post the update notification");
    }
}

/// A dictation in progress would lose what was said.
pub fn dictating(phase: Phase) -> bool {
    matches!(phase, Phase::Loading | Phase::Listening | Phase::Thinking)
}

pub fn applying() -> bool {
    APPLYING.load(Ordering::SeqCst)
}

/// From the Updates section or the tray. Returns at once; the password prompt and the watch run
/// on a thread of their own.
pub fn restart_to_update() {
    if dictating(dictation_state::get().phase) {
        say("Finish dictating first");
        return;
    }
    let Some(staged) = held(&STAGED).clone() else {
        return;
    };
    if APPLYING.swap(true, Ordering::SeqCst) {
        return;
    }
    let installed = *held(&INSTALLED) == Some(staged.version);
    change(|snapshot| {
        snapshot.busy = true;
        snapshot.result = format!("Installing {}", staged.version);
    });
    run_applying(move || apply(&mut Installed::default(), &staged, current(), installed));
}

/// From "Try again" after going back failed: the kept package, once more.
pub fn retry_rollback() {
    let Some(version) = *held(&ROLLBACK_PENDING) else {
        return;
    };
    if APPLYING.swap(true, Ordering::SeqCst) {
        return;
    }
    change(|snapshot| {
        snapshot.busy = true;
        snapshot.result = format!("Going back to {}", current());
    });
    run_applying(move || roll_back_again(&mut Installed::default(), version, current()));
}

fn run_applying(work: impl FnOnce() -> Ended + Send + 'static) {
    let spawned = std::thread::Builder::new().name("kavverna-apply".into()).spawn(move || {
        conclude(work());
        APPLYING.store(false, Ordering::SeqCst);
    });
    if let Err(err) = spawned {
        APPLYING.store(false, Ordering::SeqCst);
        say(format!("Could not start the update: {err}"));
    }
}

fn conclude(ended: Ended) {
    tracing::info!(?ended, "update finished");
    match ended {
        Ended::Healthy(version) => {
            tracing::info!(%version, "the new version is running, leaving it the session");
            leave();
        }
        Ended::RolledBack(version) => {
            *held(&STAGED) = None;
            *held(&ROLLBACK_PENDING) = None;
            let err = restart_installed();
            tracing::error!(%err, "rolled back but could not restart");
            remote::take_back_name();
            Installed::default().come_back();
            change(|snapshot| {
                snapshot.ready = None;
                snapshot.rollback_failed = false;
                snapshot.busy = false;
                snapshot.result = format!("{version} failed to start and was rolled back");
            });
        }
        Ended::RollbackFailed(version, why) => {
            *held(&STAGED) = None;
            *held(&ROLLBACK_PENDING) = Some(version);
            change(|snapshot| {
                snapshot.ready = None;
                snapshot.rollback_failed = true;
                snapshot.busy = false;
                snapshot.result = format!("{version} failed to start; going back failed: {why}");
            });
        }
        Ended::Postponed(version, why) => {
            *held(&INSTALLED) = Some(version);
            say(why);
        }
        Ended::Cancelled => say("Update cancelled"),
        Ended::NotAuthorised => say("Not authorised, or pkexec could not run Kavverna"),
        // Forgotten so the next check stages it afresh rather than offering what root refused.
        Ended::Refused(why) => {
            *held(&STAGED) = None;
            change(|snapshot| {
                snapshot.ready = None;
                snapshot.busy = false;
                snapshot.result = why;
            });
        }
    }
}

/// Everything that needed releasing already was when this process stepped aside: the bus name,
/// the tray, the shortcuts and every utility. Qt's teardown on a side thread is what is skipped.
fn leave() -> ! {
    let deadline = Instant::now() + LEAVE_WAIT;
    while dictating(dictation_state::get().phase) && Instant::now() < deadline {
        std::thread::sleep(BETWEEN_LOOKS);
    }
    // SAFETY: _exit ends the process at once and touches no Rust state.
    unsafe { libc::_exit(0) }
}

/// Everything applying does to the system, so the decisions can be tested without root, a
/// password prompt or a second process.
pub trait System {
    /// pkexec's exit code for `install_command`.
    fn install(&mut self, staged: &Staged, current: Version) -> io::Result<i32>;
    /// pkexec's exit code for `rollback_command`.
    fn roll_back(&mut self, current: Version) -> io::Result<i32>;
    /// Stops this process's utilities, shortcuts, tray icon and panel, so the new version is
    /// the only one acting on the desktop. Refused while a dictation runs.
    fn step_aside(&mut self) -> Result<(), String>;
    fn come_back(&mut self);
    fn hand_over_name(&mut self) -> bool;
    fn take_back_name(&mut self);
    fn forget_healthy(&mut self, version: Version);
    fn start_installed(&mut self) -> io::Result<()>;
    fn reported_healthy(&mut self, version: Version) -> bool;
    fn exited(&mut self) -> bool;
    fn stop_installed(&mut self);
    fn mark_bad(&mut self, version: Version) -> io::Result<()>;
    fn now(&mut self) -> Instant;
    fn pause(&mut self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The new version reported healthy, so this process leaves.
    Healthy(Version),
    /// The new version failed and the previous package is back; this process restarts.
    RolledBack(Version),
    /// The new version failed and going back did not work; this process stays and offers to
    /// try again.
    RollbackFailed(Version, String),
    /// Installed, but this process could not make way for it; the offer stays and starts it
    /// without installing again.
    Postponed(Version, String),
    Cancelled,
    NotAuthorised,
    Refused(String),
}

/// `installed` skips pkexec when an earlier attempt installed the package and was postponed.
pub fn apply(
    system: &mut impl System,
    staged: &Staged,
    current: Version,
    installed: bool,
) -> Ended {
    let version = staged.version;
    if !installed {
        match system.install(staged, current) {
            Ok(0) => {}
            Ok(PROMPT_DISMISSED) => return Ended::Cancelled,
            Ok(NOT_AUTHORISED) => return Ended::NotAuthorised,
            Ok(code) => return Ended::Refused(refusal(code)),
            Err(err) => return Ended::Refused(format!("pkexec could not run: {err}")),
        }
    }

    system.forget_healthy(version);
    if let Err(why) = system.step_aside() {
        system.come_back();
        return Ended::Postponed(version, why);
    }
    // A new version that found the name taken would exit at once and read as broken.
    if !system.hand_over_name() {
        system.come_back();
        return Ended::Postponed(version, "Could not hand over to the new version".into());
    }
    let mut watch = Watch::new(system.now());
    let outcome = match system.start_installed() {
        Err(err) => {
            tracing::error!(%err, "the new version could not start");
            Outcome::Exited
        }
        Ok(()) => loop {
            let now = system.now();
            if system.reported_healthy(version) {
                watch.healthy(now);
            }
            if system.exited() {
                watch.child_exited();
            }
            if let Some(outcome) = watch.tick(now) {
                break outcome;
            }
            system.pause();
        },
    };
    if outcome == Outcome::Healthy {
        return Ended::Healthy(version);
    }

    tracing::error!(%version, ?outcome, "the new version failed, going back");
    system.stop_installed();
    system.forget_healthy(version);
    // Saved before going back, so a cancelled rollback still never offers it again.
    if let Err(err) = system.mark_bad(version) {
        tracing::error!(%err, %version, "could not record the failed version");
    }
    roll_back_again(system, version, current)
}

/// Going back to the kept package. On failure this process takes its place back and stays.
pub fn roll_back_again(system: &mut impl System, failed: Version, current: Version) -> Ended {
    let why = match system.roll_back(current) {
        Ok(0) => return Ended::RolledBack(failed),
        Ok(PROMPT_DISMISSED) => "the password prompt was dismissed".to_owned(),
        Ok(NOT_AUTHORISED) => "not authorised, or pacman could not run".to_owned(),
        Ok(code) => format!("pacman stopped with code {code}"),
        Err(err) => format!("pkexec could not run: {err}"),
    };
    system.take_back_name();
    system.come_back();
    Ended::RollbackFailed(failed, why)
}

/// The running binary installs: it verifies both packages as root and keeps the previous one
/// where only root can reach it.
pub fn install_command(staged: &Staged, current: Version) -> Vec<OsString> {
    let mut command: Vec<OsString> =
        vec![PKEXEC.into(), INSTALLED_BINARY.into(), apply_update::FLAG.into()];
    for (package, version) in [(&staged.package, staged.version), (&staged.previous, current)] {
        command.push(package.into());
        command.push(staging::signature_of(package).into());
        command.push(version.to_string().into());
    }
    command
}

/// Plain pacman on the package root kept and verified before installing, never the user's
/// cache, and nothing from the new binary, which may not even start.
pub fn rollback_command(current: Version) -> Vec<OsString> {
    vec![
        PKEXEC.into(),
        PACMAN.into(),
        "-U".into(),
        "--noconfirm".into(),
        apply_update::rollback_package(Path::new(apply_update::WORK_ROOT), current).into(),
    ]
}

fn elevated(command: &[OsString]) -> io::Result<i32> {
    let (program, arguments) =
        command.split_first().ok_or_else(|| io::Error::other("an empty command"))?;
    let status = Command::new(program).args(arguments).stdin(Stdio::null()).status()?;
    Ok(status.code().unwrap_or(-1))
}

fn refusal(code: i32) -> String {
    match Applied::from_code(code) {
        Some(Applied::Unverified) => "The staged package failed verification".into(),
        Some(Applied::PacmanFailed) => "pacman could not install it".into(),
        Some(Applied::Disk) => "The staged package could not be copied".into(),
        Some(Applied::Mismatch) => {
            "The installed version is not the one running; restart Kavverna".into()
        }
        _ => format!("The update stopped with code {code}"),
    }
}

fn healthy_marker(version: Version) -> Option<PathBuf> {
    dirs()?.runtime_dir().map(|dir| dir.join(format!("healthy-{version}")))
}

/// Written once the tray is registered and the panel loaded, which is what a version that has
/// just been installed is judged on.
pub fn report_healthy_when_ready() {
    let spawned = std::thread::Builder::new().name("kavverna-ready".into()).spawn(|| {
        let deadline = Instant::now() + Watch::BUDGET * 2;
        while !tray::is_registered() {
            if Instant::now() > deadline {
                return;
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
        let Some(marker) = healthy_marker(current()) else {
            return;
        };
        let written = marker
            .parent()
            .map_or(Ok(()), |dir| fs::DirBuilder::new().recursive(true).mode(0o700).create(dir))
            .and_then(|()| fs::write(&marker, b""));
        if let Err(err) = written {
            tracing::warn!(%err, "could not report this version healthy");
        }
    });
    if let Err(err) = spawned {
        tracing::warn!(%err, "no thread to report this version healthy");
    }
}

/// Replaces this process with the installed binary.
fn restart_installed() -> io::Error {
    if let Err(err) = features_view::prepare_descriptors_for_restart() {
        return err;
    }
    Command::new(INSTALLED_BINARY).exec()
}

#[derive(Default)]
struct Installed {
    child: Option<Child>,
}

impl System for Installed {
    fn install(&mut self, staged: &Staged, current: Version) -> io::Result<i32> {
        elevated(&install_command(staged, current))
    }

    fn roll_back(&mut self, current: Version) -> io::Result<i32> {
        elevated(&rollback_command(current))
    }

    fn step_aside(&mut self) -> Result<(), String> {
        if dictating(dictation_state::get().phase) {
            return Err("Finish dictating, then restart to update".into());
        }
        panel::close();
        tray::hide();
        if utilities::stand_aside() {
            Ok(())
        } else {
            Err("Kavverna could not stop its utilities; try again".into())
        }
    }

    /// Only what stepping aside actually took down comes back, or the tray and the shortcuts
    /// would be served twice.
    fn come_back(&mut self) {
        if utilities::come_back() {
            tray::show();
        }
    }

    fn hand_over_name(&mut self) -> bool {
        remote::hand_over_name()
    }

    fn take_back_name(&mut self) {
        remote::take_back_name();
    }

    fn forget_healthy(&mut self, version: Version) {
        if let Some(marker) = healthy_marker(version) {
            let _ = fs::remove_file(marker);
        }
    }

    fn start_installed(&mut self) -> io::Result<()> {
        let mut command = Command::new(INSTALLED_BINARY);
        command.stdin(Stdio::null()).process_group(0);
        // SAFETY: close_range is async-signal-safe, which is all pre_exec asks of the closure.
        unsafe {
            command.pre_exec(|| {
                libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as libc::c_int);
                Ok(())
            });
        }
        self.child = Some(command.spawn()?);
        Ok(())
    }

    fn reported_healthy(&mut self, version: Version) -> bool {
        healthy_marker(version).is_some_and(|marker| marker.exists())
    }

    fn exited(&mut self) -> bool {
        self.child.as_mut().is_none_or(|child| !matches!(child.try_wait(), Ok(None)))
    }

    fn stop_installed(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn mark_bad(&mut self, version: Version) -> io::Result<()> {
        let dirs = dirs().ok_or_else(|| io::Error::other("no state folder"))?;
        let path = dirs.state_dir().unwrap_or(dirs.data_local_dir()).join("updates.json");
        UpdateRecord::load(path).map_err(io::Error::other)?.mark_bad(version)
    }

    fn now(&mut self) -> Instant {
        Instant::now()
    }

    fn pause(&mut self) {
        std::thread::sleep(BETWEEN_LOOKS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn staged() -> Staged {
        Staged {
            version: version("0.8.0"),
            package: "/cache/updates/0.8.0/kavverna-x86_64.pkg.tar.zst".into(),
            previous: "/cache/updates/0.7.0/kavverna-x86_64.pkg.tar.zst".into(),
        }
    }

    /// What the new process does once started.
    #[derive(Clone, Copy)]
    enum Behaves {
        ReportsAfter(u64),
        DiesAfter(u64),
        StaysSilent,
        NeverStarts,
    }

    /// Scripted answers, and a record of every step in the order it was taken.
    struct Fake {
        elevations: Vec<i32>,
        behaves: Behaves,
        clock: Instant,
        started: Instant,
        steps: Vec<String>,
        bad: Vec<Version>,
        refuse_aside: Option<String>,
        name_free: bool,
    }

    impl Fake {
        fn new(elevations: &[i32], behaves: Behaves) -> Self {
            let clock = Instant::now();
            Self {
                elevations: elevations.iter().rev().copied().collect(),
                behaves,
                clock,
                started: clock,
                steps: Vec::new(),
                bad: Vec::new(),
                refuse_aside: None,
                name_free: true,
            }
        }

        fn seconds_running(&self) -> u64 {
            self.clock.duration_since(self.started).as_secs()
        }
    }

    impl System for Fake {
        fn install(&mut self, staged: &Staged, current: Version) -> io::Result<i32> {
            self.steps.push(format!("install {} over {current}", staged.version));
            Ok(self.elevations.pop().expect("an elevation nobody scripted"))
        }
        fn roll_back(&mut self, current: Version) -> io::Result<i32> {
            self.steps.push(format!("roll back to {current}"));
            Ok(self.elevations.pop().expect("an elevation nobody scripted"))
        }
        fn step_aside(&mut self) -> Result<(), String> {
            self.steps.push("step aside".into());
            self.refuse_aside.clone().map_or(Ok(()), Err)
        }
        fn come_back(&mut self) {
            self.steps.push("come back".into());
        }
        fn hand_over_name(&mut self) -> bool {
            self.steps.push("hand over name".into());
            self.name_free
        }
        fn take_back_name(&mut self) {
            self.steps.push("take back name".into());
        }
        fn forget_healthy(&mut self, version: Version) {
            self.steps.push(format!("forget healthy {version}"));
        }
        fn start_installed(&mut self) -> io::Result<()> {
            self.steps.push("start".into());
            self.started = self.clock;
            match self.behaves {
                Behaves::NeverStarts => Err(io::Error::other("no such file")),
                _ => Ok(()),
            }
        }
        fn reported_healthy(&mut self, _: Version) -> bool {
            matches!(self.behaves, Behaves::ReportsAfter(s) if self.seconds_running() >= s)
        }
        fn exited(&mut self) -> bool {
            matches!(self.behaves, Behaves::DiesAfter(s) if self.seconds_running() >= s)
        }
        fn stop_installed(&mut self) {
            self.steps.push("stop".into());
        }
        fn mark_bad(&mut self, version: Version) -> io::Result<()> {
            self.steps.push(format!("mark bad {version}"));
            self.bad.push(version);
            Ok(())
        }
        fn now(&mut self) -> Instant {
            self.clock
        }
        fn pause(&mut self) {
            self.clock += Duration::from_secs(1);
        }
    }

    fn applied(fake: &mut Fake) -> Ended {
        apply(fake, &staged(), version("0.7.0"), false)
    }

    const NEW: &str = "install 0.8.0 over 0.7.0";
    const PREVIOUS: &str = "roll back to 0.7.0";

    #[test]
    fn a_healthy_new_version_takes_over() {
        let mut fake = Fake::new(&[0], Behaves::ReportsAfter(5));
        assert_eq!(applied(&mut fake), Ended::Healthy(version("0.8.0")));
        assert_eq!(
            fake.steps,
            [NEW, "forget healthy 0.8.0", "step aside", "hand over name", "start"]
        );
        assert!(fake.bad.is_empty());
    }

    #[test]
    fn a_dismissed_prompt_changes_nothing() {
        let mut fake = Fake::new(&[126], Behaves::ReportsAfter(0));
        assert_eq!(applied(&mut fake), Ended::Cancelled);
        assert_eq!(fake.steps, [NEW]);
    }

    #[test]
    fn a_refused_authorisation_changes_nothing() {
        let mut fake = Fake::new(&[127], Behaves::ReportsAfter(0));
        assert_eq!(applied(&mut fake), Ended::NotAuthorised);
        assert_eq!(fake.steps, [NEW]);
    }

    #[test]
    fn a_package_root_refuses_is_said_and_nothing_starts() {
        let mut fake = Fake::new(&[Applied::Unverified as i32], Behaves::ReportsAfter(0));
        assert_eq!(
            applied(&mut fake),
            Ended::Refused("The staged package failed verification".into())
        );
        assert_eq!(fake.steps, [NEW]);
    }

    #[test]
    fn a_version_that_dies_before_reporting_is_rolled_back_and_never_offered_again() {
        let mut fake = Fake::new(&[0, 0], Behaves::DiesAfter(2));
        assert_eq!(applied(&mut fake), Ended::RolledBack(version("0.8.0")));
        assert_eq!(
            fake.steps,
            [
                NEW,
                "forget healthy 0.8.0",
                "step aside",
                "hand over name",
                "start",
                "stop",
                "forget healthy 0.8.0",
                "mark bad 0.8.0",
                PREVIOUS
            ]
        );
        assert_eq!(fake.bad, [version("0.8.0")]);
    }

    #[test]
    fn a_version_silent_for_the_whole_budget_is_rolled_back() {
        let mut fake = Fake::new(&[0, 0], Behaves::StaysSilent);
        assert_eq!(applied(&mut fake), Ended::RolledBack(version("0.8.0")));
        assert!(fake.seconds_running() >= Watch::BUDGET.as_secs());
        assert_eq!(fake.steps.last().map(String::as_str), Some(PREVIOUS));
    }

    #[test]
    fn a_version_that_cannot_even_start_is_rolled_back() {
        let mut fake = Fake::new(&[0, 0], Behaves::NeverStarts);
        assert_eq!(applied(&mut fake), Ended::RolledBack(version("0.8.0")));
        assert_eq!(fake.bad, [version("0.8.0")]);
    }

    #[test]
    fn a_report_after_the_budget_is_too_late() {
        let mut fake = Fake::new(&[0, 0], Behaves::ReportsAfter(Watch::BUDGET.as_secs() + 1));
        assert_eq!(applied(&mut fake), Ended::RolledBack(version("0.8.0")));
    }

    #[test]
    fn a_cancelled_rollback_keeps_this_process_and_still_marks_the_version_bad() {
        let mut fake = Fake::new(&[0, 126], Behaves::DiesAfter(0));
        assert!(matches!(applied(&mut fake), Ended::RollbackFailed(v, _) if v == version("0.8.0")));
        assert_eq!(fake.bad, [version("0.8.0")]);
        assert_eq!(fake.steps[fake.steps.len() - 2..], ["take back name", "come back"]);
    }

    #[test]
    fn a_dictation_that_started_during_the_prompt_postpones_and_keeps_everything() {
        let mut fake = Fake::new(&[0], Behaves::ReportsAfter(0));
        fake.refuse_aside = Some("Finish dictating, then restart to update".into());

        let ended = applied(&mut fake);

        assert_eq!(
            ended,
            Ended::Postponed(version("0.8.0"), "Finish dictating, then restart to update".into())
        );
        assert_eq!(fake.steps, [NEW, "forget healthy 0.8.0", "step aside", "come back"]);
        assert!(fake.bad.is_empty());
    }

    #[test]
    fn a_name_that_cannot_be_handed_over_starts_nothing_and_marks_nothing_bad() {
        let mut fake = Fake::new(&[0], Behaves::ReportsAfter(0));
        fake.name_free = false;

        let ended = applied(&mut fake);

        assert!(matches!(ended, Ended::Postponed(v, _) if v == version("0.8.0")));
        assert!(!fake.steps.contains(&"start".to_owned()), "{:?}", fake.steps);
        assert_eq!(fake.steps.last().map(String::as_str), Some("come back"));
        assert!(fake.bad.is_empty());
    }

    #[test]
    fn a_postponed_update_starts_without_installing_again() {
        let mut fake = Fake::new(&[], Behaves::ReportsAfter(1));
        let ended = apply(&mut fake, &staged(), version("0.7.0"), true);

        assert_eq!(ended, Ended::Healthy(version("0.8.0")));
        assert!(!fake.steps.iter().any(|step| step.starts_with("install")), "{:?}", fake.steps);
    }

    #[test]
    fn going_back_can_be_tried_again_with_the_kept_package() {
        let mut fake = Fake::new(&[126], Behaves::StaysSilent);
        assert!(matches!(
            roll_back_again(&mut fake, version("0.8.0"), version("0.7.0")),
            Ended::RollbackFailed(..)
        ));
        assert_eq!(fake.steps, [PREVIOUS, "take back name", "come back"]);

        let mut fake = Fake::new(&[0], Behaves::StaysSilent);
        assert_eq!(
            roll_back_again(&mut fake, version("0.8.0"), version("0.7.0")),
            Ended::RolledBack(version("0.8.0"))
        );
        assert_eq!(fake.steps, [PREVIOUS]);
    }

    #[test]
    fn no_second_tray_icon_shows_while_the_new_version_is_watched() {
        for behaves in [Behaves::ReportsAfter(3), Behaves::DiesAfter(3), Behaves::StaysSilent] {
            let mut fake = Fake::new(&[0, 126], behaves);
            applied(&mut fake);
            let aside = fake.steps.iter().position(|step| step == "step aside").unwrap();
            let start = fake.steps.iter().position(|step| step == "start").unwrap();
            assert!(aside < start, "{:?}", fake.steps);
        }
    }

    #[test]
    fn going_back_is_pacman_on_the_root_owned_copy() {
        let command: Vec<String> = rollback_command(version("0.7.0"))
            .into_iter()
            .map(|part| part.into_string().unwrap())
            .collect();
        assert_eq!(
            command,
            [
                "/usr/bin/pkexec",
                "/usr/bin/pacman",
                "-U",
                "--noconfirm",
                "/var/cache/kavverna/rollback/rollback-0.7.0.pkg.tar.zst"
            ]
        );
    }

    #[test]
    fn installing_hands_root_both_staged_packages_and_their_versions() {
        let command: Vec<String> = install_command(&staged(), version("0.7.0"))
            .into_iter()
            .map(|part| part.into_string().unwrap())
            .collect();
        assert_eq!(
            command,
            [
                "/usr/bin/pkexec",
                INSTALLED_BINARY,
                apply_update::FLAG,
                "/cache/updates/0.8.0/kavverna-x86_64.pkg.tar.zst",
                "/cache/updates/0.8.0/kavverna-x86_64.pkg.tar.zst.minisig",
                "0.8.0",
                "/cache/updates/0.7.0/kavverna-x86_64.pkg.tar.zst",
                "/cache/updates/0.7.0/kavverna-x86_64.pkg.tar.zst.minisig",
                "0.7.0",
            ]
        );
    }

    #[test]
    fn only_a_newer_release_that_never_failed_is_staged() {
        let (current, latest) = (version("0.7.0"), version("0.8.0"));
        assert_eq!(judge(current, current, false, None), Found::UpToDate);
        assert_eq!(judge(latest, current, false, None), Found::UpToDate);
        assert_eq!(judge(current, latest, true, None), Found::FailedBefore(latest));
        assert_eq!(judge(current, latest, true, Some(latest)), Found::FailedBefore(latest));
        assert_eq!(judge(current, latest, false, Some(latest)), Found::Offered(latest));
        assert_eq!(judge(current, latest, false, Some(version("0.7.5"))), Found::Stage(latest));
        assert_eq!(judge(current, latest, false, None), Found::Stage(latest));
    }

    #[test]
    fn a_running_version_released_unsigned_says_it_cannot_update_itself() {
        let current = version("0.6.0");
        let said = told(&UpdateError::Unsigned(current), current);
        assert!(said.contains("cannot update itself"), "{said}");
        assert_eq!(told(&UpdateError::Unsigned(version("0.8.0")), current), "0.8.0 is not signed");
    }

    #[test]
    fn a_dictation_under_way_holds_the_update_back() {
        for phase in [Phase::Loading, Phase::Listening, Phase::Thinking] {
            assert!(dictating(phase), "{phase:?}");
        }
        for phase in [Phase::Off, Phase::Idle, Phase::Pasted, Phase::Copied, Phase::Failed] {
            assert!(!dictating(phase), "{phase:?}");
        }
    }

    #[test]
    fn only_a_pacman_install_of_the_packaged_binary_offers_updates() {
        let local = tempfile::tempdir().unwrap();
        let installed = Some(Path::new(INSTALLED_BINARY));
        assert!(!pacman_install_in(installed, local.path()));

        let folder = local.path().join("kavverna-git-0.9.0-1");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("desc"), "%NAME%\nkavverna-git\n\n%VERSION%\n0.9.0-1\n").unwrap();
        assert!(!pacman_install_in(installed, local.path()), "another package sharing the prefix");

        let folder = local.path().join("kavverna-0.7.0-1");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("desc"), "%NAME%\nkavverna\n\n%VERSION%\n0.7.0-1\n").unwrap();
        assert!(pacman_install_in(installed, local.path()));
        assert!(!pacman_install_in(
            Some(Path::new("/home/someone/.local/bin/kavverna-shell")),
            local.path()
        ));
        assert!(!pacman_install_in(None, local.path()));
        assert!(!pacman_install_in(installed, &local.path().join("missing")));
    }

    #[test]
    fn checking_is_off_by_default_and_never_runs_outside_a_pacman_install() {
        let prefs = Preferences::load_from("/nonexistent/kavverna-test/settings.json");
        assert!(!switched_on_in(&prefs));
        assert!(!runs(switched_on_in(&prefs), true));

        let mut prefs = prefs;
        prefs.set_bool(settings::UPDATES_ENABLED, true);
        assert!(runs(switched_on_in(&prefs), true));
        assert!(!runs(switched_on_in(&prefs), false));
    }

    /// Leaves 0.7.0 and 0.8.0 staged in `cache`, signed by a fresh key, and returns that key.
    fn stage_signed(cache: &Path) -> String {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        for (number, bytes) in [("0.7.0", &b"old"[..]), ("0.8.0", &b"new"[..])] {
            let dir = cache.join("updates").join(number);
            fs::create_dir_all(&dir).unwrap();
            let package = dir.join("kavverna-x86_64.pkg.tar.zst");
            fs::write(&package, bytes).unwrap();
            let comment = format!("kavverna {number} x86_64");
            let signed = minisign::sign(
                Some(&keys.pk),
                &keys.sk,
                std::io::Cursor::new(bytes),
                Some(&comment),
                None,
            )
            .unwrap();
            fs::write(staging::signature_of(&package), signed.into_string()).unwrap();
        }
        keys.pk.to_base64()
    }

    #[test]
    fn a_staged_release_is_offered_again_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let key = stage_signed(dir.path());
        let record = UpdateRecord::load(dir.path().join("updates.json")).unwrap();

        let offered = restored(Some(&record), dir.path(), version("0.7.0"), &key);
        assert_eq!(offered.map(|staged| staged.version), Some(version("0.8.0")));
    }

    #[test]
    fn a_version_that_failed_is_never_offered_again() {
        let dir = tempfile::tempdir().unwrap();
        let key = stage_signed(dir.path());
        let path = dir.path().join("updates.json");
        UpdateRecord::load(&path).unwrap().mark_bad(version("0.8.0")).unwrap();
        let record = UpdateRecord::load(&path).unwrap();

        assert_eq!(restored(Some(&record), dir.path(), version("0.7.0"), &key), None);
        assert_eq!(
            judge(version("0.7.0"), version("0.8.0"), record.is_bad(version("0.8.0")), None),
            Found::FailedBefore(version("0.8.0"))
        );
    }

    #[test]
    fn an_unreadable_record_offers_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let key = stage_signed(dir.path());
        let path = dir.path().join("updates.json");
        fs::write(&path, "{ not json").unwrap();
        let record = UpdateRecord::load(&path);

        assert!(record.is_err());
        assert_eq!(restored(record.as_ref().ok(), dir.path(), version("0.7.0"), &key), None);
        assert_eq!(told(&record.unwrap_err(), version("0.7.0")), "Update record unreadable");
    }

    #[test]
    fn the_running_version_is_the_workspace_version() {
        assert_eq!(current().to_string(), env!("CARGO_PKG_VERSION"));
    }
}
