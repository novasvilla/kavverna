# Architecture Implementation Plan: lifecycle, wiring, actions

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every utility starts and stops with its switch and frees what it holds (A3); what a
utility wires up in the shell lives in one place and Settings is one file per section (A1);
shortcuts, tray and D-Bus come from one action table (A2).

**Architecture:** No registry and no trait object (the removed `feature-runtime` stays removed).
A small `switch.rs` (`Running`, `Switch<W>`) and a `utilities.rs` that is the one file naming each
utility drive start/stop from a settings change signal; `pages.rs` holds the panel's pages;
`actions.rs` holds the actions. Settings keys and feature ids never change.

**Spec:** `docs/superpowers/plans/2026-12-05-dictation-and-architecture.md` part 3 and D9; the
review of 2026-12-05 (candidates 1, 2, 3).

## Global Constraints

- Only `apps/kavverna-shell` knows Qt; `feature-catalog` depends on no feature crate.
- No settings key or feature id is renamed. The nine enable keys nobody read until now
  (volume-mixer, output-switcher, microphone-tools, system-monitor, network-monitor,
  agent-usage, clipboard-auto-clear, clipboard-transform, keep-awake) default to **on**, so an
  upgrade switches nothing off.
- Behaviour stays the same apart from utilities really stopping when switched off. D-Bus methods
  of a switched-off or removed utility answer as they do today, with no new error (decided by the
  author, 2026-12-05).
- Every commit builds with `RUSTFLAGS="-D warnings" cargo build -p kavverna-shell` and passes
  `cargo test -p kavverna-shell` plus `cargo test --workspace --exclude kavverna-shell`. Builds go
  through `flock /tmp/kavverna-build.lock` with `CMAKE_PREFIX_PATH=$HOME/.cache/kavverna-spike/prefix`,
  `CARGO_BUILD_JOBS=4`, `free -h` first.
- Threads get names of at most 15 characters (`kavverna-mixer`, ...), so `ps -T` can tell them apart.
- Domain names, comments only for why, no AI attribution, commit by explicit path.

## A3. Every utility starts and stops with its switch

| Key | What switching it off drops |
|---|---|
| volume-mixer, output-switcher, microphone-tools | the PipeWire connection and thread, once all three are off |
| system-monitor, network-monitor | the sampler restarts when the (system, network) pair changes; both off drops NVML, the processor reader and the history |
| system-monitor (process folds) | the fold thread and its card samplers |
| agent-usage | the reader thread and its meter |
| keep-awake | releases the hold without writing `HOLD_UNTIL`, drops `KeepAwake` and its runtime; the loop keeps running while jiggle is on |
| clipboard-auto-clear | becomes the master switch over its three settings; drops the session watch and its bus connection |
| clipboard-transform | joins the clipboard's `wanted_in`; hides the panel's Transform buttons |
| clipboard-history, clean-url, dictation, shelf.edge-strip, theme | unchanged |

Interfaces:
- `Descriptor { .., pub switched_on_by_default: bool }` in the catalogue.
- `settings.rs`: `switched_on_in(prefs, feature) -> bool` (installed and its bool key; Themes:
  installed only), `switched_on(feature)`, `wait_for_change(seen: u64) -> u64` (Condvar notified in
  `update()`).
- `switch.rs`: `Running::spawn(name, stop: fn(), body) -> Option<Running>` whose `Drop` calls
  `stop`, joins and logs "<name> stopped"; `Switch<W: Copy + PartialEq>::new(start)` and
  `follow(&mut self, wanted: Option<W>)` (start, stop, or restart when `W` changed).
- `utilities.rs`: `Wants { sound, sampled: Option<Sampled>, folds, agents, awake:
  Option<AwakeWants>, session_watch }`, `wants_in(prefs)`, `serve(bus, tray)` spawning
  `kavverna-switch` (wait for a change, then follow every switch, outside the settings lock).
- Each utility's state module: `start(..) -> Option<Running>` and a `fn stop()` that unblocks its
  loop, clears its statics and publishes empty. Mixer `COMMANDS` and `command::COMMANDS` become
  `Mutex<Option<_>>`; the keep-awake restore runs once per process (`static RESTORED: AtomicBool`).

- [x] A3.1 Catalogue defaults with a test pinning all of them; `switched_on_in` used by dictation's
      and the clipboard's existing checks. No behaviour change.
- [x] A3.2 `switch.rs`, `wait_for_change`, `utilities.rs`, first consumer agent usage
      (`kavverna-agents`, `kavverna-switch`); `main.rs` calls `utilities::serve`.
- [x] A3.3 Vitals (`kavverna-vitals`) and process folds (`kavverna-procs`).
- [x] A3.4 Mixer (`kavverna-mixer`).
- [x] A3.5 Awake loop (`kavverna-awake`): channel per start, `KeepAwake` as `Option`, tray resets
      on stop.
- [x] A3.6 Auto-clear session watch (abort in `stop`) and transform joining `wanted_in`.
- [x] A3.7 Switches in the interface: `features_view` gains `switched_on` and
      `choose_switched_on(id, on)`; a Toggle row per new key in its Settings section; panel pages
      hide a switched-off utility the way they hide a removed one (author, 2026-12-05);
      Transform buttons hide.
