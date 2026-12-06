//! The clipboard: what was copied, what is kept, and what goes back.

pub mod auto_clear;
pub mod entry;
pub mod history;
pub mod klipper;
pub mod listing;
pub mod selection;
pub mod sensitivity;
pub mod store;
pub mod thumbnail;
pub mod transform;

pub use auto_clear::AutoClear;
pub use entry::{Entry, Kind, StoredImage};
pub use history::{Command, Commands, History, Settings, Snapshot, StartError};
pub use selection::{
    CONCEALED_HINT, CapturePolicy, Payload, Selection, SelectionEvent, SelectionWatcher, WatchError,
};
pub use sensitivity::looks_sensitive;
pub use store::{Captured, Page, Store, StoreError, Summary, Window};
pub use transform::Transformation;
