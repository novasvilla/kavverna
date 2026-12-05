# Tools Page and Campfire Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The dictation pill burns with Kavverna's own mark in the theme's colours (P4b.4), and
the panel's Tools page gains quick toggles (T1), a `Meta+K` shortcut guide (T3) and file
transcription to text or subtitles (T2).

**Architecture:** Desktop calls live in `desktop/kde-bridge` (zbus, no Qt); file decoding and
subtitle writing live in a new `features/transcription` crate that borrows the dictation
engine; the shell adds one state/view pair per tool and QML on the Tools page. Each tool is a
catalogue feature in the Tools group, so it can be removed and switched like any other.

**Tech Stack:** Rust 2024, zbus 5, whisper-rs 0.16 (through `features/dictation`), symphonia
(pure Rust demuxing and decoding) with libopus for Opus tracks, rubato for resampling, cxx-qt
0.10, QtQuick Shapes, LayerShellQt.

**Spec:** `docs/superpowers/plans/2026-12-05-dictation-and-architecture.md` (P4b.4, D4, D15, D17,
D18, C13; section 3b).

## Global Constraints

- Nothing to install apart from Kavverna (D4). A new system library becomes a `depends` in
  `packaging/PKGBUILD` and `.SRCINFO` (libopus: `opus`), never a separate download.
- One external program, approved by the author (D17): `plasma-apply-lookandfeel` for dark mode.
  Everything else in-process or through D-Bus.
- Network: none. File transcription uses a model already on disk; with none, it offers the
  dictation model download that exists today.
- Every colour and repeated dimension from `Theme.qml`; icons through `Kirigami.Icon`; no
  explanatory text under controls, tooltips instead (global UI rule).
- Never press lock, screens off, dark mode or night light on the author's live desktop from a
  test or a check: those are by hand, by him. Unit tests cover the pure parts; D-Bus calls are
  proven by introspection or in a separate D-Bus session.
- Builds through `flock /tmp/kavverna-build.lock` with
  `CMAKE_PREFIX_PATH=$HOME/.cache/kavverna-spike/prefix`, `RUSTFLAGS="-D warnings"`,
  `CARGO_BUILD_JOBS=2..4`, `nice`, `free -h` first (stop if swap > 22 GiB or available < 6 GiB).
  Context7 before using a library API. Domain names, comments only for why, no AI attribution,
  commit by explicit path.

## Review Focus

- **A file with no audio track, or one FFmpeg cannot open**: a clear "No sound in this file"
  state, nothing written. Task 4.
- **Transcribing while a dictation runs, or dictating while a file is transcribed**: whichever
  started second is refused with Busy; neither breaks the other. Task 4.
- **A subtitle file already next to the source**: never overwritten; `name (2).srt`. Task 4.
- **No removable disk mounted**: the eject button is disabled, not hidden, so the row does not
  jump. Task 2.
- **The guide opened twice, or Esc while searching**: one overlay; Esc clears the search first,
  then closes. Task 3.

---

### Task 1: The campfire in the pill (P4b.4)

**Files:**
- Modify: `apps/kavverna-shell/qml/Dictation/TorchMark.qml` (or replace it with
  `Campfire.qml` and update `DictationCapsule.qml`), `apps/kavverna-shell/qml/Theme.qml`
  (fire colours per theme)

**Design (author's direction: "the logo with a fire like that one, in the colours of the theme in
use"):**
- The body is Kavverna's mark, the same path as `qml/Shared/Mark.qml` (reuse it as a component,
  do not copy the path), sitting where the flame's base was; the flame keeps today's two-tongue
  licking and rises from the top of the mark, reacting to `heat` (voice) as now.
- Colours come from the theme in use: Torch keeps the designer's amber (`#ffab03` to `#fff612`);
  Tide and Ember burn in their own `accent` with `ember` at the base, light and dark. Add
  `fireCore`, `fireEdge` and `fireBase` to `Theme.qml` and use nothing else.
- The firelight on the pill follows the same colours. A still clock is a still fire, as today;
  the hidden pill runs no animation (the earlier CPU fix stays).
- Mark legible at the pill's size (the capsule's current height), on light and dark ground.

- [x] **Step 1:** Implement; build; run a scratch copy of the pill in a separate D-Bus session
      (as earlier QML checks did) and take screenshots in Torch, Tide and Ember, light and dark,
      listening and thinking, saved under the plan's workspace for the author.