- [x] A3.8 Rewrite "How a feature runs" in CLAUDE.md; tick A3 in the master plan.

Tests (shell): `every_bool_enable_key_switches_its_utility_off`,
`an_absent_key_reads_as_its_default`, `a_removed_utility_is_off_whatever_its_switch_says`,
`the_mixer_runs_while_any_sound_utility_is_on`,
`the_sampler_restarts_when_network_monitoring_changes`,
`jiggle_alone_keeps_the_awake_loop_without_keep_awake`,
`auto_clear_off_drops_the_session_watch_and_its_timers`,
`a_switch_starts_once_stops_on_none_and_restarts_on_change`,
`wait_for_change_returns_after_a_write`; catalogue: `the_switch_defaults_are_the_released_ones`.

By hand (with `P=$(pidof kavverna-shell)`), switching each off then on: sound leaves no Kavverna
client in `pw-dump` and no `kavverna-mixer` in `ps -T -p $P`; monitoring drops the nvidia fds in
`/proc/$P/fd` once folds are off too; agents thread gone; keep-awake leaves nothing in
`systemd-inhibit --list`; auto-clear closes its bus socket; dictation leaves `nvidia-smi`. Restart:
every switch remembered, restore-on-start still restores.

## A1. One place per utility inside the shell

- `pages.rs`: `Page { name, needs: &[Feature] }`, `PAGES: [Page; 5]` (today's `pageNeeds`:
  energy, sound, monitoring, clipboard, tools), `number(name) -> i32` (unknown → 0),
  `shown_in(prefs) -> [bool; 5]`.
- `utilities::publish_on_open()` replaces the list in `panel::shown_or_hidden`;
  `utilities::serve` also takes the shortcuts, the shelf's `prepare` and the auto-clear startup,
  so `main.rs` makes one call.
- `features_view` gains `pages_shown: QList_bool`; `main.qml` drops `pageNeeds`.
- `build.rs` finds bridge files by scanning `src/**` for `#[cxx_qt::bridge`; file stems stay unique.
- `SettingsPage.qml` keeps the column, `openSection` and `shows`; sections move to
  `qml/Settings/{Panel,Appearance,Sound,Dictation,Clipboard,Shelf,Monitoring,Energy,Tools,Startup,About}Settings.qml`
  with the required properties each actually uses (grep each range for `page.` and outside ids
  before moving).

- [x] A1.1 `build.rs` scan, with `every_bridge_file_is_found`.
- [x] A1.2 `pages.rs` replaces `panel::page_number`; remote's page test iterates `PAGES`.
- [x] A1.3 `pages_shown`; `pageNeeds` leaves `main.qml`.
- [x] A1.4 `publish_on_open` and the `main.rs` block into `utilities::serve`.
- [x] A1.5 Split `SettingsPage.qml`, two or three sections per commit.
- [ ] A1.6 Optional: group each utility's shell files into a directory, one commit each.

Tests: `the_pages_are_todays_tabs_in_order`, `every_page_name_opens_its_tab`,
`an_unknown_page_opens_energy`, `a_page_shows_while_any_of_its_utilities_is_installed`,
`a_page_with_everything_removed_is_hidden`. By hand after each QML commit:
`QT_LOGGING_RULES='qt.qml.*=true'`, no errors, every Settings section opens and saves.

## A2. One action table

`actions.rs`: `enum Action { ShowPanel, ShowClipboard, ToggleAwake, MuteEveryInput, NextOutput,
ShowShelf, Dictate, ShowShortcutGuide }`, `ACTIONS`, `enum Availability { Removed, SwitchedOff,
Ready }`, and on `Action`: `id()` (never renamed: KGlobalAccel stores bindings by id), `owner()`,
`friendly()`, `default_keys()`, `from_id()`, `availability_in(prefs)`, `press()`, `release()` (only
Dictate acts). `registered_in(prefs) -> Vec<Shortcut>`.

The one rule: a shortcut is registered unless Removed, and a press while SwitchedOff logs and does
nothing; a tray item shows only when Ready (sound items keep `mixer_state::is_running()`); D-Bus
methods keep today's answers (no new error, author's decision), and only route through the table.
`ShowShortcutGuide` is added with the shortcut guide work (Tools T3), not here, unless that lands
first.

- [x] A2.1 `actions.rs` with tests; `shortcuts.rs` dispatches through it; the hand-copied test goes.
- [x] A2.2 Tray items through `availability_in`.
- [x] A2.3 Tick A2 in the master plan.

Tests: `every_action_reads_back_from_its_id`, `the_shortcut_ids_are_the_released_ones`,
`no_two_actions_ask_for_the_same_key`, `a_removed_utility_registers_no_shortcut`,
`a_switched_off_utility_keeps_its_shortcut_but_is_not_ready`,
`showing_the_panel_belongs_to_nobody_and_is_always_ready`, `only_dictation_acts_on_release`.
By hand: removing microphone-tools takes "Mute every microphone" out of System Settings and the
tray; Meta+H held and released still dictates.
