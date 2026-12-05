//! Removable disks through UDisks2, on the system bus.

use std::collections::{BTreeMap, HashMap};
use zbus::fdo::ManagedObjects;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removable {
    pub label: String,
    pub device: String,
    drive: OwnedObjectPath,
    filesystems: Vec<OwnedObjectPath>,
}

#[derive(Debug, thiserror::Error)]
pub enum RemovableError {
    #[error("no system bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("UDisks2 refused: {0}")]
    Refused(#[from] zbus::fdo::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    InUse,
    NotAllowed,
    Other,
}

/// UDisks2 names its errors; a busy unmount sometimes arrives as a plain failure saying so.
pub fn refusal_of(name: &str, message: &str) -> Refusal {
    if name.starts_with("org.freedesktop.UDisks2.Error.NotAuthorized")
        || name == "org.freedesktop.DBus.Error.AccessDenied"
    {
        Refusal::NotAllowed
    } else if name == "org.freedesktop.UDisks2.Error.DeviceBusy"
        || message.to_lowercase().contains("busy")
    {
        Refusal::InUse
    } else {
        Refusal::Other
    }
}

impl RemovableError {
    pub fn refusal(&self) -> Refusal {
        match self {
            Self::Bus(zbus::Error::MethodError(name, message, _)) => {
                refusal_of(name.as_str(), message.as_deref().unwrap_or(""))
            }
            Self::Refused(zbus::fdo::Error::AccessDenied(_)) => Refusal::NotAllowed,
            _ => Refusal::Other,
        }
    }
}

type Properties = HashMap<String, OwnedValue>;

fn interface<'a>(
    objects: &'a ManagedObjects,
    path: &OwnedObjectPath,
    name: &str,
) -> Option<&'a Properties> {
    objects.get(path)?.iter().find(|(interface, _)| interface.as_str() == name).map(|(_, p)| p)
}

fn flag(properties: &Properties, key: &str) -> bool {
    properties.get(key).and_then(|value| bool::try_from(value).ok()).unwrap_or(false)
}

fn text(properties: &Properties, key: &str) -> String {
    properties.get(key).and_then(|value| <&str>::try_from(value).ok()).unwrap_or("").to_owned()
}

/// UDisks2 sends paths and mount points as NUL-terminated byte arrays.
fn byte_arrays(value: &OwnedValue) -> Vec<String> {
    let Ok(outer) = <&zbus::zvariant::Array>::try_from(value) else {
        return Vec::new();
    };
    outer
        .iter()
        .filter_map(|inner| <&zbus::zvariant::Array>::try_from(inner).ok().map(bytes_of))
        .collect()
}

fn bytes_of(array: &zbus::zvariant::Array) -> String {
    let bytes: Vec<u8> = array.iter().filter_map(|byte| u8::try_from(byte).ok()).collect();
    String::from_utf8_lossy(&bytes).trim_end_matches('\0').to_owned()
}

fn device(properties: &Properties) -> String {
    let Some(value) = properties.get("PreferredDevice").or(properties.get("Device")) else {
        return String::new();
    };
    <&zbus::zvariant::Array>::try_from(value).map(bytes_of).unwrap_or_default()
}

/// Drives that say they are removable or ejectable, with at least one mounted filesystem. A
/// block on no drive, or one the system marks as its own, is never offered.
pub fn removable_in(objects: &ManagedObjects) -> Vec<Removable> {
    let mut found: BTreeMap<String, Removable> = BTreeMap::new();
    for path in objects.keys() {
        let (Some(block), Some(filesystem)) =
            (interface(objects, path, BLOCK), interface(objects, path, FILESYSTEM))
        else {
            continue;
        };
        let mounted = filesystem
            .get("MountPoints")
            .is_some_and(|points| byte_arrays(points).iter().any(|point| !point.is_empty()));
        if !mounted || flag(block, "HintSystem") {
            continue;
        }
        let Some(drive) = block
            .get("Drive")
            .and_then(|value| OwnedObjectPath::try_from(value.try_clone().ok()?).ok())
            .filter(|drive| drive.as_str() != "/")
        else {
            continue;
        };
        let Some(drive_properties) = interface(objects, &drive, DRIVE) else {
            continue;
        };
        if !flag(drive_properties, "Removable") && !flag(drive_properties, "Ejectable") {
            continue;
        }
        let entry = found.entry(drive.to_string()).or_insert_with(|| Removable {
            label: String::new(),
            device: device(block),
            drive: drive.clone(),
            filesystems: Vec::new(),
        });
        if entry.label.is_empty() {
            entry.label = [text(block, "IdLabel"), text(drive_properties, "Model")]
                .into_iter()
                .find(|name| !name.is_empty())
                .unwrap_or_else(|| device(block));
        }
        entry.filesystems.push(path.clone());
    }
    let mut found: Vec<Removable> = found.into_values().collect();
    for removable in &mut found {
        removable.filesystems.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    }
    found
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Filesystem",
    default_service = "org.freedesktop.UDisks2"
)]
trait Filesystem {
    fn unmount(&self, options: HashMap<&str, OwnedValue>) -> zbus::Result<()>;
}

