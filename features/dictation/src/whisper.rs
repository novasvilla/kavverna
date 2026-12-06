use std::ffi::{CStr, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use whisper_rs::whisper_rs_sys as sys;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

use crate::{DictationError, Recognizer, Segment};

const SAMPLE_RATE: usize = 16_000;
const SAMPLES_PER_CENTISECOND: usize = SAMPLE_RATE / 100;
/// Newer whisper.cpp releases return nothing for input under a second, so shorter audio is padded.
const SHORTEST: usize = SAMPLE_RATE;
/// Silence between speech stretches once VAD has cut the pauses out, as whisper.cpp itself uses.
const GAP: usize = SAMPLE_RATE / 10;
/// ggml's Vulkan backend sets a device up lazily without a lock, so two loads at once crash it.
static LOADING: Mutex<()> = Mutex::new(());

/// Where whisper.cpp runs. `Gpu` counts only graphics cards, in the order whisper.cpp lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    Gpu(i32),
    Cpu,
}

/// A graphics card whisper.cpp can run on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Card {
    pub index: i32,
    pub description: String,
    pub integrated: bool,
    pub memory: usize,
}

/// Every graphics card whisper.cpp sees, indexed the way `Device::Gpu` expects.
/// Read from ggml's registry because `whisper_rs::vulkan` cannot tell an integrated card apart.
pub fn cards() -> Vec<Card> {
    let mut cards = Vec::new();
    // SAFETY: ggml's device registry is static and these calls only read from it.
    unsafe {
        for i in 0..sys::ggml_backend_dev_count() {
            let device = sys::ggml_backend_dev_get(i);
            let integrated = match sys::ggml_backend_dev_type(device) {
                sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_GPU => false,
                sys::ggml_backend_dev_type_GGML_BACKEND_DEVICE_TYPE_IGPU => true,
                _ => continue,
            };
            let description = CStr::from_ptr(sys::ggml_backend_dev_description(device))
                .to_string_lossy()
                .into_owned();
            let (mut free, mut memory) = (0, 0);
            sys::ggml_backend_dev_memory(device, &mut free, &mut memory);
            cards.push(Card { index: cards.len() as i32, description, integrated, memory });
        }
    }
    cards
}

/// The card dictation should run on: the discrete one with the most memory, an integrated one
/// only when there is no discrete card, and the processor when there is no card at all.
pub fn main_device() -> Device {
    let cards = cards();
    let device = pick(&cards);
    match device {
        Device::Gpu(index) => {
            tracing::info!("speech recognition on {}", cards[index as usize].description)
        }
        Device::Cpu => tracing::info!("speech recognition on the processor"),
    }
    device
}

/// No discrete card in sight, so speech runs on an integrated card or the processor, several
/// times slower. A driver whose module and library disagree hides the card this way.
pub fn no_discrete_card(cards: &[Card]) -> bool {
    cards.iter().all(|card| card.integrated)
}

/// Memory of the card `main_device` picks, only when it is discrete.
pub fn main_card_memory() -> Option<u64> {
    discrete_memory(&cards())
}

/// An integrated card's figure is the system's memory, which says nothing about room for a model.
fn discrete_memory(cards: &[Card]) -> Option<u64> {
    match pick(cards) {
        Device::Gpu(index) => cards
            .iter()
            .find(|card| card.index == index && !card.integrated)
            .map(|card| card.memory as u64),
        Device::Cpu => None,
    }
}

/// An integrated card reports the system's memory as its own, so memory only ranks cards of a kind.
fn pick(cards: &[Card]) -> Device {
    cards
        .iter()
        .max_by_key(|card| (!card.integrated, card.memory))
        .map_or(Device::Cpu, |card| Device::Gpu(card.index))
}

pub struct WhisperRecognizer {
    state: WhisperState,
    vad: Option<WhisperVadContext>,
    language: String,
    abort: Arc<AtomicBool>,
}

