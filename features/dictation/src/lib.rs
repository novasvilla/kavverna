//! Turning speech into text typed where the user is working.

pub mod agreement;
pub mod punctuation;
pub mod vocabulary;

pub use vocabulary::Vocabulary;

use std::time::Duration;

/// One stretch of decoded speech, timed from the start of the audio buffer it came from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Segment {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}
