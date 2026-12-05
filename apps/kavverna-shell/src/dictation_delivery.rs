use clipboard_history::selection::{
    CONCEALED_HINT, CapturePolicy, Payload, Selection, SelectionWatcher, preferred_text,
};
use kde_bridge::windows::{self, WindowRef};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use synthetic_input::{Key, SyntheticInput};

/// Lets the compositor hand the new selection and the focus to the window before the paste.
const BEFORE_PASTE: Duration = Duration::from_millis(80);
/// The window reads the selection after the chord arrives, so it must still be ours until then.
const BEFORE_RESTORE: Duration = Duration::from_millis(500);
/// A hold-to-talk can end with Meta still down, which would turn the paste into Meta+Shift+Insert.
const HELD: [Key; 7] = [
    Key::LeftMeta,
    Key::RightMeta,
    Key::LeftAlt,
    Key::RightAlt,
    Key::LeftCtrl,
    Key::RightCtrl,
    Key::RightShift,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Delivered {
    Pasted,
    /// On the clipboard, but the paste chord could not be sent or the window is gone.
    Copied,
    /// No clipboard to put it on.
    Lost,
}

/// Its own clipboard connection, so delivery works whether or not the history is installed.
/// Held for as long as dictation is on: the clipboard put back after a paste belongs to this
/// connection, and closing it would empty the clipboard.
#[derive(Default)]
pub struct Delivery {
    watcher: Option<SelectionWatcher>,
    input: Option<SyntheticInput>,
    kwin: Option<Kwin>,
}

/// KWin is asked from this thread, which has no runtime of its own.
struct Kwin {
    runtime: tokio::runtime::Runtime,
    connection: zbus::Connection,
}

impl Kwin {
    fn connect() -> Option<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .inspect_err(|err| tracing::warn!(%err, "no runtime to ask KWin for windows"))
            .ok()?;
        let connection = runtime
            .block_on(zbus::Connection::session())
            .inspect_err(|err| tracing::warn!(%err, "no session bus to ask KWin for windows"))
            .ok()?;
        Some(Self { runtime, connection })
    }
}

impl Delivery {
    /// Connects ahead of the first paste, so the clipboard's current content is known by then.
    pub fn prepare(&mut self) {
        if self.watcher.is_none() {
            let policy = CapturePolicy {
                read_content: AtomicBool::new(false),
                images_and_files: AtomicBool::new(false),
                primary_selection: AtomicBool::new(false),
            };
            match SelectionWatcher::start(Arc::new(policy), Box::new(|_| {})) {
                Ok(watcher) => self.watcher = Some(watcher),
                Err(err) => tracing::error!(%err, "no clipboard for dictation"),
            }
        }
        if self.input.is_none() {
            match SyntheticInput::connect() {
                Ok(input) => self.input = Some(input),
                Err(err) => tracing::warn!(%err, "dictation can copy but not paste"),
            }
        }
        if self.kwin.is_none() {
            self.kwin = Kwin::connect();
        }
    }

    /// The window to paste into once the dictation ends.
    pub fn active_window(&mut self) -> Option<WindowRef> {
        self.prepare();
        let kwin = self.kwin.as_ref()?;
        kwin.runtime
            .block_on(windows::active_window(&kwin.connection))
            .inspect_err(|err| tracing::warn!(%err, "KWin did not say which window has focus"))
            .ok()
            .flatten()
    }

    /// An unreachable KWin counts as a lost window: pasting blind could land anywhere.
    fn refocus(&self, target: &WindowRef) -> bool {
        let Some(kwin) = &self.kwin else {
            return false;
        };
        match kwin.runtime.block_on(windows::activate(&kwin.connection, target)) {
            Ok(found) => found,
            Err(err) => {
                tracing::warn!(%err, "KWin could not refocus the dictation's window");
                false
            }
        }
    }

    /// Pastes into the target, or into whatever has focus when there is none, and puts back
    /// the text the clipboard held before. Anything else it held is not put back; the history
    /// still has it.
    pub fn deliver(&mut self, text: &str, target: Option<&WindowRef>) -> Delivered {
        self.prepare();
        let Some(watcher) = &self.watcher else {
            return Delivered::Lost;
        };
        let previous = previous_text(watcher);
        watcher.copy(Selection::Clipboard, Payload::Text(text.to_owned()));
        watcher.copy(Selection::Primary, Payload::Text(text.to_owned()));

        let Some(input) = &self.input else {
            return Delivered::Copied;
        };
        if target.is_some_and(|target| !self.refocus(target)) {
            return Delivered::Copied;
        }
        std::thread::sleep(BEFORE_PASTE);
        // Shift+Insert pastes the clipboard in terminals as well, where Ctrl+V does not.
        if let Err(err) =
            input.release(&HELD).and_then(|()| input.chord(&[Key::LeftShift, Key::Insert]))
        {
            tracing::warn!(%err, "the paste chord did not reach KWin");
            self.input = None;
            return Delivered::Copied;
        }
        std::thread::sleep(BEFORE_RESTORE);
        if let Some(previous) = previous {
            watcher.offer(Selection::Clipboard, Payload::Text(previous));
        }
        Delivered::Pasted
    }
}

/// A password is left alone: put back without its hint, it would sit on the clipboard as
/// plain text.
fn previous_text(watcher: &SelectionWatcher) -> Option<String> {
    let types = watcher.ask_current(None).types;
    if types.iter().any(|mime| mime == CONCEALED_HINT) {
        return None;
    }
    let mime = preferred_text(&types)?;
    let bytes = watcher.ask_current(Some(mime)).content?;
    String::from_utf8(bytes).ok().filter(|text| !text.is_empty())
}