- [x] **Step 2:** Commit: "Burn Kavverna's mark in the dictation pill".

### Task 2: Quick toggles (T1)

**Files:**
- Create: `desktop/kde-bridge/src/desktop_settings.rs`, `desktop/kde-bridge/src/removable.rs`,
  `apps/kavverna-shell/src/quick_toggles_state.rs`, `src/quick_toggles_view.rs`,
  `qml/MenuPanel/QuickToggles.qml`
- Modify: catalogue (`Feature::QuickToggles`, id `quick-toggles`, Tools group, enable key
  `quick-toggles.enabled`, on by default), `ToolsSection.qml`, `utilities.rs`, `build.rs` if A1
  has not landed

**Interfaces:**
- `desktop_settings::lock_screen()`: `org.freedesktop.ScreenSaver` `/ScreenSaver` `Lock`.
- `desktop_settings::screens_off()`: KGlobalAccel component `org_kde_powerdevil`, action
  `Turn Off Screen`, invoked through the component's `invokeShortcut`.
- `desktop_settings::dark() -> bool` and `set_dark(bool)`: read `[KDE] LookAndFeelPackage` from
  `kdeglobals`; the pair is `DefaultLightLookAndFeel` / `DefaultDarkLookAndFeel` from the same
  group when set, otherwise `org.kde.breeze.desktop` / `org.kde.breezedark.desktop`; apply with
  `plasma-apply-lookandfeel -a <package>` (D17). The config root is a parameter (discovery
  rule in CLAUDE.md).
- `desktop_settings::night_light() -> NightLight { available, on }` and
  `set_night_light(bool)` (D18: on means warm now, whatever the schedule or the hour). State
  from `org.kde.KWin.NightLight` on `/org/kde/KWin/NightLight` (`available`, `enabled`,
  `running`, `inhibited`). On: remember the `[NightColor]` values `Active`, `Mode` and
  `NightTemperature` from `kwinrc` (in Kavverna's state dir, so a restart in between still
  restores them), write `Active=true`, `Mode=Constant`, `NightTemperature=4500` in-process
  (group, keys and the `Constant` choice as `/usr/share/config.kcfg/nightlightsettings.kcfg`
  names them; every other line of `kwinrc` kept byte for byte, atomic write), then call
  `org.kde.KWin` `/KWin` `reconfigure`. Off: write back what was remembered (absent keys
  removed) and `reconfigure`. Night light running by its own schedule when the button is
  pressed off: `inhibit`, keeping the cookie, `uninhibit` on the next press. The config root is
  a parameter.
- `removable::mounted() -> Vec<Removable { label, device }>` and `eject_all()`: UDisks2 drives
  that are `Removable` or `Ejectable` with mounted filesystems; unmount each filesystem, then
  `Eject` (falling back to `PowerOff`). Never touches a non-removable drive.
- QML: one row of five `IconButton`s with tooltips (dark mode, night light, lock, screens off,
  eject); dark mode and night light show their state as a selected button.

- [ ] **Step 1:** Tests for the pure parts: the light/dark pair from a sample `kdeglobals`
      (tempdir root), the restore record for night light, the removable filter over sample
      UDisks2 property maps (a USB stick yes, the system NVMe no).
- [ ] **Step 2:** Implement; build; introspect every D-Bus member used and record it in the
      report; no button pressed on the live desktop.
- [ ] **Step 3:** Commit: "Quick toggles on the Tools page".

### Task 3: Shortcut guide (T3)

**Files:**
- Create: `desktop/kde-bridge/src/shortcut_list.rs`, `apps/kavverna-shell/src/guide_state.rs`,
  `src/guide_view.rs`, `qml/Guide/ShortcutGuide.qml`
- Modify: catalogue (`Feature::ShortcutGuide`, id `shortcut-guide`, Tools group, enable key
  `shortcut-guide.enabled`, on by default), the shortcut table (the action table if A2 has
  landed: `ShowShortcutGuide`, id `shortcut-guide`, `Meta+K`), `main.qml` or the window list

