use crate::DictationError;
use std::path::Path;
use std::time::Instant;

pub(crate) const SAMPLE_RATE: usize = 16_000;

/// Where dictated audio comes from: 16 kHz mono f32.
pub trait AudioSource: Send {
    /// Moves into `into` whatever arrived since the previous call.
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError>;
    fn level(&self) -> f32;
}

/// A recording played back at the pace it was spoken, so a session runs as it would live.
pub struct WavSource {
    samples: Vec<f32>,
    delivered: usize,
    started: Option<Instant>,
    level: f32,
}

impl WavSource {
    pub fn open(path: &Path) -> Result<Self, DictationError> {
        let failed = |e: hound::Error| DictationError::Source(format!("{}: {e}", path.display()));
        let mut reader = hound::WavReader::open(path).map_err(failed)?;
        let spec = reader.spec();
        if spec.channels != 1 || spec.sample_rate != SAMPLE_RATE as u32 {
            return Err(DictationError::Source(format!(
                "{}: {} Hz, {} channels; only 16000 Hz mono is accepted",
                path.display(),
                spec.sample_rate,
                spec.channels
            )));
        }
        let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
            (hound::SampleFormat::Float, 32) => reader.samples::<f32>().collect::<Result<_, _>>(),
            (hound::SampleFormat::Int, 16) => reader
                .samples::<i16>()
                .map(|s| s.map(|s| f32::from(s) / 32_768.0))
                .collect::<Result<_, _>>(),
            (format, bits) => {
                return Err(DictationError::Source(format!(
                    "{}: {bits}-bit {format:?} samples; only 32-bit float or 16-bit integer",
                    path.display()
                )));
            }
        }
        .map_err(failed)?;
        if samples.is_empty() {
            return Err(DictationError::NoAudio);
        }
        Ok(Self { samples, delivered: 0, started: None, level: 0.0 })
    }
}

impl AudioSource for WavSource {
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError> {
        let started = *self.started.get_or_insert_with(Instant::now);
        let due = (started.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as usize;
        let due = due.min(self.samples.len());
        let fresh = &self.samples[self.delivered..due];
        if !fresh.is_empty() {
            self.level = rms(fresh);
        }
        into.extend_from_slice(fresh);
        self.delivered = due;
        Ok(())
    }

    fn level(&self) -> f32 {
        self.level
    }
}

pub(crate) fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn write(path: &Path, sample_rate: u32, channels: u16, samples: &[i16]) {
        let spec = hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for sample in samples {
            writer.write_sample(*sample).unwrap();
        }
        writer.finalize().unwrap();
    }

    #[test]
    fn a_recording_arrives_no_faster_than_it_was_spoken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("speech.wav");
        write(&path, 16_000, 1, &[16_384; 16_000]);
        let opened = Instant::now();
        let mut source = WavSource::open(&path).unwrap();

        let margin = Duration::from_millis(300);
        let mut audio = Vec::new();
        while audio.len() < 16_000 {
            assert!(opened.elapsed() < Duration::from_secs(10), "the recording never finished");
            source.drain(&mut audio).unwrap();
            let allowed = (opened.elapsed() + margin).as_secs_f64() * 16_000.0;
            assert!(
                audio.len() as f64 <= allowed,
                "{} samples after {:?}",
                audio.len(),
                opened.elapsed()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(audio, vec![0.5; 16_000]);
        assert_eq!(source.level(), 0.5);
    }

    #[test]
    fn anything_but_16_khz_mono_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let stereo = dir.path().join("stereo.wav");
        write(&stereo, 16_000, 2, &[0; 32]);
        let fast = dir.path().join("fast.wav");
        write(&fast, 44_100, 1, &[0; 32]);
        assert!(matches!(WavSource::open(&stereo), Err(DictationError::Source(_))));
        assert!(matches!(WavSource::open(&fast), Err(DictationError::Source(_))));
    }

    #[test]
    fn an_empty_recording_has_no_audio() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.wav");
        write(&path, 16_000, 1, &[]);
        assert!(matches!(WavSource::open(&path), Err(DictationError::NoAudio)));
    }
}