#[zbus::proxy(
    interface = "org.freedesktop.UDisks2.Drive",
    default_service = "org.freedesktop.UDisks2"
)]
trait Drive {
    fn eject(&self, options: HashMap<&str, OwnedValue>) -> zbus::Result<()>;
    fn power_off(&self, options: HashMap<&str, OwnedValue>) -> zbus::Result<()>;
}

async fn managed(system: &zbus::Connection) -> Result<ManagedObjects, RemovableError> {
    let manager = zbus::fdo::ObjectManagerProxy::builder(system)
        .destination("org.freedesktop.UDisks2")?
        .path("/org/freedesktop/UDisks2")?
        .build()
        .await?;
    Ok(manager.get_managed_objects().await?)
}

pub async fn mounted() -> Result<Vec<Removable>, RemovableError> {
    let system = zbus::Connection::system().await?;
    Ok(removable_in(&managed(&system).await?))
}

async fn eject(system: &zbus::Connection, removable: &Removable) -> Result<(), RemovableError> {
    for path in &removable.filesystems {
        FilesystemProxy::builder(system)
            .path(path.clone())?
            .build()
            .await?
            .unmount(HashMap::new())
            .await?;
    }
    let drive = DriveProxy::builder(system).path(removable.drive.clone())?.build().await?;
    if let Err(err) = drive.eject(HashMap::new()).await {
        tracing::info!(%err, drive = %removable.drive, "no eject, powering off instead");
        drive.power_off(HashMap::new()).await?;
    }
    tracing::info!(label = %removable.label, "ejected");
    Ok(())
}

