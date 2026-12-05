//! What the quick toggles press: dark mode, night light, the screen lock and screens off.

use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    #[error("no session bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("{0}")]
    File(#[from] io::Error),
    #[error("plasma-apply-lookandfeel did not apply {0}")]
    LookAndFeel(String),
}

const NIGHT_GROUP: &str = "NightColor";
/// The keys the night light button writes, named as `nightlightsettings.kcfg` names them.
const NIGHT_KEYS: [&str; 3] = ["Active", "Mode", "NightTemperature"];
const WARM: [(&str, &str); 3] =
    [("Active", "true"), ("Mode", "Constant"), ("NightTemperature", "4500")];

/// `$XDG_CONFIG_HOME`, where Plasma keeps `kdeglobals` and `kwinrc`.
pub fn config_root() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"),
    }
}

fn group_header(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']')
}

fn key_of(line: &str) -> Option<&str> {
    let (key, _) = line.split_once('=')?;
    let key = key.trim();
    (!key.is_empty() && !key.starts_with('#')).then_some(key)
}

/// The value of `key` in `[group]`, as KConfig would read it from this one file.
pub(crate) fn value_in(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    let mut found = None;
    for line in text.lines() {
        if let Some(name) = group_header(line) {
            inside = name == group;
        } else if inside && key_of(line) == Some(key) {
            found = line.split_once('=').map(|(_, value)| value.trim().to_owned());
        }
    }
    found
}

/// `text` with each key of `[group]` set, or removed for `None`. Every other byte is kept, so a
/// file the desktop owns comes back exactly as it was apart from the lines asked for.
pub(crate) fn with_values(text: &str, group: &str, changes: &[(&str, Option<&str>)]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    let mut first = false;
    let mut seen = false;
    let mut insert_at = None;
    let mut done = vec![false; changes.len()];

    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if let Some(name) = group_header(bare) {
            inside = name == group;
            first = inside && !seen;
            seen |= inside;
            out.push(line.to_owned());
            if first {
                insert_at = Some(out.len());
            }
            continue;
        }
        if inside && let Some(at) = changes.iter().position(|(key, _)| key_of(bare) == Some(*key)) {
            done[at] = true;
            let (key, value) = changes[at];
            match value {
                Some(value) => out.push(format!("{key}={value}{}", &line[bare.len()..])),
                None => continue,
            }
        } else {
            out.push(line.to_owned());
        }
        if first && !bare.trim().is_empty() {
            insert_at = Some(out.len());
        }
    }

    let pending: Vec<String> = changes
        .iter()
        .zip(&done)
        .filter(|(_, done)| !**done)
        .filter_map(|((key, value), _)| value.map(|value| format!("{key}={value}{eol}")))
        .collect();
    if pending.is_empty() {
        return out.concat();
    }
    match insert_at {
        Some(at) => {
            if let Some(before) = out.get_mut(at.wrapping_sub(1))
                && !before.ends_with('\n')
            {
                before.push_str(eol);
            }
            out.splice(at..at, pending);
        }
        None => {
            if let Some(last) = out.last_mut() {
                if !last.ends_with('\n') {
                    last.push_str(eol);
                }
                out.push(eol.to_owned());
            }
            out.push(format!("[{group}]{eol}"));
            out.extend(pending);
        }
    }
    out.concat()
}

/// Same directory, same permissions, renamed over: a crash mid write leaves the old file.
fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut staging = target.clone().into_os_string();
    staging.push(".kavverna-new");
    let staging = PathBuf::from(staging);
    let mut file = std::fs::File::create(&staging)?;
    if let Ok(meta) = std::fs::metadata(&target) {
        file.set_permissions(meta.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&staging, &target)
}

