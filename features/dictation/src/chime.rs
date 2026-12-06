use libspa::param::audio::{AudioFormat, AudioInfoRaw, MAX_CHANNELS};
use libspa::pod::serialize::PodSerializer;
use libspa::pod::{Object, Pod, Value};
use libspa::utils::Direction;
use pipewire::properties::properties;
use pipewire::stream::{StreamBox, StreamFlags};
use std::f32::consts::TAU;
use std::time::Duration;

const RATE: usize = 48_000;
const NODE_NAME: &str = "kavverna-dictation-chime";
const SHOWN_AS: &str = "Kavverna dictation";
/// Ends the stream's thread even when nothing ever plays it, as with no output at all.
const GIVE_UP: Duration = Duration::from_secs(2);

/// The two sounds a dictation makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    /// The microphone is open: speak.
    Ready,
    /// The take has ended and its words are on their way.
    Done,
}

impl Chime {
    /// 48 kHz mono. Ready is one high click, quiet because it plays into the open microphone;
    /// Done falls in two notes, so the two are told apart without looking.
    pub fn samples(self) -> Vec<f32> {
        match self {
            Self::Ready => tone(1319.0, 0.035, 0.08),
            Self::Done => [tone(1175.0, 0.035, 0.18), tone(784.0, 0.06, 0.18)].concat(),
        }
    }

    pub fn length(self) -> Duration {
        Duration::from_secs_f64(self.samples().len() as f64 / RATE as f64)
    }

    /// Returns at once: the sound plays on a thread of its own, which ends by itself when it has
    /// played or after a couple of seconds if nothing would play it.
    pub fn play(self) {
        let spawned = std::thread::Builder::new().name("dictation-chime".into()).spawn(move || {
            if let Err(reason) = play(self) {
                tracing::warn!(%reason, "the dictation chime did not play");
            }
        });
        if let Err(err) = spawned {
            tracing::warn!(%err, "the dictation chime could not start");
        }
    }
}

/// A soft sine with a quick swell and a long fall, the second partial adding the click of a
/// struck thing. Both ends reach zero, so nothing pops.
fn tone(frequency: f32, seconds: f32, loudness: f32) -> Vec<f32> {
    let count = (RATE as f32 * seconds) as usize;
    let attack = RATE as f32 * 0.003;
    (0..count)
        .map(|index| {
            let at = index as f32;
            let time = at / RATE as f32;
            let swell = (at / attack).min(1.0);
            let fall = (-time * 4.0 / seconds).exp() * (1.0 - at / count as f32);
            let wave = (TAU * frequency * time).sin() + 0.25 * (TAU * 2.0 * frequency * time).sin();
            loudness * swell * fall * wave / 1.25
        })
        .collect()
}

fn play(chime: Chime) -> Result<(), String> {
    let failed = |e: pipewire::Error| format!("PipeWire: {e}");
    pipewire::init();

    let main_loop = pipewire::main_loop::MainLoopRc::new(None).map_err(failed)?;
    let context = pipewire::context::ContextRc::new(&main_loop, None).map_err(failed)?;
    let core = context.connect_rc(None).map_err(failed)?;

    let give_up = {
        let weak_loop = main_loop.downgrade();
        main_loop.loop_().add_timer(move |_| {
            if let Some(main_loop) = weak_loop.upgrade() {
                main_loop.quit();
            }
        })
    };
    give_up.update_timer(Some(GIVE_UP), None).into_sync_result().map_err(|e| e.to_string())?;

    let stream = StreamBox::new(
        &core,
        NODE_NAME,
        properties! {
            *pipewire::keys::MEDIA_TYPE => "Audio",
            *pipewire::keys::MEDIA_CATEGORY => "Playback",
            *pipewire::keys::MEDIA_ROLE => "Notification",
            *pipewire::keys::NODE_NAME => NODE_NAME,
            *pipewire::keys::NODE_DESCRIPTION => SHOWN_AS,
            *pipewire::keys::APP_NAME => SHOWN_AS,
        },
    )
    .map_err(failed)?;

    let samples = chime.samples();
    let mut played = 0;
    let mut flushed = false;
    let weak_loop = main_loop.downgrade();
    let _listener = stream
        .add_local_listener::<()>()
        .process(move |stream, _| {
            if played >= samples.len() {
                if !flushed {
                    flushed = true;
                    let _ = stream.flush(true);
                }
                return;
            }
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(plane) = buffer.datas_mut().first_mut() else {
                return;
            };
            let written = match plane.data() {
                Some(bytes) => {
                    let room = bytes.len() / 4;
                    let next = &samples[played..samples.len().min(played + room)];
                    for (slot, sample) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(next) {
                        *slot = sample.to_le_bytes();
                    }
                    next.len()
                }
                None => 0,
            };
            played += written;
            let chunk = plane.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = 4;
            *chunk.size_mut() = (written * 4) as u32;
        })
        .drained(move |_, _| {
            if let Some(main_loop) = weak_loop.upgrade() {
                main_loop.quit();
            }
        })
        .register()
        .map_err(failed)?;

    let format = forty_eight_kilohertz_mono()?;
    let mut params = [Pod::from_bytes(&format).ok_or("the chime format did not serialise")?];
    stream
        .connect(
            Direction::Output,
            None,
            StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(failed)?;

    main_loop.run();
    Ok(())
}

fn forty_eight_kilohertz_mono() -> Result<Vec<u8>, String> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(RATE as u32);
    info.set_channels(1);
    let mut position = [0; MAX_CHANNELS];
    position[0] = libspa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    let format = Object {
        type_: libspa::sys::SPA_TYPE_OBJECT_Format,
        id: libspa::sys::SPA_PARAM_EnumFormat,
        properties: info.into(),
    };
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(format))
        .map(|(bytes, _)| bytes.into_inner())
        .map_err(|e| format!("the chime format did not serialise: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |most, sample| most.max(sample.abs()))
    }

    #[test]
    fn both_chimes_are_short_and_soft() {
        for chime in [Chime::Ready, Chime::Done] {
            assert!(chime.length() <= Duration::from_millis(100), "{chime:?} runs long");
            assert!(chime.length() >= Duration::from_millis(30), "{chime:?} is too short to hear");
            let loudest = peak(&chime.samples());
            assert!((0.03..=0.25).contains(&loudest), "{chime:?} peaks at {loudest}");
        }
    }

    #[test]
    fn the_tick_into_the_open_microphone_is_the_shortest_and_quietest() {
        assert!(Chime::Ready.length() <= Duration::from_millis(40));
        assert!(peak(&Chime::Ready.samples()) < peak(&Chime::Done.samples()) / 2.0);
    }

    #[test]
    fn every_tone_starts_and_ends_at_silence() {
        for (frequency, seconds) in [(1319.0, 0.035), (784.0, 0.06)] {
            let samples = tone(frequency, seconds, 0.2);
            assert!(samples[0].abs() < 0.01 && samples[samples.len() - 1].abs() < 0.01);
        }
    }

    #[test]
    fn ready_and_done_sound_different() {
        assert_ne!(Chime::Ready.samples(), Chime::Done.samples());
    }

    #[test]
    fn a_tone_rings_at_its_frequency() {
        let samples = tone(1000.0, 0.05, 0.2);
        let crossings = samples.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
        // 50 cycles in 50 ms, the faint second partial adding no crossings of its own.
        assert!((48..=51).contains(&crossings), "{crossings} upward crossings");
    }
}
