# Dictation in the App Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The author presses `Meta+H`, speaks, sees the bottom pill with live
words, and the text lands at once in the window where he started; models are downloaded,
switched and deleted from settings.

**Architecture:** The dictation core (previous plan) gains a model catalogue with a verified
downloader. `kde-bridge` learns to remember and refocus a window through KWin scripts. The shell
gets a `dictation_state` loop (starts and stops with its enable key, holds the `Engine`, runs the
hold/tap state machine, delivers text) and a `dictation_view` QObject feeding a layer-shell pill
and a settings section. Wiring follows today's per-utility pattern; consolidating that wiring is
part 3 of the master plan and comes after (replan 2026-12-05).

**Tech Stack:** Rust 2024, cxx-qt 0.10, QML with layer-shell-qt, zbus 5, whisper-rs 0.16,
ureq with rustls (no OpenSSL), sha2.

**Spec:** `docs/superpowers/plans/2026-12-05-dictation-and-architecture.md` (D2-D5, D7-D9, D11;
C2-C5, C7-C10; P1.2, P2.3, P3, P4, P5.3).

## Global Constraints

- Everything from the dictation core plan's Global Constraints holds: no Qt outside the shell,
  no external programs at run time, `-D warnings`, one heavy build at a time through
  `flock /tmp/kavverna-build.lock` with `CMAKE_PREFIX_PATH=$HOME/.cache/kavverna-spike/prefix`
  and `CARGO_BUILD_JOBS=4`, `free -h` first, ignored tests say what they need, domain names,
  comments only for why, no AI attribution, Context7 before using a library API.
- Network only for a model download the person started (D5). No request at start-up.
- Every colour and repeated size in QML comes from `Theme.qml`; shared controls (`Toggle`,
  `PillButton`, `IconButton`, `ChoiceRow`, `SettingRow`) instead of stock ones; integer pixel
  sizes; icons through `Kirigami.Icon`; no explanatory text under controls (tooltips only).
- `#[qproperty]` becomes camelCase in QML (`getX`/`setX`); write properties by assignment,
  call only `#[qinvokable]` names.
- Settings keys are named once; renaming a key after release orphans the person's choice.

## Review Focus

- **Focus changed while speaking.** Text goes to the window where dictation started; if it has
  closed, the text stays on the clipboard and the pill says "Copied". Task 2 and Task 5.
- **A tap versus a hold.** Pressed then Released within 350 ms starts hands-free dictation; a
  later Pressed ends it. Pressed held longer ends on Released. Repeated presses while finishing
  are ignored. Task 5's state machine tests.
- **No model yet.** Pressing the key with no model installed opens settings on the dictation
  section instead of recording. Task 5.
- **A download interrupted or corrupted.** A partial file resumes; a checksum mismatch deletes
  the file and reports it; nothing half-written is ever offered as installed. Task 3.
- **Switching dictation off frees the card.** The model leaves video memory within one loop
  tick of the setting going off. Task 5, checked with `nvidia-smi` in Task 8.

---

### Task 0: What the core's final review settled

Done in the core plan's fix wave (commits b538bc5..00619ef). The core API this plan builds on:
`Dictation::start` is infallible (a failed first drain comes back at `finish`/`cancel`);
`finish(self) -> (Result<String, DictationError>, Option<Box<dyn Recognizer>>)`;
`cancel(self) -> Option<Box<dyn Recognizer>>` returns promptly (the session owns the abort flag);
`Engine::take` returns `DictationError::Busy` while a recognizer is lent out and
`Engine::give_back(Option<Box<dyn Recognizer>>)` must follow every `take`, with `None` after a
dropped dictation; `Progress::since_audio` tells how long since audio last arrived. Two shell
rules come from that review: no `Progress` for 1.5 s while listening means the microphone failed
(phase `Failed`); open `Microphone` first, then `Engine::take`, then `Dictation::start`, so the
model load hides behind the first second of speech.

