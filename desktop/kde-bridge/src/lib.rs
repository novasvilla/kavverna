//! What Kavverna asks of KDE, over D-Bus rather than by linking, since KF6 ships no
//! pkg-config files and this build has no CMake.

pub mod desktop_settings;
pub mod removable;
pub mod session;
pub mod shortcut_list;
pub mod shortcuts;
pub mod windows;

pub use session::{SessionError, SessionEvent};
pub use shortcuts::{ALT, CONTROL, META, SHIFT, Shortcut, ShortcutError};
pub use windows::{WindowError, WindowRef};
