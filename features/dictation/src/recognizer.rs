use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::{DictationError, Segment};

/// Turns 16 kHz mono audio into timed text.
pub trait Recognizer: Send {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError>;

    /// While `flag` is raised, a pass in progress stops and new ones return `Aborted`.
    /// The session hands every dictation a fresh flag and lowers it once it has cancelled.
    fn abort_on(&mut self, _flag: Arc<AtomicBool>) {}
}