### Task 1: Catalogue entry and settings keys

**Files:**
- Modify: `domain/feature-catalog/src/lib.rs`, `src/descriptor.rs`, `tests/identity.rs`
- Modify: `apps/kavverna-shell/src/settings.rs`

**Interfaces:**
- Produces: `Feature::Dictation` with id `"dictation"`; descriptor: title "Dictation", group
  `Group::Tools`, icon `"audio-input-microphone"`, energy `EnergyProfile::Idle`, readiness
  `Built`, `enable_keys: &["dictation.enabled"]`, summary "Speak and have the words pasted where
  you are typing".
- Settings constants: `DICTATION_ENABLED` (from the catalogue), `DICTATION_MODEL: &str =
  "dictation.model"` (file name, default `""`), `DICTATION_LANGUAGE = "dictation.language"`
  (default `"es"`), `DICTATION_WORDS = "dictation.words"` (texts), `DICTATION_REPLACEMENTS =
  "dictation.replacements"` (texts, each `alias\tword`), `DICTATION_CARD = "dictation.card"`
  (integer, `-1` automatic).

- [ ] **Step 1:** Add `"dictation"` to both hard-coded lists in `tests/identity.rs`; run
      `cargo test -p feature-catalog`; it fails.
- [ ] **Step 2:** Add the variant and descriptor; tests pass.
- [ ] **Step 3:** Add the settings constants with their defaults beside them; the shell builds.
- [ ] **Step 4:** Commit: "Catalogue dictation and its settings".

### Task 2: Remember and refocus a window through KWin

**Files:**
- Create: `desktop/kde-bridge/src/windows.rs`; Test: `desktop/kde-bridge/tests/windows.rs`

**Interfaces:**
- Produces: `pub struct WindowRef { pub id: String, pub output: String }` (KWin `internalId`
  and the output name the window is on); `pub async fn active_window(connection:
  &zbus::Connection) -> Result<Option<WindowRef>, WindowError>`; `pub async fn
  activate(connection: &zbus::Connection, window: &WindowRef) -> Result<bool, WindowError>`
  (false when the window no longer exists).
- Approach: serve a one-shot zbus object at a unique path on the caller's connection, load a
  KWin script through `org.kde.kwin.Scripting.loadScript` that calls back with `callDBus` to
  that path (`report(id, output)`), run it, await the report with a 1 s timeout, unload the
  script by name. `activate` loads a script that finds the window by `internalId` and sets
  `workspace.activeWindow`, reporting whether it found it the same way. Script files go in
  `$XDG_RUNTIME_DIR/kavverna/` with 0600 permissions.

- [ ] **Step 1:** Ignored tests (`#[ignore = "needs KWin"]`): `active_window` returns
      `Some` with a non-empty id and output; `activate` of that same window returns `true`;
      `activate` of `WindowRef { id: "{00000000-0000-0000-0000-000000000000}", .. }` returns
      `false`; no `kavverna-*` script stays loaded afterwards (`isScriptLoaded`).
- [ ] **Step 2:** Implement; run the ignored tests here (they change focus to the window that
      already has it).
- [ ] **Step 3:** Commit: "Remember and refocus windows through KWin scripts".

### Task 3: Model catalogue and verified downloads

**Files:**
- Create: `features/dictation/src/models.rs`; Test: `features/dictation/tests/models.rs`
- Modify: `features/dictation/Cargo.toml` (`ureq` with rustls, `sha2`)

**Interfaces:**
- Produces:
  - `pub struct Model { pub id: &'static str, pub file: &'static str, pub bytes: u64, pub
    sha256: &'static str, pub multilingual: bool }` and `pub const CATALOGUE: &[Model]` with
    exactly these entries (base URL `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/`):

