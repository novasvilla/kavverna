use crate::{DictationError, Segment};

/// Turns 16 kHz mono audio into timed text.
pub trait Recognizer: Send {
    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError>;
}
