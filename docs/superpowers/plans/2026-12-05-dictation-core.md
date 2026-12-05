# Dictation Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything dictation needs below the shell: shortcuts that report release, synthetic
keystrokes through KWin instead of ydotool, and a headless `dictation` crate that records,
shows live words and returns the final text.

**Architecture:** Three changes, none touching Qt. `kde-bridge` reports press and release.
A new `desktop/synthetic-input` crate speaks `org_kde_kwin_fake_input` and replaces ydotool in
the mouse jiggle. A new `features/dictation` crate is one deep module, `Dictation`, behind two
real seams (`AudioSource`: PipeWire microphone or WAV file; `Recognizer`: whisper or a scripted
fake), with pure modules for word agreement, spoken punctuation and vocabulary.

**Tech Stack:** Rust 2024, zbus 5, wayland-client 0.31, wayland-protocols-plasma 0.3.12,
pipewire 0.10, whisper-rs 0.16 (feature `vulkan`), hound 3.5.

**Spec:** `docs/superpowers/plans/2026-12-05-dictation-and-architecture.md` (phases P1.1, P1.3,
P2.1, P2.2; decisions D2, D4, D7, D9, C1, C2, C6, C7, C9, C10, C11).

## Global Constraints

- No crate outside `apps/kavverna-shell` depends on Qt.
- No external program at run time: no `ydotool`, `whisper-cli`, `wl-copy`, `pw-record`.
- Every build: `RUSTFLAGS="-D warnings"`. `cargo test --workspace --exclude kavverna-shell` passes.
- Builds run one at a time: prefix with `flock /tmp/kavverna-build.lock`; check `free -h` first
  and wait if swap is above 22 GiB or less than 6 GiB is available.
- whisper.cpp's Vulkan build needs SPIR-V headers. On this machine they are not installed
  system-wide: export `CMAKE_PREFIX_PATH=$HOME/.cache/kavverna-spike/prefix` for every build
  that compiles `whisper-rs-sys`.
- Tests that need a live compositor, a session bus, a microphone or a model file carry
  `#[ignore = "<what it needs>"]`.
- Names in domain language; banned identifiers: `utils`, `helpers`, `core`, `common`,
  `manager`, `misc`, `data`. Comments only for why. Commits carry no AI attribution.
- Check library APIs with Context7 before writing code against them (whisper-rs, pipewire,
  wayland-client, wayland-protocols-plasma, hound).
- Work happens in the worktree `../kavverna-dictation` on branch `dictation`. Commit by
  explicit path.

## Review Focus

- **A modifier left held down.** If sending a chord fails half-way, every key already pressed
  must still be released. Pinned in Task 2.
- **Silence and very short dictation.** Under 0.3 s of audio, or a buffer of exact zeros,
  returns empty text without calling the recognizer. Pinned in Task 5.
- **Long hands-free dictation.** The live window never exceeds 25 s of unsettled audio, so a
  pass does not grow with dictation length. Pinned in Task 5.
- **"coma" as a real word.** Only a "coma" Whisper set apart with commas or at a clause edge is
  punctuation; "que no se coma la tarta" keeps its word. Pinned in Task 4.
- **Release without a press, and auto-repeat.** A stray `Released` or a stream of `Repeated`
  signals must not start a second dictation. Pinned in Task 1 (repeat is not reported) and
  owned by the shell later.

---

### Task 1: Shortcuts report press and release

**Files:**
- Modify: `desktop/kde-bridge/src/shortcuts.rs`
- Modify: `apps/kavverna-shell/src/shortcuts.rs`

**Interfaces:**
- Produces: `pub enum ShortcutEvent { Pressed(String), Released(String) }` in
  `kde_bridge::shortcuts`; `serve(component, friendly, shortcuts, events: Sender<ShortcutEvent>)`.
  `globalShortcutRepeated` is never subscribed, so auto-repeat produces nothing.