**Interfaces:**
- `shortcut_list::all() -> Vec<Group { component: String, entries: Vec<Entry { action:
  String, keys: Vec<String> }> }>` from `org.kde.KGlobalAccel` `allComponents` and each
  component's `allShortcutInfos`; entries without keys are left out; groups sorted by name,
  Kavverna's first.
- `shortcut_list::describe(keys: i32) -> String` in Plasma's words (`Meta+Shift+K`, `Print`,
  `Volume Up`), pure and tested over a table.
- Overlay: a layer surface centred on the screen with the pointer, keyboard focus on demand,
  a search field focused on open, groups laid out in columns, Esc clears the search then closes,
  a click outside closes. Reads the list fresh on every open. Styled like the panel (Theme,
  Card), wide enough for three columns on a 1440p screen.

- [ ] **Step 1:** Tests: `describe` table (modifiers order, letters, function keys, media
      keys); grouping and filtering of a sample `allShortcutInfos` answer.
- [ ] **Step 2:** Implement; build; open it in a separate D-Bus session against the real
      KGlobalAccel read-only and screenshot it for the author.
- [ ] **Step 3:** Commit: "Show every global shortcut with Meta+K".

### Task 4: Transcribe a file (T2)

**Files:**
- Create: `features/transcription/{Cargo.toml,src/lib.rs,src/decode.rs,src/subtitles.rs}`,
  `apps/kavverna-shell/src/transcription_state.rs`, `src/transcription_view.rs`,
  `qml/MenuPanel/TranscriptionCard.qml`
- Modify: workspace `Cargo.toml`, catalogue (`Feature::FileTranscription`, id
  `file-transcription`, Tools group, enable key `file-transcription.enabled`, on by default),
  `packaging/PKGBUILD` and `.SRCINFO` (`opus` in `depends`), `.github/workflows/*` (libopus in
  CI), README feature list, `ToolsSection.qml`

**Interfaces:**
- `decode::to_speech(path: &Path, cancel: &AtomicBool) -> Result<Vec<f32>, DecodeError>`:
  the first audio track through symphonia (features `isomp4`, `aac`, `mkv`, `ogg`, `wav`,
  `mp3`, `flac`, `vorbis`, `alac`, `pcm`), Opus tracks through libopus (the `opus` crate,
  registered as a symphonia decoder or decoded beside it), downmixed and resampled to 16 kHz mono
  f32 with rubato; errors `NoSound`, `UnsupportedSound` (HE-AAC, AC-3, DTS and the rest, named
  in the message), `Unreadable`, `Cancelled`. Context7 for symphonia, opus and rubato first.
- `subtitles::{srt, vtt, text}(segments: &[Segment { start: Duration, end: Duration, text:
  String }]) -> String`; lines wrapped at 42 characters, two lines at most per cue.
- `lib::transcribe(path, engine, language, format, progress, cancel) -> Result<PathBuf,
  TranscriptionError>`: decodes, runs the dictation engine's recognizer over the whole file with
  segment timestamps (the VAD timestamp mapping the dictation crate already has), writes
  `<stem>.<srt|vtt|txt>` next to the source, never overwriting (`<stem> (2).srt`). Uses the
  dictation's model and language; the engine is taken and given back as dictation does, so a
  running dictation makes it Busy and the other way round.
- Card on the Tools page: a "Transcribe a file" button opening the desktop's file dialog
  (audio and video filters) and a drop target on the card; a three-way choice Text / SRT / VTT;
  progress with cancel; when done, "Show in folder" (`org.freedesktop.FileManager1`
  `ShowItems`) and "Copy text".

- [ ] **Step 1:** Tests: `srt`/`vtt`/`text` output over sample segments (timestamps
      `00:01:02,500` and `00:01:02.500`, wrapping); the next free file name; decoding a WAV and
      small MP4/AAC, WebM/Opus and MP3 fixtures made once with the system `ffmpeg` from a
      synthetic tone and committed under `features/transcription/tests/fixtures/` (a few KB
      each; `ffmpeg` is a tool for making fixtures, never a runtime dependency); a file with no
      audio returns `NoSound`.
- [ ] **Step 2:** Implement; build; transcribe the author's Spanish recordings
      (`~/.cache/kavverna-spike/voice/voz/*.wav`, kept outside the repository) to SRT and check the timestamps against the audio.
- [ ] **Step 3:** Commit: "Transcribe audio and video files to text or subtitles".