| id | file | bytes | sha256 |
|---|---|---|---|
| base | ggml-base.bin | 147951465 | 60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe |
| small | ggml-small.bin | 487601967 | 1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b |
| medium | ggml-medium.bin | 1533763059 | 6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208 |
| turbo-q5 | ggml-large-v3-turbo-q5_0.bin | 574041195 | 394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2 |
| turbo | ggml-large-v3-turbo.bin | 1624555275 | 1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69 |
| large-v3 | ggml-large-v3.bin | 3095033483 | 64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2 |

  - `pub const VAD: Model` = `ggml-silero-v5.1.2.bin`, 885098 bytes, sha256
    `29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf`, from
    `https://huggingface.co/ggml-org/whisper-vad/resolve/main/`. Downloaded together with the
    first model, never on its own.
  - `pub struct ModelStore(PathBuf)` rooted at `$XDG_DATA_HOME/kavverna/models` (0700): `fn
    installed(&self) -> Vec<&'static Model>` (complete files only), `fn path(&self, m: &Model)
    -> PathBuf`, `fn delete(&self, m: &Model) -> io::Result<()>`.
  - `pub fn download(space: &ModelStore, model: &Model, base_url: &str, progress: impl
    FnMut(u64, u64), cancel: &AtomicBool) -> Result<(), DownloadError>`: writes to
    `<file>.part`, resumes with an HTTP `Range` header when a `.part` exists, verifies the
    SHA-256 of the whole file, then renames atomically; a mismatch deletes the `.part` and
    returns `DownloadError::Checksum`.
  - `pub fn recommend(memory_bytes: Option<u64>, discrete: bool, language: &str) -> &'static
    Model`: discrete card with 4 GiB or more gives `turbo`; otherwise `small`; any language
    always gets a multilingual model (all catalogue entries are).

- [ ] **Step 1: Failing tests** against a local `std::net::TcpListener` server in the test
      file serving a small fake model (the test passes its own `Model` with the right sha256 of
      the fake bytes): full download verifies and renames; a server that drops the connection
      half-way leaves a `.part`, and a second call resumes with `Range: bytes=<n>-` and
      completes; wrong bytes give `Checksum` and leave no file; `cancel` set mid-download stops
      and keeps the `.part`; `installed()` never lists a `.part`.
- [ ] **Step 2:** `recommend` unit tests: (8 GiB, discrete) → turbo; (2 GiB, discrete) →
      small; (None, integrated) → small.
- [ ] **Step 3:** Implement; tests pass. No test touches the real network.
- [ ] **Step 4:** Commit: "Download speech models with resume and checksum".

### Task 4: Deliver text where dictation started

**Files:**
- Create: `apps/kavverna-shell/src/dictation_delivery.rs`

**Interfaces:**
- Consumes: `SyntheticInput` (`desktop/synthetic-input`), `windows::{active_window, activate}`
  (Task 2), `clipboard_history::selection::{SelectionWatcher, Selection, Payload}`.
- Produces: `pub enum Delivered { Pasted, Copied }`; `pub fn deliver(text: &str, target:
  Option<&WindowRef>) -> Delivered`: reads the current clipboard text (if any), offers `text`
  on clipboard and primary (without the internal marker, so the history records the dictation),
  refocuses `target` (if it is gone, stop here and return `Copied`), waits 80 ms, sends
  `[LeftShift, Insert]`, waits 500 ms, then puts the previous text back on the clipboard only
  if there was previous text (non-text content is not restored; the history still holds it).
  Uses its own short-lived `SelectionWatcher`, so delivery works whether or not clipboard
  history is installed.

- [ ] **Step 1:** Implement.
- [ ] **Step 2:** Ignored live test `#[ignore = "needs KWin and a Ghostty window titled kvdeliver"]`
      is not required; Task 8 checks delivery by hand in Ghostty, Konsole, Kate and a browser.
- [ ] **Step 3:** Shell builds with `-D warnings`.
- [ ] **Step 4:** Commit: "Paste dictated text into the window it was meant for".

### Task 5: The dictation loop in the shell