/// Unmounts every filesystem on each removable drive, then ejects it, or powers it off when it
/// has no media to eject. A drive still in use does not keep the others in; the first refusal
/// is the one reported.
pub async fn eject_all() -> Result<(), RemovableError> {
    let system = zbus::Connection::system().await?;
    let mut first_refusal = None;
    for removable in removable_in(&managed(&system).await?) {
        if let Err(err) = eject(&system, &removable).await {
            tracing::warn!(%err, label = %removable.label, "not ejected");
            first_refusal.get_or_insert(err);
        }
    }
    first_refusal.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::names::OwnedInterfaceName;
    use zbus::zvariant::{ObjectPath, Value};

    fn owned(value: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    fn path(text: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(text).unwrap()
    }

    fn bytes(text: &str) -> Value<'static> {
        let mut raw = text.as_bytes().to_vec();
        raw.push(0);
        Value::from(raw)
    }

    fn interfaces(
        list: Vec<(&str, Vec<(&str, OwnedValue)>)>,
    ) -> HashMap<OwnedInterfaceName, Properties> {
        list.into_iter()
            .map(|(name, properties)| {
                (
                    OwnedInterfaceName::try_from(name).unwrap(),
                    properties.into_iter().map(|(key, value)| (key.to_owned(), value)).collect(),
                )
            })
            .collect()
    }

    fn drive(removable: bool, model: &str) -> HashMap<OwnedInterfaceName, Properties> {
        interfaces(vec![(
            DRIVE,
            vec![
                ("Removable", owned(Value::from(removable))),
                ("Ejectable", owned(Value::from(false))),
                ("Model", owned(Value::from(model))),
            ],
        )])
    }

    fn filesystem(
        drive: &str,
        device: &str,
        label: &str,
        system: bool,
        mounts: &[&str],
    ) -> HashMap<OwnedInterfaceName, Properties> {
        let points: Vec<Vec<u8>> = mounts
            .iter()
            .map(|point| {
                let mut raw = point.as_bytes().to_vec();
                raw.push(0);
                raw
            })
            .collect();
        interfaces(vec![
            (
                BLOCK,
                vec![
                    ("Drive", owned(Value::from(ObjectPath::try_from(drive).unwrap()))),
                    ("PreferredDevice", owned(bytes(device))),
                    ("IdLabel", owned(Value::from(label))),
                    ("HintSystem", owned(Value::from(system))),
                ],
            ),
            (FILESYSTEM, vec![("MountPoints", owned(Value::from(points)))]),
        ])
    }

    fn machine() -> ManagedObjects {
        let nvme = "/org/freedesktop/UDisks2/drives/WD_BLACK_SN7100_1TB";
        let stick = "/org/freedesktop/UDisks2/drives/SanDisk_Cruzer";
        HashMap::from([
            (path(nvme), drive(false, "WD_BLACK SN7100 1TB")),
            (
                path("/org/freedesktop/UDisks2/block_devices/nvme0n1p2"),
                filesystem(nvme, "/dev/nvme0n1p2", "", true, &["/", "/home"]),
            ),
            (path(stick), drive(true, "Cruzer Blade")),
            (
                path("/org/freedesktop/UDisks2/block_devices/sda1"),
                filesystem(stick, "/dev/sda1", "STICK", false, &["/run/media/novas/STICK"]),
            ),
            (
                path("/org/freedesktop/UDisks2/block_devices/sda2"),
                filesystem(stick, "/dev/sda2", "", false, &[]),
            ),
            (
                path("/org/freedesktop/UDisks2/block_devices/loop0"),
                filesystem("/", "/dev/loop0", "image", false, &["/mnt/image"]),
            ),
        ])
    }

    #[test]
    fn eject_refusals_are_told_apart() {
        let table = [
            ("org.freedesktop.UDisks2.Error.DeviceBusy", "", Refusal::InUse),
            (
                "org.freedesktop.UDisks2.Error.Failed",
                "Error unmounting /dev/sda1: target is busy",
                Refusal::InUse,
            ),
            ("org.freedesktop.UDisks2.Error.NotAuthorized", "", Refusal::NotAllowed),
            ("org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain", "", Refusal::NotAllowed),
            ("org.freedesktop.UDisks2.Error.NotAuthorizedDismissed", "", Refusal::NotAllowed),
            ("org.freedesktop.DBus.Error.AccessDenied", "", Refusal::NotAllowed),
            ("org.freedesktop.UDisks2.Error.Failed", "No medium found", Refusal::Other),
            ("org.freedesktop.DBus.Error.ServiceUnknown", "", Refusal::Other),
        ];
        for (name, message, wanted) in table {
            assert_eq!(refusal_of(name, message), wanted, "{name} {message}");
        }
    }

    #[test]
    fn a_usb_stick_is_offered_and_the_system_nvme_is_not() {
        let found = removable_in(&machine());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].label, "STICK");
        assert_eq!(found[0].device, "/dev/sda1");
        assert_eq!(found[0].filesystems, [path("/org/freedesktop/UDisks2/block_devices/sda1")]);
    }

    #[test]
    fn a_stick_with_nothing_mounted_is_not_offered() {
        let mut objects = machine();
        objects.remove(&path("/org/freedesktop/UDisks2/block_devices/sda1"));
        assert!(removable_in(&objects).is_empty());
    }

    #[test]
    fn a_removable_drive_hinted_as_the_system_is_left_alone() {
        let mut objects = machine();
        objects.insert(
            path("/org/freedesktop/UDisks2/block_devices/sda1"),
            filesystem(
                "/org/freedesktop/UDisks2/drives/SanDisk_Cruzer",
                "/dev/sda1",
                "STICK",
                true,
                &["/run/media/novas/STICK"],
            ),
        );
        assert!(removable_in(&objects).is_empty());
    }

    #[test]
    fn an_unlabelled_stick_is_named_by_its_model() {
        let mut objects = machine();
        objects.insert(
            path("/org/freedesktop/UDisks2/block_devices/sda1"),
            filesystem(
                "/org/freedesktop/UDisks2/drives/SanDisk_Cruzer",
                "/dev/sda1",
                "",
                false,
                &["/run/media/novas/x"],
            ),
        );
        assert_eq!(removable_in(&objects)[0].label, "Cruzer Blade");
    }
}