fn read_or_empty(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(err),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookAndFeel {
    pub current: Option<String>,
    pub light: String,
    pub dark: String,
}

impl LookAndFeel {
    pub fn is_dark(&self) -> bool {
        self.current.as_deref().is_some_and(|current| {
            current == self.dark
                || (current != self.light && current.to_lowercase().contains("dark"))
        })
    }
}

pub fn look_and_feel_in(config_root: &Path) -> LookAndFeel {
    let text = read_or_empty(&config_root.join("kdeglobals")).unwrap_or_default();
    LookAndFeel {
        current: value_in(&text, "KDE", "LookAndFeelPackage"),
        light: value_in(&text, "KDE", "DefaultLightLookAndFeel")
            .unwrap_or_else(|| "org.kde.breeze.desktop".to_owned()),
        dark: value_in(&text, "KDE", "DefaultDarkLookAndFeel")
            .unwrap_or_else(|| "org.kde.breezedark.desktop".to_owned()),
    }
}

pub fn dark() -> bool {
    look_and_feel_in(&config_root()).is_dark()
}

/// By its fixed path, so nothing earlier on PATH can stand in for it.
const LOOK_AND_FEEL_TOOL: &str = "/usr/bin/plasma-apply-lookandfeel";

/// The name comes from kdeglobals, which anything running as the user can write: one that would
/// read as an option, or as a path to some other package, is not passed on.
pub(crate) fn is_package_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.contains('/')
}

/// Plasma's own tool, the one program Kavverna runs: a global theme touches colours, cursors,
/// splash and window decorations, and only Plasma knows how to apply all of them together.
pub fn set_dark(on: bool) -> Result<(), DesktopError> {
    let look = look_and_feel_in(&config_root());
    let package = if on { look.dark } else { look.light };
    if !is_package_name(&package) {
        return Err(DesktopError::LookAndFeel(package));
    }
    let status = std::process::Command::new(LOOK_AND_FEEL_TOOL)
        .args(["-a", &package])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()?;
    if status.success() { Ok(()) } else { Err(DesktopError::LookAndFeel(package)) }
}

#[zbus::proxy(
    interface = "org.freedesktop.ScreenSaver",
    default_service = "org.freedesktop.ScreenSaver",
    default_path = "/ScreenSaver"
)]
trait ScreenLock {
    fn lock(&self) -> zbus::Result<()>;
}

pub async fn lock_screen() -> Result<(), DesktopError> {
    let connection = zbus::Connection::session().await?;
    ScreenLockProxy::new(&connection).await?.lock().await?;
    Ok(())
}

#[zbus::proxy(
    interface = "org.kde.kglobalaccel.Component",
    default_service = "org.kde.kglobalaccel"
)]
trait ShortcutComponent {
    #[zbus(name = "invokeShortcut")]
    fn invoke_shortcut(&self, action: &str) -> zbus::Result<()>;
}

/// PowerDevil's own shortcut, so the screens go dark exactly as its key would put them.
pub async fn screens_off() -> Result<(), DesktopError> {
    let connection = zbus::Connection::session().await?;
    ShortcutComponentProxy::builder(&connection)
        .path("/component/org_kde_powerdevil")?
        .build()
        .await?
        .invoke_shortcut("Turn Off Screen")
        .await?;
    Ok(())
}

