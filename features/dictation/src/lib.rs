//! Turning speech into text typed where the user is working.

pub mod agreement;
mod chime;
mod engine;
mod microphone;
mod models;
pub mod punctuation;
mod recognizer;
mod session;
mod source;
pub mod vocabulary;
mod whisper;

pub use chime::Chime;
pub use engine::Engine;
pub use microphone::Microphone;
pub use models::{
    AdoptError, CATALOGUE, DownloadError, ELSEWHERE, MODEL_SOURCE, Model, ModelStore, Placement,
    Placer, VAD, VAD_SOURCE, download, elsewhere, elsewhere_in, recommend, share,
};
pub use recognizer::Recognizer;
pub use session::{Config, Dictation, Pace, Progress};
pub use source::{AudioSource, WavSource};
pub use vocabulary::Vocabulary;
pub use whisper::{
    Card, Device, WhisperRecognizer, cards, main_card_memory, main_device, no_discrete_card,
};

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
    #[error("speech recognition was stopped")]
    Aborted,
    #[error("the recognizer is still finishing the previous dictation")]
    Busy,
}
