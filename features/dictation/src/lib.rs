//! Turning speech into text typed where the user is working.

pub mod agreement;
pub mod punctuation;
mod recognizer;
mod session;
mod source;
pub mod vocabulary;

pub use recognizer::Recognizer;
pub use session::{Config, Dictation, Progress};
pub use source::{AudioSource, WavSource};
pub use vocabulary::Vocabulary;

use std::time::Duration;

/// One stretch of decoded speech, timed from the start of the audio buffer it came from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Segment {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum DictationError {
    #[error("no audio to dictate from")]
    NoAudio,
    #[error("speech recognition failed: {0}")]
    Recognizer(String),
    #[error("audio source failed: {0}")]
    Source(String),
}