#[zbus::proxy(
    interface = "org.kde.KWin.NightLight",
    default_service = "org.kde.KWin",
    default_path = "/org/kde/KWin/NightLight"
)]
trait KWinNightLight {
    // KWin spells these in lower case, which the macro would not derive from the Rust name.
    #[zbus(name = "inhibit")]
    fn inhibit(&self) -> zbus::Result<u32>;
    #[zbus(name = "uninhibit")]
    fn uninhibit(&self, cookie: u32) -> zbus::Result<()>;
    #[zbus(property, name = "available")]
    fn available(&self) -> zbus::Result<bool>;
    #[zbus(property, name = "running")]
    fn running(&self) -> zbus::Result<bool>;
    #[zbus(property, name = "daylight")]
    fn daylight(&self) -> zbus::Result<bool>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NightLight {
    pub available: bool,
    /// Warm right now, or warmed by this button and waiting to be put back.
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NightStep {
    /// Lets a schedule this button held back run again.
    Release,
    /// Remembers the night light settings, then writes Constant at 4500 K.
    Warm,
    /// Puts back the settings remembered by `Warm`.
    Restore,
    /// Holds back a night light that is warm by its own schedule.
    HoldBack,
}

/// D18: on means warm now, whatever the schedule or the hour, and off puts back exactly what
/// was there. `warm_now` is KWin's running and not in daylight.
pub fn night_step(on: bool, held: bool, remembered: bool, warm_now: bool) -> Option<NightStep> {
    match (on, held, remembered, warm_now) {
        (true, true, _, _) => Some(NightStep::Release),
        (true, false, _, true) => None,
        (true, false, _, false) => Some(NightStep::Warm),
        (false, _, true, _) => Some(NightStep::Restore),
        (false, _, false, true) => Some(NightStep::HoldBack),
        (false, _, false, false) => None,
    }
}

/// The `[NightColor]` lines the button is about to change, one `Key=Value` per line, a key that
/// was absent left out so restoring removes it again.
pub(crate) fn remembered_from(kwinrc: &str) -> String {
    let had_group = kwinrc.lines().any(|line| group_header(line) == Some(NIGHT_GROUP));
    let header = if had_group { format!("[{NIGHT_GROUP}]\n") } else { String::new() };
    header
        + &NIGHT_KEYS
            .iter()
            .filter_map(|key| {
                value_in(kwinrc, NIGHT_GROUP, key).map(|value| format!("{key}={value}\n"))
            })
            .collect::<String>()
}

/// `text` without `[group]` when nothing but blank lines is left in it, together with the blank
/// line that was written before it.
pub(crate) fn without_empty_group(text: &str, group: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let blank = |line: &str| line.trim().is_empty();
    let Some(start) = lines.iter().position(|line| group_header(line) == Some(group)) else {
        return text.to_owned();
    };
    let end = lines[start + 1..]
        .iter()
        .position(|line| group_header(line).is_some())
        .map_or(lines.len(), |at| start + 1 + at);
    if !lines[start + 1..end].iter().all(|line| blank(line)) {
        return text.to_owned();
    }
    let from =
        if end == lines.len() && start > 0 && blank(lines[start - 1]) { start - 1 } else { start };
    lines[..from].iter().chain(&lines[end..]).copied().collect()
}

/// Whether `[NightColor]` still holds what the button wrote. Anything else means somebody changed
/// night light since, and those settings are theirs, not Kavverna's to put back.
pub(crate) fn still_warmed(kwinrc: &str) -> bool {
    WARM.iter().all(|(key, value)| value_in(kwinrc, NIGHT_GROUP, key).as_deref() == Some(*value))
}

pub(crate) fn warmed(kwinrc: &str) -> String {
    let changes: Vec<_> = WARM.iter().map(|(key, value)| (*key, Some(*value))).collect();
    with_values(kwinrc, NIGHT_GROUP, &changes)
}

pub(crate) fn restored(kwinrc: &str, remembered: &str) -> String {
    let values: HashMap<&str, &str> = remembered
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
    let changes: Vec<_> = NIGHT_KEYS.iter().map(|key| (*key, values.get(key).copied())).collect();
    let back = with_values(kwinrc, NIGHT_GROUP, &changes);
    let had_group = remembered.lines().any(|line| group_header(line) == Some(NIGHT_GROUP));
    if had_group { back } else { without_empty_group(&back, NIGHT_GROUP) }
}

/// Night light as the button drives it. KWin drops an inhibition when the connection that asked
/// for it closes, so the hold keeps its own connection open for as long as it lasts.
pub struct NightLightControl {
    config_root: PathBuf,
    record: PathBuf,
    hold: Option<(zbus::Connection, u32)>,
}

impl NightLightControl {
    /// `record` survives a restart, so a warm night light set before it can still be put back.
    pub fn new(config_root: PathBuf, record: PathBuf) -> Self {
        Self { config_root, record, hold: None }
    }

    /// A record whose warm settings were changed by somebody else is dropped, so off never writes
    /// over settings Kavverna did not write.
    fn remembered(&self) -> bool {
        if !self.record.exists() {
            return false;
        }
        let kwinrc = read_or_empty(&self.config_root.join("kwinrc")).unwrap_or_default();
        if still_warmed(&kwinrc) {
            return true;
        }
        tracing::info!("night light changed elsewhere, its earlier settings are no longer ours");
        if let Err(err) = std::fs::remove_file(&self.record) {
            tracing::warn!(%err, "the night light record could not be dropped");
        }
        false
    }

    async fn proxy(connection: &zbus::Connection) -> zbus::Result<KWinNightLightProxy<'static>> {
        KWinNightLightProxy::builder(connection)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
    }

    async fn reading(&self) -> zbus::Result<(bool, bool)> {
        let connection = zbus::Connection::session().await?;
        let light = Self::proxy(&connection).await?;
        let warm_now = light.running().await? && !light.daylight().await?;
        Ok((light.available().await?, warm_now))
    }

    pub async fn read(&self) -> NightLight {
        match self.reading().await {
            Ok((available, warm_now)) => {
                NightLight { available, on: self.remembered() || warm_now }
            }
            Err(err) => {
                tracing::debug!(%err, "night light unreadable");
                NightLight::default()
            }
        }
    }

    pub async fn set(&mut self, on: bool) -> Result<(), DesktopError> {
        let (_, warm_now) = self.reading().await?;
        let step = night_step(on, self.hold.is_some(), self.remembered(), warm_now);
        tracing::info!(on, ?step, "night light");
        match step {
            None => Ok(()),
            Some(NightStep::Release) => {
                if let Some((connection, cookie)) = self.hold.take() {
                    Self::proxy(&connection).await?.uninhibit(cookie).await?;
                }
                Ok(())
            }
            Some(NightStep::HoldBack) => {
                let connection = zbus::Connection::session().await?;
                let cookie = Self::proxy(&connection).await?.inhibit().await?;
                self.hold = Some((connection, cookie));
                Ok(())
            }
            Some(NightStep::Warm) => {
                let kwinrc = self.config_root.join("kwinrc");
                let text = read_or_empty(&kwinrc)?;
                // Written before kwinrc is touched, and never over an earlier record, which holds
                // what was there before Kavverna first warmed the screen.
                if !self.remembered() {
                    if let Some(dir) = self.record.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    replace_file(&self.record, &remembered_from(&text))?;
                }
                replace_file(&kwinrc, &warmed(&text))?;
                announce_night_light_change().await
            }
            Some(NightStep::Restore) => {
                self.hold = None;
                let kwinrc = self.config_root.join("kwinrc");
                let text = read_or_empty(&kwinrc)?;
                let remembered = std::fs::read_to_string(&self.record)?;
                replace_file(&kwinrc, &restored(&text, &remembered))?;
                std::fs::remove_file(&self.record)?;
                announce_night_light_change().await
            }
        }
    }
}

/// KWin's night light rereads its settings on KConfig's change notice for `kwinrc`, not on
/// `/KWin reconfigure`, so a file written by hand is announced the way KConfig would announce it.
async fn announce_night_light_change() -> Result<(), DesktopError> {
    let connection = zbus::Connection::session().await?;
    let keys: Vec<Vec<u8>> = NIGHT_KEYS.iter().map(|key| key.as_bytes().to_vec()).collect();
    let changed = HashMap::from([(NIGHT_GROUP.to_owned(), keys)]);
    connection
        .emit_signal(
            None::<zbus::names::BusName<'_>>,
            "/kwinrc",
            "org.kde.kconfig.notify",
            "ConfigChanged",
            &(changed,),
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The author's own kwinrc around the group, which held only a temperature.
    const KWINRC: &str = "[Desktops]\nNumber=4\nRows=1\n\n[NightColor]\nNightTemperature=6000\n\n[Plugins]\nblurEnabled=true\nfadedesktopEnabled=true\n";

    #[test]
    fn warming_writes_constant_at_4500_and_keeps_every_other_line() {
        let warm = warmed(KWINRC);
        assert_eq!(
            warm,
            "[Desktops]\nNumber=4\nRows=1\n\n[NightColor]\nNightTemperature=4500\nActive=true\nMode=Constant\n\n[Plugins]\nblurEnabled=true\nfadedesktopEnabled=true\n"
        );
    }

    #[test]
    fn restoring_puts_back_the_temperature_and_removes_what_was_absent() {
        let remembered = remembered_from(KWINRC);
        assert_eq!(remembered, "[NightColor]\nNightTemperature=6000\n");
        assert_eq!(restored(&warmed(KWINRC), &remembered), KWINRC);
    }

    #[test]
    fn a_kwinrc_with_no_night_light_group_gets_one_and_loses_it_again() {
        let plain = "[Plugins]\nblurEnabled=true";
        let remembered = remembered_from(plain);
        assert_eq!(remembered, "");

        let warm = warmed(plain);
        assert_eq!(
            warm,
            "[Plugins]\nblurEnabled=true\n\n[NightColor]\nActive=true\nMode=Constant\nNightTemperature=4500\n"
        );
        assert_eq!(value_in(&warm, "NightColor", "Mode").as_deref(), Some("Constant"));

        let back = restored(&warm, &remembered);
        assert_eq!(back, "[Plugins]\nblurEnabled=true\n", "no empty group is left behind");

        let ended = "[Desktops]\nNumber=4\n\n[Plugins]\nblurEnabled=true\n";
        assert_eq!(restored(&warmed(ended), &remembered_from(ended)), ended);
    }

    #[test]
    fn an_empty_group_the_person_had_is_kept() {
        let text = "[NightColor]\n\n[Plugins]\nblurEnabled=true\n";
        assert_eq!(restored(&warmed(text), &remembered_from(text)), text);
    }

    #[test]
    fn a_crlf_file_stays_crlf() {
        let text = "[Plugins]\r\nblurEnabled=true\r\n";
        let warm = warmed(text);
        assert!(!warm.replace("\r\n", "").contains('\n'), "{warm:?}");
        assert_eq!(restored(&warm, &remembered_from(text)), text);

        let grouped = "[NightColor]\r\nNightTemperature=6000\r\n";
        assert_eq!(
            warmed(grouped),
            "[NightColor]\r\nNightTemperature=4500\r\nActive=true\r\nMode=Constant\r\n"
        );
    }

    #[test]
    fn only_a_plain_package_name_reaches_the_tool() {
        assert!(is_package_name("org.kde.breezedark.desktop"));
        assert!(!is_package_name("--resetLayout"));
        assert!(!is_package_name("-a"));
        assert!(!is_package_name("/home/someone/evil"));
        assert!(!is_package_name("../evil"));
        assert!(!is_package_name(""));
    }

    #[test]
    fn a_full_schedule_comes_back_as_it_was() {
        let scheduled = "[NightColor]\r\nActive=true\r\nMode=DarkLight\r\nNightTemperature=3800\r\nDayTemperature=6200\r\n[Xwayland]\r\nScale=1\r\n";
        let remembered = remembered_from(scheduled);
        let warm = warmed(scheduled);
        assert_eq!(value_in(&warm, "NightColor", "NightTemperature").as_deref(), Some("4500"));
        assert_eq!(value_in(&warm, "NightColor", "DayTemperature").as_deref(), Some("6200"));
        assert_eq!(restored(&warm, &remembered), scheduled);
    }

    #[test]
    fn a_nested_group_of_the_same_name_is_not_the_group() {
        let text = "[NightColor][Extra]\nMode=Other\n";
        assert_eq!(value_in(text, "NightColor", "Mode"), None);
        assert!(warmed(text).starts_with("[NightColor][Extra]\nMode=Other\n\n[NightColor]\n"));
    }

    #[test]
    fn the_night_light_button_follows_d18() {
        use NightStep::*;
        // (on, held, remembered, warm now)
        let table = [
            // Never set up, or a schedule that is on but in daylight: neither is warm now.
            ((true, false, false, false), Some(Warm)),
            ((true, false, false, true), None),
            ((true, true, false, false), Some(Release)),
            ((false, false, true, true), Some(Restore)),
            ((false, false, true, false), Some(Restore)),
            ((false, false, false, true), Some(HoldBack)),
            ((false, false, false, false), None),
            ((false, true, false, false), None),
        ];
        for ((on, held, remembered, warm), wanted) in table {
            assert_eq!(
                night_step(on, held, remembered, warm),
                wanted,
                "{on} {held} {remembered} {warm}"
            );
        }
    }

    #[test]
    fn only_the_values_the_button_wrote_count_as_still_warm() {
        assert!(still_warmed(&warmed(KWINRC)));
        assert!(!still_warmed(KWINRC));
        let changed =
            with_values(&warmed(KWINRC), "NightColor", &[("NightTemperature", Some("3800"))]);
        assert!(!still_warmed(&changed));
        let scheduled = with_values(&warmed(KWINRC), "NightColor", &[("Mode", Some("DarkLight"))]);
        assert!(!still_warmed(&scheduled));
    }

    #[test]
    fn a_record_outlived_by_a_change_in_system_settings_is_dropped() {
        let root = tempfile::tempdir().unwrap();
        let record = root.path().join("state").join("night-light-before.ini");
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(&record, remembered_from(KWINRC)).unwrap();
        std::fs::write(root.path().join("kwinrc"), warmed(KWINRC)).unwrap();
        let control = NightLightControl::new(root.path().to_path_buf(), record.clone());
        assert!(control.remembered(), "still what the button wrote");

        let theirs =
            with_values(&warmed(KWINRC), "NightColor", &[("NightTemperature", Some("3800"))]);
        std::fs::write(root.path().join("kwinrc"), &theirs).unwrap();
        assert!(!control.remembered());
        assert!(!record.exists(), "the record goes, so off cannot write over their choice");
        assert_eq!(std::fs::read_to_string(root.path().join("kwinrc")).unwrap(), theirs);
    }

    fn kdeglobals(text: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("kdeglobals"), text).unwrap();
        root
    }

    #[test]
    fn breeze_dark_is_dark_and_breeze_is_not() {
        let root = kdeglobals(
            "[KDE]\nLookAndFeelPackage=org.kde.breezedark.desktop\nwidgetStyle=Klassy\n",
        );
        let look = look_and_feel_in(root.path());
        assert_eq!(look.light, "org.kde.breeze.desktop");
        assert_eq!(look.dark, "org.kde.breezedark.desktop");
        assert!(look.is_dark());

        let root = kdeglobals("[KDE]\nLookAndFeelPackage=org.kde.breeze.desktop\n");
        assert!(!look_and_feel_in(root.path()).is_dark());
    }

    #[test]
    fn the_pair_comes_from_the_desktop_when_it_names_one() {
        let root = kdeglobals(
            "[General]\nColorScheme=Nordic\n\n[KDE]\nDefaultDarkLookAndFeel=com.example.night.desktop\nDefaultLightLookAndFeel=com.example.day.desktop\nLookAndFeelPackage=com.example.night.desktop\n",
        );
        let look = look_and_feel_in(root.path());
        assert_eq!(look.light, "com.example.day.desktop");
        assert_eq!(look.dark, "com.example.night.desktop");
        assert!(look.is_dark());
    }

    #[test]
    fn no_kdeglobals_reads_as_light_breeze() {
        let root = tempfile::tempdir().unwrap();
        let look = look_and_feel_in(root.path());
        assert_eq!(look.current, None);
        assert!(!look.is_dark());
    }

    #[test]
    fn a_replaced_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("kwinrc");
        std::fs::write(&path, KWINRC).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        replace_file(&path, &warmed(KWINRC)).unwrap();

        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), warmed(KWINRC));
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