- [ ] **Step 1:** Add `#[zbus(signal, name = "globalShortcutReleased")] fn global_shortcut_released(&self, component: String, action: String, timestamp: i64)` to the `Component` proxy, and the enum above.
- [ ] **Step 2:** In `serve`, receive both signal streams and merge them (`futures_util::stream::select`), mapping each to its variant; stop when the sender is gone.
- [ ] **Step 3:** In the shell, change the channel to `ShortcutEvent`; existing actions answer only `Pressed`; `Released` is ignored for now. The existing tests in `shortcuts.rs` keep passing.
- [ ] **Step 4:** Add `#[ignore = "needs a Plasma session bus"] fn a_held_shortcut_reports_its_release()` in `desktop/kde-bridge/tests/shortcuts.rs`: registers a test component with an unused chord, holds it through `synthetic_input` (Task 2) for 500 ms, expects exactly one `Pressed` then one `Released`. Add it after Task 2 lands if run order requires.
- [ ] **Step 5:** `flock /tmp/kavverna-build.lock env RUSTFLAGS="-D warnings" cargo build -p kde-bridge -p kavverna-shell` succeeds; `cargo test -p kde-bridge -p kavverna-shell` passes.
- [ ] **Step 6:** Commit `desktop/kde-bridge apps/kavverna-shell/src/shortcuts.rs`: "Report shortcut release as well as press".

### Task 2: Synthetic input through KWin

**Files:**
- Create: `desktop/synthetic-input/Cargo.toml`, `desktop/synthetic-input/src/lib.rs`
- Modify: `Cargo.toml` (member, `synthetic-input = { path = ... }`, `wayland-protocols-plasma = { version = "0.3.12", features = ["client"] }`)

**Interfaces:**
- Produces:
  - `pub struct SyntheticInput` (owns a Wayland connection and the bound fake input object; `Send`).
  - `SyntheticInput::connect() -> Result<SyntheticInput, InputError>`: binds `org_kde_kwin_fake_input` at `min(advertised, 5)`, calls `authenticate("Kavverna", "Pastes dictation and keeps the session awake")`. `InputError::NotOffered` when the global is absent or below version 4.
  - `fn chord(&self, keys: &[Key]) -> Result<(), InputError>`: presses in order, releases in reverse, one roundtrip at the end.
  - `fn pointer_to(&self, x: f64, y: f64) -> Result<(), InputError>` (absolute, since v3) and `fn pointer_by(&self, dx: f64, dy: f64)`.
  - `#[repr(u32)] pub enum Key { LeftShift = 42, LeftCtrl = 29, LeftAlt = 56, Insert = 110, V = 47, Up = 103, Down = 108 }` (Linux input event codes).
  - `pub fn chord_events(keys: &[Key]) -> Vec<(u32, KeyState)>` with `pub enum KeyState { Pressed, Released }`: the pure ordering `chord` sends.

- [ ] **Step 1: Failing tests** in `src/lib.rs`:
```rust
#[test]
fn a_chord_releases_in_reverse_order() {
    use Key::*;
    assert_eq!(
        chord_events(&[LeftShift, Insert]),
        vec![(42, KeyState::Pressed), (110, KeyState::Pressed), (110, KeyState::Released), (42, KeyState::Released)]
    );
}
#[test]
fn an_empty_chord_sends_nothing() { assert!(chord_events(&[]).is_empty()); }
```
- [ ] **Step 2:** Run `cargo test -p synthetic-input`; expect a compile failure.
- [ ] **Step 3:** Implement. `chord` sends every event from `chord_events` even if one `keyboard_key` call fails, then returns the first error, so no key stays held.
- [ ] **Step 4:** Live test `#[ignore = "needs KWin"] fn a_chord_reaches_kwin()` in `tests/kwin.rs`: `connect()` succeeds and `chord(&[LeftShift])` returns `Ok`.
- [ ] **Step 5:** Build with `-D warnings`; tests pass; run the ignored test here: `cargo test -p synthetic-input -- --include-ignored`.
- [ ] **Step 6:** Commit: "Synthesise keys and pointer moves through KWin's fake input".

### Task 3: Mouse jiggle without ydotool