**Files:**
- Create: `apps/kavverna-shell/src/dictation_state.rs`
- Modify: `apps/kavverna-shell/src/main.rs`, `src/shortcuts.rs`, `src/selftest.rs`

**Interfaces:**
- Produces:
  - `pub enum Phase { Off, Idle, Loading, Listening, Thinking, Pasted, Copied, NoModel, Failed }`
  - `pub struct Snapshot { pub phase: Phase, pub settled: String, pub tentative: String, pub
    level: f32, pub silent: bool, pub elapsed: Duration, pub output: String /* screen for the
    pill */, pub download: Option<(String, u64, u64)> }`
  - `pub fn get() -> Snapshot`, `pub fn send(command: Command) -> bool` with `pub enum Command
    { KeyPressed, KeyReleased, Cancel, Download(&'static str), CancelDownload, Delete(&'static
    str), Use(&'static str) }`.
  - `pub fn run(on_change: impl Fn())`: starts and stops with `dictation.enabled` (the
    clipboard_state pattern); while on it holds `Engine` (idle unload 5 minutes, checked every
    loop tick); while off it holds nothing, so the model leaves video memory.
  - Pure `pub struct Trigger` state machine: `fn pressed(&mut self, now: Instant) -> Action`,
    `fn released(&mut self, now: Instant) -> Action` with `pub enum Action { Start, Finish,
    Nothing }`; tap threshold 350 ms.
- Shortcut: action `"dictate"`, friendly "Dictate", default `META | b'H'` (decided by the author: a Meta chord never reaches a terminal as Esc, so it cannot interrupt a coding agent if Kavverna is closed), gated on
  `Feature::Dictation`; `Pressed`/`Released` map to `KeyPressed`/`KeyReleased`.