impl WhisperRecognizer {
    pub fn load(
        model: &Path,
        vad: Option<&Path>,
        device: Device,
        language: &str,
    ) -> Result<WhisperRecognizer, DictationError> {
        let _loading = LOADING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        whisper_rs::install_logging_hooks();
        let mut params = WhisperContextParameters::default();
        match device {
            Device::Gpu(index) => params.use_gpu(true).gpu_device(index),
            Device::Cpu => params.use_gpu(false),
        };
        let context =
            WhisperContext::new_with_params(model, params).map_err(|e| unreadable(model, e))?;
        let state = context.create_state().map_err(|e| unreadable(model, e))?;
        let vad = vad.map(load_vad).transpose()?;
        Ok(WhisperRecognizer {
            state,
            vad,
            language: language.to_owned(),
            abort: Arc::new(AtomicBool::new(false)),
        })
    }

    /// whisper-rs decodes through `whisper_full_with_state`, which ignores the VAD in `FullParams`.
    fn speech(&mut self, audio: &[f32]) -> Result<Speech, DictationError> {
        let Some(vad) = &mut self.vad else {
            return Ok(Speech::whole(audio));
        };
        let found = vad
            .segments_from_samples(WhisperVadParams::default(), audio)
            .map_err(|e| DictationError::Recognizer(format!("voice detection failed: {e}")))?;
        let sample = |centiseconds: f32| {
            ((centiseconds.max(0.0) * SAMPLES_PER_CENTISECOND as f32).round() as usize)
                .min(audio.len())
        };
        let spans: Vec<(usize, usize)> = found
            .map(|span| (sample(span.start), sample(span.end)))
            .filter(|(start, end)| end > start)
            .collect();
        Ok(Speech::from_spans(audio, &spans))
    }
}

fn load_vad(path: &Path) -> Result<WhisperVadContext, DictationError> {
    let named = path.to_str().ok_or_else(|| {
        DictationError::Recognizer(format!("{}: path is not valid UTF-8", path.display()))
    })?;
    WhisperVadContext::new(named, WhisperVadContextParams::default())
        .map_err(|e| unreadable(path, e))
}

fn unreadable(path: &Path, error: whisper_rs::WhisperError) -> DictationError {
    DictationError::Recognizer(format!("{}: {error}", path.display()))
}

impl Recognizer for WhisperRecognizer {
    fn abort_on(&mut self, flag: Arc<AtomicBool>) {
        self.abort = flag;
    }

    fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError> {
        if self.abort.load(Ordering::Relaxed) {
            return Err(DictationError::Aborted);
        }
        let speech = self.speech(audio)?;
        if speech.audio.is_empty() {
            return Ok(Vec::new());
        }
        let mut samples = speech.audio.clone();
        if samples.len() < SHORTEST {
            samples.resize(SHORTEST, 0.0);
        }

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(&self.language));
        params.set_temperature(0.0);
        params.set_temperature_inc(0.0);
        params.set_no_context(true);
        params.set_single_segment(false);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if !prompt.is_empty() {
            params.set_initial_prompt(prompt);
        }
        // whisper-rs's `set_abort_callback_safe` casts its boxed closure to the wrong type, hence raw.
        // SAFETY: the flag is an `Arc` owned by `self`, alive for the whole `full` call that reads it.
        unsafe {
            params.set_abort_callback(Some(raised));
            params.set_abort_callback_user_data(Arc::as_ptr(&self.abort) as *mut c_void);
        }

        let decoded = self.state.full(params, &samples);
        if self.abort.load(Ordering::Relaxed) {
            return Err(DictationError::Aborted);
        }
        decoded.map_err(|e| DictationError::Recognizer(e.to_string()))?;

        let time = |centiseconds: i64| {
            let processed = centiseconds.max(0) as usize * SAMPLES_PER_CENTISECOND;
            Duration::from_secs_f64(speech.original(processed) as f64 / SAMPLE_RATE as f64)
        };
        self.state
            .as_iter()
            .map(|segment| {
                let text = segment
                    .to_str_lossy()
                    .map_err(|e| DictationError::Recognizer(e.to_string()))?;
                Ok(Segment {
                    text: text.into_owned(),
                    start: time(segment.start_timestamp()),
                    end: time(segment.end_timestamp()),
                })
            })
            .collect()
    }
}

unsafe extern "C" fn raised(flag: *mut c_void) -> bool {
    // SAFETY: `transcribe` passes a pointer to an `AtomicBool` that outlives the decoding.
    unsafe { (*(flag as *const AtomicBool)).load(Ordering::Relaxed) }
}