**Files:**
- Modify: `features/keep-awake/Cargo.toml`, `features/keep-awake/src/mouse_jiggle.rs`
- Modify: `apps/kavverna-shell/src/selftest.rs` (the ydotool line becomes "KWin fake input")
- Modify: `packaging/dev.kavverna.Kavverna.desktop` (add `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`)

**Interfaces:**
- Consumes: `SyntheticInput`, `Key` from Task 2.
- Produces: `MouseJiggle::is_available() -> bool` now means `SyntheticInput::connect().is_ok()`. Public API otherwise unchanged.

- [ ] **Step 1:** `MouseJiggle` holds `Option<SyntheticInput>`, connected lazily on the first nudge and dropped on error so the next nudge retries. `press` maps `Keystroke::Shift` to `[LeftShift]` and `ArrowPair` to `[Down]` then `[Up]`, each as its own chord. `move_to`/`move_by` use `pointer_to`/`pointer_by`. Delete every `Command::new("ydotool")` and the socket probing.
- [ ] **Step 2:** Existing unit tests in `mouse_jiggle.rs` pass unchanged.
- [ ] **Step 3:** By hand with Kavverna running from this worktree: jiggle on, pointer moves; `systemctl --user stop ydotool` first, so success cannot come from ydotool.
- [ ] **Step 4:** `grep -rn ydotool --include='*.rs' .` finds only CHANGELOG-free code paths: none in `features/` or `apps/`.
- [ ] **Step 5:** Commit: "Move the mouse jiggle from ydotool to KWin's fake input".

### Task 4: Pure text shaping: agreement, spoken punctuation, vocabulary

**Files:**
- Create: `features/dictation/Cargo.toml`, `features/dictation/src/lib.rs`,
  `features/dictation/src/agreement.rs`, `src/punctuation.rs`, `src/vocabulary.rs`
- Modify: `Cargo.toml` (member and path dependency)

**Interfaces:**
- Produces:
  - `pub struct Segment { pub text: String, pub start: Duration, pub end: Duration }`
  - `agreement::settled_prefix(previous: &[Segment], current: &[Segment], buffer_end: Duration) -> usize`: how many leading segments of `current` are settled: identical text (trimmed) to the same position in `previous`, and ending at least 1 s before `buffer_end`.
  - `punctuation::apply(text: &str, language: &str) -> String`
  - `pub struct Vocabulary { pub words: Vec<String>, pub replacements: Vec<(String, String)> }` with `fn prompt(&self) -> String` (words joined with ", " and a final "."), `fn correct(&self, text: &str) -> String` (case-insensitive whole-word replacement of each alias by its word).

- [ ] **Step 1: Failing tests** (exact strings from the spike):
```rust
// punctuation.rs
assert_eq!(apply("compara la salida con pactl y, coma, si hace falta, coma, abre un pull request.", "es"),
           "compara la salida con pactl y, si hace falta, abre un pull request.");
assert_eq!(apply("que no se coma la tarta", "es"), "que no se coma la tarta");
assert_eq!(apply("primera línea, punto y aparte, segunda", "es"), "primera línea.\n\nSegunda");
assert_eq!(apply("hola nueva línea adiós", "es"), "hola\nadiós");
assert_eq!(apply("first, comma, second", "en"), "first, second");
// vocabulary.rs
let v = Vocabulary { words: vec!["Kavverna".into(), "PipeWire".into()],
                     replacements: vec![("caverna".into(), "Kavverna".into()), ("pywire".into(), "PipeWire".into())] };
assert_eq!(v.prompt(), "Kavverna, PipeWire.");
assert_eq!(v.correct("sobre caverna, PyWire y la nueva"), "sobre Kavverna, PipeWire y la nueva");
assert_eq!(v.correct("cavernas"), "cavernas");
// agreement.rs: two passes agreeing on the first of two segments, both ending early enough
assert_eq!(settled_prefix(&prev, &cur, Duration::from_secs(10)), 1);
// a segment ending 0.5 s before the buffer end is never settled
```
- [ ] **Step 2:** `cargo test -p dictation` fails to compile.
- [ ] **Step 3:** Implement. Spoken commands for `es`: "coma" → ",", "punto y aparte" → ".\n\n" (capitalising what follows), "punto y seguido" and "punto" → ".", "nueva línea" → "\n", "dos puntos" → ":". For `en`: "comma", "full stop"/"period", "new line", "new paragraph". A command counts only when Whisper delimited it with punctuation or it stands as a whole clause between commas; otherwise it is a word.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit: "Shape dictated text: agreement, spoken punctuation, vocabulary".

