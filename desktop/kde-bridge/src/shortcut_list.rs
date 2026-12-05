//! Every global shortcut KGlobalAccel knows, for the shortcut guide. Read only.

use crate::shortcuts::{ALT, CONTROL, META, SHIFT};
use zbus::zvariant::OwnedObjectPath;

const KEYPAD: i32 = 0x2000_0000;
const MODIFIERS: i32 = SHIFT | CONTROL | ALT | META | KEYPAD;
const UNKNOWN_KEY: i32 = 0x01ff_ffff;
/// Kavverna's own component name, which is not translated where the friendly name is.
const OURS: &str = "kavverna";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub action: String,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub component: String,
    pub entries: Vec<Entry>,
}

/// One row of `allShortcutInfos`: action id, action name, component id, component name, context
/// id, context name, keys, default keys.
pub type ShortcutInfo = (String, String, String, String, String, String, Vec<i32>, Vec<i32>);

#[zbus::proxy(
    interface = "org.kde.KGlobalAccel",
    default_service = "org.kde.kglobalaccel",
    default_path = "/kglobalaccel"
)]
trait Registry {
    #[zbus(name = "allComponents")]
    fn all_components(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[zbus::proxy(
    interface = "org.kde.kglobalaccel.Component",
    default_service = "org.kde.kglobalaccel"
)]
trait Component {
    #[zbus(name = "allShortcutInfos")]
    fn all_shortcut_infos(&self) -> zbus::Result<Vec<ShortcutInfo>>;
}

/// Qt's own names for the keys that are not a printable character, in the words Plasma shows.
fn key_name(key: i32) -> Option<String> {
    let name = match key {
        0x20 => "Space",
        0x21..=0x7e => return char::from_u32(key as u32).map(String::from),
        0x0100_0000 => "Esc",
        0x0100_0001 => "Tab",
        0x0100_0002 => "Backtab",
        0x0100_0003 => "Backspace",
        0x0100_0004 => "Return",
        0x0100_0005 => "Enter",
        0x0100_0006 => "Ins",
        0x0100_0007 => "Del",
        0x0100_0008 => "Pause",
        0x0100_0009 => "Print",
        0x0100_000a => "SysReq",
        0x0100_000b => "Clear",
        0x0100_0010 => "Home",
        0x0100_0011 => "End",
        0x0100_0012 => "Left",
        0x0100_0013 => "Up",
        0x0100_0014 => "Right",
        0x0100_0015 => "Down",
        0x0100_0016 => "PgUp",
        0x0100_0017 => "PgDown",
        0x0100_0020 => "Shift",
        0x0100_0021 => "Ctrl",
        0x0100_0022 => "Meta",
        0x0100_0023 => "Alt",
        0x0100_0024 => "CapsLock",
        0x0100_0025 => "NumLock",
        0x0100_0026 => "ScrollLock",
        0x0100_0030..=0x0100_0052 => return Some(format!("F{}", key - 0x0100_0030 + 1)),
        0x0100_0055 => "Menu",
        0x0100_0058 => "Help",
        0x0100_0061 => "Back",
        0x0100_0062 => "Forward",
        0x0100_0063 => "Stop",
        0x0100_0064 => "Refresh",
        0x0100_0070 => "Volume Down",
        0x0100_0071 => "Volume Mute",
        0x0100_0072 => "Volume Up",
        0x0100_0080 => "Media Play",
        0x0100_0081 => "Media Stop",
        0x0100_0082 => "Media Previous",
        0x0100_0083 => "Media Next",
        0x0100_0084 => "Media Record",
        0x0100_0085 => "Media Pause",
        0x0100_0086 => "Toggle Media Play/Pause",
        0x0100_0090 => "Home Page",
        0x0100_0091 => "Favorites",
        0x0100_0092 => "Search",
        0x0100_0093 => "Standby",
        0x0100_00a0 => "Launch Mail",
        0x0100_00a1 => "Launch Media",
        0x0100_00a2..=0x0100_00ab => {
            return Some(format!("Launch ({})", key - 0x0100_00a2));
        }
        0x0100_00ac..=0x0100_00af => {
            return char::from_u32((b'A' as i32 + key - 0x0100_00ac) as u32)
                .map(|letter| format!("Launch ({letter})"));
        }
        0x0100_00b2 => "Monitor Brightness Up",
        0x0100_00b3 => "Monitor Brightness Down",
        0x0100_00b4 => "Keyboard Light On/Off",
        0x0100_00b5 => "Keyboard Brightness Up",
        0x0100_00b6 => "Keyboard Brightness Down",
        0x0100_00b7 => "Power Off",
        0x0100_00b8 => "Wake Up",
        0x0100_00b9 => "Eject",
        0x0100_00ba => "Screensaver",
        0x0100_00bb => "WWW",
        0x0100_00c5 => "Media Rewind",
        0x0100_00cb => "Calculator",
        0x0100_00d1 => "Display",
        0x0100_00d5 => "Explorer",
        0x0100_00f0 => "Terminal",
        0x0100_00f1 => "Tools",
        0x0100_00f6 => "Zoom In",
        0x0100_00f7 => "Zoom Out",
        0x0100_00fe => "Battery",
        0x0100_00ff => "Bluetooth",
        0x0100_0100 => "Wireless",
        0x0100_0102 => "Media Fast Forward",
        0x0100_0108 => "Hibernate",
        0x0100_010b => "Power Down",
        0x0100_010c => "Suspend",
        0x0100_0110 => "Touchpad Toggle",
        0x0100_0111 => "Touchpad On",
        0x0100_0112 => "Touchpad Off",
        0x0100_0113 => "Microphone Mute",
        0x0100_011d => "Microphone Volume Up",
        0x0100_011e => "Microphone Volume Down",
        0x0102_0004 => "Sleep",
        _ => return None,
    };
    Some(name.to_owned())
}

/// A key as Plasma writes it: modifiers in the order Meta, Ctrl, Alt, Shift, then the key. None
/// for the empty binding and for a key with no name.
pub fn describe(keys: i32) -> Option<String> {
    let key = keys & !MODIFIERS;
    if keys == 0 || key == UNKNOWN_KEY {
        return None;
    }
    let mut words: Vec<String> =
        [(META, "Meta"), (CONTROL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift")]
            .into_iter()
            .filter(|(bit, _)| keys & bit != 0)
            .map(|(_, word)| word.to_owned())
            .collect();
    if keys & KEYPAD != 0 {
        words.push("Num".to_owned());
    }
    words.push(key_name(key).unwrap_or_else(|| format!("0x{key:x}")));
    Some(words.join("+"))
}

/// One group per component that has a key bound, entries by name, Kavverna's group first and the
/// rest by name.
pub fn grouped(infos: impl IntoIterator<Item = ShortcutInfo>) -> Vec<Group> {
    let mut groups: Vec<(String, Group)> = Vec::new();
    for (action, action_name, component, component_name, _, _, keys, _) in infos {
        let keys: Vec<String> = keys.into_iter().filter_map(describe).collect();
        if keys.is_empty() {
            continue;
        }
        let entry =
            Entry { action: if action_name.is_empty() { action } else { action_name }, keys };
        match groups.iter_mut().find(|(id, _)| *id == component) {
            Some((_, group)) => group.entries.push(entry),
            None => {
                let name =
                    if component_name.is_empty() { component.clone() } else { component_name };
                groups.push((component, Group { component: name, entries: vec![entry] }));
            }
        }
    }
    for (_, group) in &mut groups {
        group.entries.sort_by_key(|entry| entry.action.to_lowercase());
    }
    groups.sort_by_key(|(id, group)| (id != OURS, group.component.to_lowercase()));
    groups.into_iter().map(|(_, group)| group).collect()
}

/// Every word of `query` has to appear in the group's name, the action's name or its keys. A
/// group whose name matches keeps all of its entries.
pub fn filtered(groups: &[Group], query: &str) -> Vec<Group> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return groups.to_vec();
    }
    groups
        .iter()
        .filter_map(|group| {
            let component = group.component.to_lowercase();
            let entries: Vec<Entry> = group
                .entries
                .iter()
                .filter(|entry| {
                    let text = format!("{component} {} {}", entry.action, entry.keys.join(" "))
                        .to_lowercase();
                    words.iter().all(|word| text.contains(word.as_str()))
                })
                .cloned()
                .collect();
            (!entries.is_empty()).then(|| Group { component: group.component.clone(), entries })
        })
        .collect()
}

/// Groups shared between `count` columns in order, each going to the shortest so far, so the
/// columns end at about the same height.
pub fn in_columns(groups: &[Group], count: usize) -> Vec<Vec<Group>> {
    let count = count.max(1);
    let mut columns: Vec<(usize, Vec<Group>)> = vec![(0, Vec::new()); count];
    for group in groups {
        let shortest =
            columns.iter_mut().min_by_key(|(height, _)| *height).expect("at least one column");
        // The heading counts as two rows.
        shortest.0 += group.entries.len() + 2;
        shortest.1.push(group.clone());
    }
    columns.into_iter().map(|(_, column)| column).collect()
}

/// Asks every component on each call, so a shortcut changed in System Settings shows at once.
pub async fn all() -> zbus::Result<Vec<Group>> {
    let connection = zbus::Connection::session().await?;
    let registry = RegistryProxy::new(&connection).await?;
    let mut infos = Vec::new();
    for path in registry.all_components().await? {
        let component = ComponentProxy::builder(&connection).path(path)?.build().await?;
        match component.all_shortcut_infos().await {
            Ok(found) => infos.extend(found),
            Err(err) => tracing::debug!(%err, "a shortcut component did not answer"),
        }
    }
    Ok(grouped(infos))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pairs read from this desktop: the integer KGlobalAccel answers and the text Plasma wrote
    /// for the same binding in kglobalshortcutsrc.
    #[test]
    fn keys_read_as_plasma_writes_them() {
        let table = [
            (0x1000_0048, "Meta+H"),
            (0x1000_004b, "Meta+K"),
            (0x0c00_004b, "Ctrl+Alt+K"),
            (0x0d00_0007, "Ctrl+Alt+Del"),
            (0x1200_0041, "Meta+Shift+A"),
            (0x1400_0041, "Meta+Ctrl+A"),
            (0x1700_0012, "Meta+Ctrl+Shift+Left"),
            (0x1800_004b, "Meta+Alt+K"),
            (0x1300_0000, "Meta+Shift+Esc"),
            (0x1100_0016, "Meta+PgUp"),
            (0x1100_0003, "Meta+Backspace"),
            (0x1000_002d, "Meta+-"),
            (0x1000_0030, "Meta+0"),
            (0x1000_0020, "Meta+Space"),
            (0x0900_0033, "Alt+F4"),
            (0x0500_003b, "Ctrl+F12"),
            (0x1100_0034, "Meta+F5"),
            (0x0100_0009, "Print"),
            (0x0300_0009, "Shift+Print"),
            (0x0100_0070, "Volume Down"),
            (0x0100_0071, "Volume Mute"),
            (0x0100_0072, "Volume Up"),
            (0x0300_0072, "Shift+Volume Up"),
            (0x0100_0080, "Media Play"),
            (0x0100_0083, "Media Next"),
            (0x0100_00c5, "Media Rewind"),
            (0x0100_0102, "Media Fast Forward"),
            (0x0100_00b2, "Monitor Brightness Up"),
            (0x0100_00b4, "Keyboard Light On/Off"),
            (0x0100_011d, "Microphone Volume Up"),
            (0x0100_0108, "Hibernate"),
            (0x0102_0004, "Sleep"),
            (0x0100_00ae, "Launch (C)"),
            (0x0100_0022, "Meta"),
        ];
        for (keys, words) in table {
            assert_eq!(describe(keys).as_deref(), Some(words), "{keys:#x}");
        }
    }

    #[test]
    fn an_empty_or_unknown_key_reads_as_nothing() {
        assert_eq!(describe(0), None);
        assert_eq!(describe(0x01ff_ffff), None);
    }

    #[test]
    fn a_key_with_no_name_still_shows_something() {
        assert_eq!(describe(META | 0x0100_0fff).as_deref(), Some("Meta+0x1000fff"));
    }

    fn info(
        action: &str,
        name: &str,
        component: &str,
        friendly: &str,
        keys: &[i32],
    ) -> ShortcutInfo {
        (
            action.to_owned(),
            name.to_owned(),
            component.to_owned(),
            friendly.to_owned(),
            "default".to_owned(),
            "Default Context".to_owned(),
            keys.to_vec(),
            Vec::new(),
        )
    }

    fn sample() -> Vec<Group> {
        grouped([
            info("Overview", "Toggle Overview", "kwin", "KWin", &[0x1000_0057]),
            info("Window Close", "Close Window", "kwin", "KWin", &[0x0900_0033]),
            info("Unbound", "Nothing here", "kwin", "KWin", &[0]),
            info("mute", "Mute", "kmix", "Audio Volume", &[0x0100_0071]),
            info("dictate", "Dictate", "kavverna", "Kavverna", &[0x1000_0048]),
            info("idle", "Idle action", "ActivityManager", "Activity Manager", &[]),
            info("_launch", "", "org.kde.konsole.desktop", "", &[0x0c00_0054]),
        ])
    }

    #[test]
    fn groups_come_kavverna_first_then_by_name_without_unbound_entries() {
        let groups = sample();
        let names: Vec<_> = groups.iter().map(|group| group.component.as_str()).collect();
        assert_eq!(names, ["Kavverna", "Audio Volume", "KWin", "org.kde.konsole.desktop"]);

        let kwin = &groups[2];
        assert_eq!(
            kwin.entries,
            [
                Entry { action: "Close Window".to_owned(), keys: vec!["Alt+F4".to_owned()] },
                Entry { action: "Toggle Overview".to_owned(), keys: vec!["Meta+W".to_owned()] },
            ]
        );
        assert_eq!(groups[3].entries[0].action, "_launch");
    }

    #[test]
    fn searching_matches_actions_keys_and_component_names() {
        let groups = sample();

        let found = filtered(&groups, "close");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entries.len(), 1);

        let found = filtered(&groups, "meta+w");
        assert_eq!(found[0].entries[0].action, "Toggle Overview");

        let found = filtered(&groups, "kwin");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].entries.len(), 2);

        assert_eq!(filtered(&groups, "  "), groups);
        assert!(filtered(&groups, "banana").is_empty());
        assert_eq!(filtered(&groups, "KWIN overview")[0].entries.len(), 1);
    }

    #[test]
    fn columns_end_at_about_the_same_height() {
        let groups = sample();
        let columns = in_columns(&groups, 3);
        assert_eq!(columns.len(), 3);
        assert_eq!(columns.iter().map(Vec::len).sum::<usize>(), groups.len());
        assert_eq!(columns[0][0].component, "Kavverna", "order is kept");
        assert_eq!(in_columns(&groups, 0).len(), 1);
    }
}