/// The audio whisper.cpp actually decodes, and how its sample positions map back to the recording.
struct Speech {
    audio: Vec<f32>,
    pieces: Vec<Piece>,
}

/// `len` samples starting at `at` in the decoded audio came from `from` in the recording.
#[derive(Debug)]
struct Piece {
    at: usize,
    from: usize,
    len: usize,
}

impl Speech {
    fn whole(audio: &[f32]) -> Speech {
        Speech { audio: audio.to_vec(), pieces: vec![Piece { at: 0, from: 0, len: audio.len() }] }
    }

    fn from_spans(audio: &[f32], spans: &[(usize, usize)]) -> Speech {
        let mut speech = Speech { audio: Vec::new(), pieces: Vec::new() };
        for &(start, end) in spans {
            if !speech.audio.is_empty() {
                speech.audio.resize(speech.audio.len() + GAP, 0.0);
            }
            speech.pieces.push(Piece { at: speech.audio.len(), from: start, len: end - start });
            speech.audio.extend_from_slice(&audio[start..end]);
        }
        speech
    }

    /// A position in a gap or in the padding maps to the end of the speech before it.
    fn original(&self, processed: usize) -> usize {
        let Some(piece) = self.pieces.iter().take_while(|piece| piece.at <= processed).last()
        else {
            return 0;
        };
        piece.from + (processed - piece.at).min(piece.len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(index: i32, integrated: bool, gigabytes: usize) -> Card {
        Card { index, description: String::new(), integrated, memory: gigabytes << 30 }
    }

    #[test]
    fn a_discrete_card_wins_over_an_integrated_one_reporting_more_memory() {
        assert_eq!(pick(&[card(0, true, 46), card(1, false, 12)]), Device::Gpu(1));
    }

    #[test]
    fn the_discrete_card_with_the_most_memory_wins() {
        assert_eq!(
            pick(&[card(0, false, 8), card(1, false, 16), card(2, true, 46)]),
            Device::Gpu(1)
        );
    }

    #[test]
    fn an_integrated_card_is_used_when_it_is_the_only_one() {
        assert_eq!(pick(&[card(0, true, 46)]), Device::Gpu(0));
    }

    #[test]
    fn no_card_means_the_processor() {
        assert_eq!(pick(&[]), Device::Cpu);
    }

    #[test]
    fn only_a_discrete_card_counts_as_one() {
        assert!(no_discrete_card(&[card(0, true, 46)]));
        assert!(no_discrete_card(&[]));
        assert!(!no_discrete_card(&[card(0, true, 46), card(1, false, 12)]));
    }

    #[test]
    fn memory_is_read_from_the_discrete_card_in_use() {
        assert_eq!(discrete_memory(&[card(0, true, 46), card(1, false, 12)]), Some(12 << 30));
    }

    #[test]
    fn an_integrated_card_has_no_memory_of_its_own() {
        assert_eq!(discrete_memory(&[card(0, true, 46)]), None);
        assert_eq!(discrete_memory(&[]), None);
    }

    #[test]
    fn speech_stretches_are_joined_with_short_silences() {
        let audio = vec![1.0; 3 * SAMPLE_RATE];
        let speech = Speech::from_spans(&audio, &[(100, 200), (1000, 1300)]);
        assert_eq!(speech.audio.len(), 100 + GAP + 300);
        assert!(speech.audio[100..100 + GAP].iter().all(|&s| s == 0.0));
    }

    #[test]
    fn decoded_positions_map_back_to_the_recording() {
        let audio = vec![0.5; 3 * SAMPLE_RATE];
        let speech = Speech::from_spans(&audio, &[(100, 200), (1000, 1300)]);
        assert_eq!(speech.original(0), 100);
        assert_eq!(speech.original(50), 150);
        assert_eq!(speech.original(150), 200, "inside the gap");
        assert_eq!(speech.original(100 + GAP + 10), 1010);
        assert_eq!(speech.original(SAMPLE_RATE), 1300, "inside the padding");
    }

    #[test]
    fn without_voice_detection_positions_are_unchanged() {
        let audio = vec![0.5; SAMPLE_RATE / 2];
        let speech = Speech::whole(&audio);
        assert_eq!(speech.original(4000), 4000);
        assert_eq!(speech.original(SAMPLE_RATE), SAMPLE_RATE / 2);
    }
}