### Task 5: The dictation session

**Files:**
- Create: `features/dictation/src/session.rs`, `src/source.rs`, `src/recognizer.rs`
- Test: `features/dictation/tests/session.rs`, fixtures generated at test time (no recorded voices in the repository)

**Interfaces:**
- Consumes: Task 4.
- Produces:
  - `pub trait AudioSource: Send { fn drain(&mut self, into: &mut Vec<f32>) -> Result<(), DictationError>; fn level(&self) -> f32; }`: 16 kHz mono f32, each call moves what arrived since the last one.
  - `pub struct WavSource` with `WavSource::open(path: &Path) -> Result<Self, DictationError>` (hound; resamples nothing: rejects anything but 16 kHz mono), delivering its samples at real time pace.
  - `pub trait Recognizer: Send { fn transcribe(&mut self, audio: &[f32], prompt: &str) -> Result<Vec<Segment>, DictationError>; }`
  - `pub struct Config { pub language: String, pub vocabulary: Vocabulary, pub live_every: Duration /* 500 ms */, pub live_window: Duration /* 25 s */ }`
  - `pub struct Progress { pub settled: String, pub tentative: String, pub level: f32, pub silent: bool }`
  - `pub struct Dictation` with `start(config, source: Box<dyn AudioSource>, recognizer: Box<dyn Recognizer>, on_progress: impl Fn(Progress) + Send + 'static) -> Result<Dictation, DictationError>`, `finish(self) -> Result<String, DictationError>`, `cancel(self)`.
  - `pub enum DictationError` (thiserror): `NoAudio`, `Recognizer(String)`, `Source(String)`.

- [ ] **Step 1: Failing tests** with a scripted recognizer that returns canned segments and records the lengths it was asked to decode:
  - `live_passes_settle_what_two_passes_agree_on`: after two passes returning the same first segment, `Progress.settled` holds it and `tentative` holds the rest.
  - `the_live_window_stays_bounded`: 60 s of audio from a synthetic source, no segment ever settles; no `transcribe` call receives more than 25 s (400 000 samples).
  - `silence_and_short_audio_skip_the_recognizer`: 0.2 s of audio, or 3 s of exact zeros, makes `finish` return `Ok("")` with zero recognizer calls, and `Progress.silent` is true for the zeros.
  - `finish_decodes_everything_once_and_shapes_it`: final text is the scripted final segments with `punctuation::apply` and `Vocabulary::correct` applied.
  - `cancel_returns_without_a_final_pass`.
- [ ] **Step 2:** Tests fail.
- [ ] **Step 3:** Implement. A worker thread drains the source every 50 ms; every `live_every` it decodes `audio[settled_sample..]` capped to the last `live_window`, settles via `settled_prefix`, advances `settled_sample` to the last settled segment's end. `finish` stops the worker and decodes the whole recording once (VAD and prompt are the recognizer's business), then shapes the text. `silent` means the last 1 s held only zeros.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit: "Run a dictation session with live words and a final pass".

### Task 6: Whisper recognizer and the main card

**Files:**
- Create: `features/dictation/src/whisper.rs`, `src/engine.rs`
- Modify: `features/dictation/Cargo.toml` (`whisper-rs = { version = "0.16", features = ["vulkan"] }`), workspace `Cargo.toml`
- Test: `features/dictation/tests/whisper.rs`