- Start: remember `active_window()` (its output names the pill's screen), open `Microphone`,
  `Engine::take`, start `Dictation` with `Config { language, vocabulary from settings, .. }`.
  If no model is installed, phase `NoModel` and open settings on the dictation section.
  Finish: `Dictation::finish`, `give_back`, `deliver`, phase `Pasted` or `Copied` for 900 ms,
  then `Idle`. Cancel: lower nothing that is not raised, `cancel`, `give_back`, phase `Idle`.
- selftest lines: "Vulkan device for dictation" (needed false, present when `main_device()` is a
  GPU) and "Dictation model" (needed false, present when one is installed).

- [ ] **Step 1: Failing tests** for `Trigger`: hold 600 ms → `Start` then `Finish` on release;
      tap 100 ms → `Start`, release `Nothing`, next press `Finish`; presses while finishing →
      `Nothing`; release without press → `Nothing`.
- [ ] **Step 2:** Implement `Trigger`; tests pass.
- [ ] **Step 3:** Implement the loop, shortcut and selftest; shell builds and its tests pass
      (`cargo test -p kavverna-shell`).
- [ ] **Step 4:** Commit: "Run dictation from a shortcut".

### Task 6: The pill

**Files:**
- Create: `apps/kavverna-shell/src/dictation_view.rs`, `apps/kavverna-shell/qml/Dictation/DictationPill.qml`, `qml/Dictation/TorchMark.qml`
- Modify: `apps/kavverna-shell/build.rs` (RUST list), `qml/main.qml`

**Interfaces:**
- Consumes: `dictation_state::{get, send, Snapshot, Phase}`.
- Produces: QObject `DictationView` (`#[qml_element]`) with properties `phase: i32`,
  `settled: QString`, `tentative: QString`, `level: f32`, `silent: bool`, `elapsed: i32`
  (seconds), `output: QString`, plus invokables `attach()`, `cancel()`; `pub fn publish()`
  queues `apply(get())` like `clipboard_view::publish`.
- Pill (D11): layer-shell `Window`, `LayerOverlay`, `KeyboardInteractivityNone`, anchored
  bottom with a bottom margin of `Theme.pad * 4`, on the screen named by `output` (fallback the
  first screen), width `min(640, screen width - 2 * Theme.pad * 4)`, radius
  `Theme.radiusSurface`, background `Theme.raised` with `Theme.hairline` border. Left: `TorchMark`
  (the Kavverna mark with its `markTop`/`markBottom` gradient; while listening its glow follows
  `level`, while thinking it flickers, `Theme.motionCalm`); centre: settled text in
  `primaryText`, tentative in `mutedText`, up to three lines then scrolls to the end; right:
  elapsed `m:ss` in `secondaryText` and an `IconButton` with `dialog-cancel` that calls
  `cancel()`. While thinking a soft light sweeps across the text once per `Theme.motionCalm * 3`.
  `silent` shows the mark dimmed (`Theme.gone`) with no text change. `Pasted` and `Copied` show
  a check or a clipboard icon for 900 ms then fade out (`Theme.motionQuick`). `NoModel` and
  `Failed` never show the pill.
- [ ] **Step 1:** Implement the view and register it; add `DictationView { id: dictation;
      Component.onCompleted: attach() }` and the pill to `main.qml`, shown when `phase` is
      Loading, Listening, Thinking, Pasted or Copied.
- [ ] **Step 2:** Run Kavverna from the worktree with `QT_LOGGING_RULES='qt.qml.*=true'` once
      and confirm no QML warnings for the new files.
- [ ] **Step 3:** Commit: "Show dictation in a pill at the bottom of the screen".

### Task 7: Settings section and privacy wording

**Files:**
- Modify: `apps/kavverna-shell/src/dictation_view.rs` (settings properties and invokables),
  `qml/Settings/SettingsPage.qml`, `qml/main.qml`, `README.md`, `docs/PRIVACY.md`

**Interfaces:**
- `DictationView` gains: `models_json: QString` (catalogue rows: id, label, size text,
  installed, in use, recommended, downloading progress 0..1), `language: QString`,
  `words: QString` (comma separated), `card: i32`, `cards_json: QString`; invokables
  `download(id)`, `cancel_download()`, `delete(id)`, `use_model(id)`, `set_language(code)`,
  `set_words(text)`, `set_card(index)`.
- Section "DICTATION", visible when `shows("dictation")`: a row per model (label, size, a
  "Recommended" badge, `PillButton` "Download" with progress while downloading, "Use" when
  installed and not in use, `ConfirmButton` delete); `ChoiceRow` for language (Español `es`,
  English `en`, Automatic `auto`); a text field for vocabulary words; `ChoiceRow` for the card
  (Automatic plus `cards()`).
- README and PRIVACY: the network sentence becomes: Kavverna connects to the network only to
  download a speech model you ask for, from huggingface.co, verified by checksum, and, if you
  switch it on, to check GitHub for updates (the second clause lands with self-update; write
  only the first now).

- [ ] **Step 1:** Implement; QML loads without warnings.
- [ ] **Step 2:** Commit: "Choose, download and delete dictation models in settings".

### Task 8: Install locally and check by hand

- [ ] **Step 1:** Build release with `-D warnings`; back up `~/.local/bin/kavverna-shell` to
      `~/.local/bin/kavverna-shell.before-dictation`; stop the running Kavverna; copy the new
      binary; start it as the autostart entry does.
- [ ] **Step 2:** In settings, download turbo (1.6 GB) through the app and confirm the file's
      SHA-256 matches the catalogue.
- [ ] **Step 3:** With the author: hold `Meta+H` and dictate into Ghostty running a coding
      agent; tap for hands-free into Kate; click another window while speaking and confirm the
      text lands in the first; dictate into a browser field and VS Code; switch dictation off
      and confirm with `nvidia-smi` that the model left video memory.
- [ ] **Step 4:** Update the master plan: tick P1.2, P2.3, P3.1-P3.3, P4.1-P4.5, P5.3; Replan log.
