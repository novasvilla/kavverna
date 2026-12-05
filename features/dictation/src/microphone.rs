use crate::DictationError;
use crate::source::{AudioSource, SAMPLE_RATE, rms};
use libspa::param::audio::{AudioFormat, AudioInfoRaw, MAX_CHANNELS};
use libspa::pod::serialize::PodSerializer;
use libspa::pod::{Object, Pod, Value};
use libspa::utils::Direction;
use pipewire::properties::properties;
use pipewire::stream::{StreamBox, StreamFlags, StreamState};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::Duration;

const NODE_NAME: &str = "kavverna-dictation";
const SHOWN_AS: &str = "Kavverna dictation";
const LEVEL_WINDOW: usize = SAMPLE_RATE / 20;
const STARTING: Duration = Duration::from_secs(3);

type Captured = Result<Vec<f32>, String>;

/// A PipeWire source captured as 16 kHz mono f32, PipeWire doing any conversion. The stream
/// lives on its own thread, because PipeWire's objects are not `Send`, and leaves the graph
/// when this is dropped.
pub struct Microphone {
    captured: Receiver<Captured>,
    level: Arc<AtomicU32>,
    stop: pipewire::channel::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Microphone {
    /// `target` is a node name or serial; `None` follows the default source.
    pub fn open(target: Option<&str>) -> Result<Self, DictationError> {
        let (captured_out, captured) = mpsc::channel();
        let (stop, stop_in) = pipewire::channel::channel();
        let (ready_out, ready) = mpsc::channel();
        let level = Arc::new(AtomicU32::new(0));
        let target = target.map(str::to_owned);

        let thread = {
            let level = Arc::clone(&level);
            std::thread::Builder::new()
                .name("dictation-microphone".into())
                .spawn(move || {
                    capture(target.as_deref(), captured_out, level, stop_in, &ready_out);
                })
                .map_err(|e| DictationError::Source(e.to_string()))?
        };

        let microphone = Self { captured, level, stop, thread: Some(thread) };
        // Waiting for audio to flow means a dictation never starts its clock on a dead stream.
        match ready.recv_timeout(STARTING) {
            Ok(Ok(())) => Ok(microphone),
            Ok(Err(reason)) => Err(DictationError::Source(reason)),
            Err(RecvTimeoutError::Timeout) => Err(DictationError::Source(format!(
                "the microphone did not start within {} s",
                STARTING.as_secs()
            ))),
            Err(RecvTimeoutError::Disconnected) => {
                Err(DictationError::Source("the microphone thread ended before it began".into()))
            }
        }
    }
}

impl AudioSource for Microphone {
    fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError> {
        loop {
            match self.captured.try_recv() {
                Ok(Ok(samples)) => into.extend_from_slice(&samples),
                Ok(Err(reason)) => return Err(DictationError::Source(reason)),
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    return Err(DictationError::Source("the microphone stopped".into()));
                }
            }
        }
    }

    fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn capture(
    target: Option<&str>,
    captured: Sender<Captured>,
    level: Arc<AtomicU32>,
    stop: pipewire::channel::Receiver<()>,
    ready: &Sender<Result<(), String>>,
) {
    match run(target, captured, level, stop, ready) {
        Ok(()) => tracing::debug!("microphone closed"),
        Err(reason) => {
            tracing::warn!(%reason, "microphone could not open");
            let _ = ready.send(Err(reason));
        }
    }
}

fn run(
    target: Option<&str>,
    captured: Sender<Captured>,
    level: Arc<AtomicU32>,
    stop: pipewire::channel::Receiver<()>,
    ready: &Sender<Result<(), String>>,
) -> Result<(), String> {
    let failed = |e: pipewire::Error| format!("PipeWire: {e}");
    pipewire::init();

    let main_loop = pipewire::main_loop::MainLoopRc::new(None).map_err(failed)?;
    let context = pipewire::context::ContextRc::new(&main_loop, None).map_err(failed)?;
    let core = context.connect_rc(None).map_err(failed)?;

    let _stop = {
        let weak_loop = main_loop.downgrade();
        stop.attach(main_loop.loop_(), move |()| {
            if let Some(main_loop) = weak_loop.upgrade() {
                main_loop.quit();
            }
        })
    };

    let mut props = properties! {
        *pipewire::keys::MEDIA_TYPE => "Audio",
        *pipewire::keys::MEDIA_CATEGORY => "Capture",
        *pipewire::keys::MEDIA_ROLE => "Communication",
        *pipewire::keys::NODE_NAME => NODE_NAME,
        *pipewire::keys::NODE_DESCRIPTION => SHOWN_AS,
        *pipewire::keys::APP_NAME => SHOWN_AS,
    };
    if let Some(target) = target {
        props.insert("target.object", target);
    }

    let stream = StreamBox::new(&core, NODE_NAME, props).map_err(failed)?;

    let mut recent: VecDeque<f32> = VecDeque::with_capacity(LEVEL_WINDOW);
    let broken = captured.clone();
    let mut starting = Some(ready.clone());
    let _listener = stream
        .add_local_listener::<()>()
        .state_changed(move |_, _, _, now| match now {
            StreamState::Streaming => {
                if let Some(ready) = starting.take() {
                    let _ = ready.send(Ok(()));
                }
            }
            StreamState::Error(reason) => {
                let reason = format!("PipeWire: {reason}");
                match starting.take() {
                    Some(ready) => {
                        let _ = ready.send(Err(reason));
                    }
                    None => {
                        let _ = broken.send(Err(reason));
                    }
                }
            }
            _ => {}
        })
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(plane) = buffer.datas_mut().first_mut() else {
                return;
            };
            let offset = plane.chunk().offset() as usize;
            let size = plane.chunk().size() as usize;
            let Some(bytes) = plane.data().and_then(|bytes| bytes.get(offset..offset + size))
            else {
                return;
            };
            let samples: Vec<f32> =
                bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            if samples.is_empty() {
                return;
            }
            for &sample in &samples {
                if recent.len() == LEVEL_WINDOW {
                    recent.pop_front();
                }
                recent.push_back(sample);
            }
            level.store(rms(recent.make_contiguous()).to_bits(), Ordering::Relaxed);
            let _ = captured.send(Ok(samples));
        })
        .register()
        .map_err(failed)?;

    let format = sixteen_kilohertz_mono()?;
    let mut params = [Pod::from_bytes(&format).ok_or("the capture format did not serialise")?];
    stream
        .connect(
            Direction::Input,
            None,
            StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(failed)?;

    main_loop.run();
    Ok(())
}

fn sixteen_kilohertz_mono() -> Result<Vec<u8>, String> {
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(SAMPLE_RATE as u32);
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
        .map_err(|e| format!("the capture format did not serialise: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn graph_has_node_named(name: &str) -> bool {
        let dump = Command::new("pw-dump").output().expect("pw-dump runs");
        String::from_utf8_lossy(&dump.stdout).contains(&format!("\"node.name\": \"{name}\""))
    }

    #[test]
    #[ignore = "needs PipeWire and a microphone"]
    fn the_microphone_delivers_sixteen_kilohertz() {
        let mut microphone = Microphone::open(None).unwrap();
        let mut audio = Vec::new();
        std::thread::sleep(Duration::from_secs(1));
        microphone.drain(&mut audio).unwrap();
        assert!((14_000..=18_000).contains(&audio.len()), "{} samples in one second", audio.len());
        assert!(graph_has_node_named(NODE_NAME));

        drop(microphone);
        assert!(!graph_has_node_named(NODE_NAME), "the stream outlived the microphone");
    }
}