**Interfaces:**
- Consumes: `Recognizer`, `Segment` (Task 5).
- Produces:
  - `pub struct WhisperRecognizer` implementing `Recognizer`; `WhisperRecognizer::load(model: &Path, device: Device, language: &str) -> Result<Self, DictationError>`. Greedy decoding, temperature 0, `no_context`, single segment off, VAD from the bundled Silero model when its path is given in `load` (`Option<&Path>`), abort callback wired to a flag the session can raise.
  - `pub enum Device { Gpu(i32), Cpu }` and `pub fn main_device() -> Device`: among Vulkan devices, the discrete one with the most memory; an integrated one only if no discrete exists; `Cpu` if none. A `Some(index)` override from settings (C10) wins.
  - `pub struct Engine` with `Engine::new(loader: impl Fn() -> Result<Box<dyn Recognizer>, DictationError>, idle: Duration)`, `fn take(&mut self) -> Result<Box<dyn Recognizer>, DictationError>` (loads if not held), `fn give_back(&mut self, r: Box<dyn Recognizer>, now: Instant)`, `fn unload_if_idle(&mut self, now: Instant) -> bool`. Idle default 5 minutes.

- [ ] **Step 1: Failing tests:** `engine` unit tests with a counting loader: `take` twice with a `give_back` between loads once; `unload_if_idle` after the idle time drops it and the next `take` loads again; before the idle time it keeps it.
- [ ] **Step 2:** Implement `Engine`; tests pass.
- [ ] **Step 3:** Implement `WhisperRecognizer` and `main_device` (check the `whisper_rs::vulkan` module with Context7 for device enumeration).
- [ ] **Step 4:** Ignored test `#[ignore = "needs a model at $KAVVERNA_TEST_MODEL and a Vulkan device"] fn spanish_speech_comes_back_as_text()`: synthesises "Hola, esto es una prueba de dictado." with `espeak-ng -v es` into a temp WAV at 16 kHz mono (skips with a message if espeak-ng is missing), transcribes with `main_device()`, expects the text to contain "prueba de dictado".
- [ ] **Step 5:** Build with `CMAKE_PREFIX_PATH` set and `-D warnings`; run `KAVVERNA_TEST_MODEL=~/.local/share/whisper/ggml-large-v3-turbo.bin cargo test -p dictation -- --include-ignored`; the log names the NVIDIA card.
- [ ] **Step 6:** Commit: "Recognise speech with whisper.cpp on the main card".

### Task 7: PipeWire microphone

**Files:**
- Create: `features/dictation/src/microphone.rs`
- Modify: `features/dictation/Cargo.toml` (`pipewire`, `libspa` from the workspace)

**Interfaces:**
- Consumes: `AudioSource` (Task 5).
- Produces: `pub struct Microphone` implementing `AudioSource`; `Microphone::open(target: Option<&str>) -> Result<Microphone, DictationError>` capturing from the default source (or the named node) as F32LE, 1 channel, 16 000 Hz, letting PipeWire convert. Its own thread runs the PipeWire main loop; dropping `Microphone` stops it and the stream disappears from the graph. `level()` is the RMS of the last 50 ms.

- [ ] **Step 1:** Implement, following how `features/sound-mixer/src/session.rs` sets up its PipeWire loop.
- [ ] **Step 2:** Ignored test `#[ignore = "needs PipeWire and a microphone"] fn the_microphone_delivers_sixteen_kilohertz()`: open, wait 1 s, drained length between 14 000 and 18 000 samples; after drop, `pw-dump` shows no node named after the stream.
- [ ] **Step 3:** Build and run the ignored test here.
- [ ] **Step 4:** Commit: "Capture the microphone for dictation through PipeWire".

### Task 8: End-to-end check from the command line

**Files:**
- Create: `features/dictation/examples/dictate.rs`

- [ ] **Step 1:** Example: `cargo run -p dictation --example dictate -- <model> [seconds]` records from the microphone for the given seconds (default 8), prints each `Progress` on one line (settled, then tentative in brackets), then the final text.
- [ ] **Step 2:** Run it here with turbo and speak; the final text is correct Spanish and the NVIDIA card is named in the log.
- [ ] **Step 3:** Update the master plan: tick P1.1, P1.3, P2.1, P2.2 and add a Replan log line with anything learnt.
- [ ] **Step 4:** Commit: "Add a command line check for dictation".
