//! Keys and pointer moves sent through KWin's fake input.

use std::sync::Mutex;
use std::time::Duration;
use wayland_client::globals::{GlobalError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::{
    OrgKdeKwinFakeInput, Request,
};

/// `keyboard_key` arrived in version 4; nothing older can paste.
const LOWEST_USABLE: u32 = 4;
const HIGHEST_KNOWN: u32 = 5;
const DESTRUCTOR_SINCE: u32 = 5;

/// Linux input event codes, which is what `keyboard_key` takes.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    LeftShift = 42,
    RightShift = 54,
    LeftCtrl = 29,
    RightCtrl = 97,
    LeftAlt = 56,
    RightAlt = 100,
    LeftMeta = 125,
    RightMeta = 126,
    Insert = 110,
    V = 47,
    Up = 103,
    Down = 108,
    F12 = 88,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Pressed,
    Released,
}

impl KeyState {
    fn wire(self) -> u32 {
        match self {
            KeyState::Pressed => 1,
            KeyState::Released => 0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum InputError {
    #[error("no Wayland compositor: {0}")]
    NoCompositor(#[from] wayland_client::ConnectError),
    #[error("the compositor offers no usable fake input")]
    NotOffered,
    #[error("the compositor connection failed: {0}")]
    Connection(String),
}

impl From<GlobalError> for InputError {
    fn from(err: GlobalError) -> Self {
        InputError::Connection(err.to_string())
    }
}

/// Every key pressed in the order given and released in the reverse one.
pub fn chord_events(keys: &[Key]) -> Vec<(u32, KeyState)> {
    let pressed = keys.iter().map(|&key| (key as u32, KeyState::Pressed));
    let released = keys.iter().rev().map(|&key| (key as u32, KeyState::Released));
    pressed.chain(released).collect()
}

pub fn release_events(keys: &[Key]) -> Vec<(u32, KeyState)> {
    keys.iter().map(|&key| (key as u32, KeyState::Released)).collect()
}

pub struct SyntheticInput {
    connection: Connection,
    device: OrgKdeKwinFakeInput,
    // Kept so the registry's later events have somewhere to land; nothing reads them.
    _queue: Mutex<EventQueue<Registry>>,
}

impl SyntheticInput {
    pub fn connect() -> Result<SyntheticInput, InputError> {
        let connection = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<Registry>(&connection)?;
        let advertised = globals.contents().with_list(|list| {
            list.iter()
                .filter(|global| global.interface == OrgKdeKwinFakeInput::interface().name)
                .map(|global| global.version)
                .max()
        });
        if advertised.is_none_or(|version| version < LOWEST_USABLE) {
            return Err(InputError::NotOffered);
        }
        let device: OrgKdeKwinFakeInput = globals
            .bind(&queue.handle(), LOWEST_USABLE..=HIGHEST_KNOWN, ())
            .map_err(|_| InputError::NotOffered)?;
        device
            .authenticate("Kavverna".into(), "Pastes dictation and keeps the session awake".into());
        let input = SyntheticInput { connection, device, _queue: Mutex::new(queue) };
        input.settle()?;
        Ok(input)
    }

    pub fn chord(&self, keys: &[Key]) -> Result<(), InputError> {
        self.send_keys(&chord_events(keys))
    }

    /// Lets go of keys the person may still be holding; KWin ignores a release for a key not down.
    pub fn release(&self, keys: &[Key]) -> Result<(), InputError> {
        self.send_keys(&release_events(keys))
    }

    /// Holds the keys down for `duration`, for a shortcut that reacts to release as well as press.
    pub fn hold(&self, keys: &[Key], duration: Duration) -> Result<(), InputError> {
        let events = chord_events(keys);
        let (pressed, released) = events.split_at(keys.len());
        let pressing = self.send_keys(pressed);
        std::thread::sleep(duration);
        let releasing = self.send_keys(released);
        pressing.and(releasing)
    }

    pub fn pointer_to(&self, x: f64, y: f64) -> Result<(), InputError> {
        self.send(Request::PointerMotionAbsolute { x, y })?;
        self.settle()
    }

    pub fn pointer_by(&self, dx: f64, dy: f64) -> Result<(), InputError> {
        self.send(Request::PointerMotion { delta_x: dx, delta_y: dy })?;
        self.settle()
    }

    /// Sends every event even after one fails, so no key is left held down.
    fn send_keys(&self, events: &[(u32, KeyState)]) -> Result<(), InputError> {
        let mut first_error = None;
        for &(button, state) in events {
            if let Err(err) = self.send(Request::KeyboardKey { button, state: state.wire() }) {
                first_error.get_or_insert(err);
            }
        }
        let settled = self.settle();
        match first_error {
            Some(err) => Err(err),
            None => settled,
        }
    }

    fn send(&self, request: Request) -> Result<(), InputError> {
        self.device.send_request(request).map_err(|err| InputError::Connection(err.to_string()))
    }

    fn settle(&self) -> Result<(), InputError> {
        self.connection
            .roundtrip()
            .map(|_| ())
            .map_err(|err| InputError::Connection(err.to_string()))
    }
}

impl Drop for SyntheticInput {
    fn drop(&mut self) {
        if self.device.version() >= DESTRUCTOR_SINCE {
            let _ = self.device.send_request(Request::Destroy);
            let _ = self.connection.flush();
        }
    }
}

struct Registry;

impl Dispatch<WlRegistry, GlobalListContents> for Registry {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdeKwinFakeInput, ()> for Registry {
    fn event(
        _: &mut Self,
        _: &OrgKdeKwinFakeInput,
        _: <OrgKdeKwinFakeInput as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_releases_in_reverse_order() {
        use Key::*;
        assert_eq!(
            chord_events(&[LeftShift, Insert]),
            vec![
                (42, KeyState::Pressed),
                (110, KeyState::Pressed),
                (110, KeyState::Released),
                (42, KeyState::Released)
            ]
        );
    }

    #[test]
    fn releasing_sends_only_key_ups_in_the_order_given() {
        use Key::*;
        assert_eq!(
            release_events(&[
                LeftMeta, RightMeta, LeftAlt, RightAlt, LeftCtrl, RightCtrl, RightShift
            ]),
            vec![
                (125, KeyState::Released),
                (126, KeyState::Released),
                (56, KeyState::Released),
                (100, KeyState::Released),
                (29, KeyState::Released),
                (97, KeyState::Released),
                (54, KeyState::Released)
            ]
        );
    }

    #[test]
    fn an_empty_chord_sends_nothing() {
        assert!(chord_events(&[]).is_empty());
    }

    #[test]
    fn the_input_can_move_between_threads() {
        fn sendable<T: Send>() {}
        sendable::<SyntheticInput>();
    }
}
