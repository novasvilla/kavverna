# Dictation, self-update and the shell's architecture

Master plan for three pieces of work, in the author's order:

1. **Dictation** with Whisper, including the in-app model manager it needs.
2. **Self-update** from GitHub with automatic fallback.
3. **Architecture improvements** from the review of 2026-12-05.

When something changes, it goes into the Replan log at the bottom and the phases are edited to
match. Nothing here is silently overwritten.

## Status on 2026-12-05, evening

| Objective | Done | Missing |
|---|---|---|
| 1. Dictation | Core (8 tasks, reviewed): PipeWire microphone, live words, whisper.cpp on Vulkan on the main card, model loaded on demand and unloaded after idle, spoken punctuation, vocabulary. In the app: `Meta+H` hold or tap, paste where dictation started (Shift+Insert through KWin fake input, clipboard restored), model downloads over HTTPS only with checksum, models already in other apps' folders adopted by reflink after their checksum (P3.4), Settings section, redesigned pill (compact capsule, flame, check and cancel buttons), Tools card, stop after silence, muted-microphone notice. Installed on the author's machine at `86622f0`. | P4b.4: the pill's flame becomes the logo's campfire in the theme's colours. By-hand checks (P4.5): browser and VS Code paste, focus moved while speaking, long hands-free dictation ending on silence with the author's microphone, the pill's buttons taking clicks, `nvidia-smi` after switching dictation off, one real Download from the UI. P0.7 and P0.8 (small). Deferred minors in `.superpowers/sdd/*/progress.md`. |
| 2. Self-update (D6, D10, D13, D14) | Plan `2026-12-05-self-update.md` tasks 1-3: all network code in `network/https-download` (HTTPS only, size caps, deadlines); `features/updates` (release discovery by redirect, staging of the new and current packages, minisign verification bound to the exact version, bad-version record, supervision logic); release job signs packages; key in the vault, in the repository's Actions secrets and printed. Task 4: wiring in the shell (Updates section off by default, daily check, "Restart to update" in Settings, the tray and one notification, root apply path `kavverna-shell --apply-update` that re-verifies on a root-owned copy, supervision and rollback). | Task 5: by hand with two real releases (R4, R5). |
| 3. Architecture | A3 (switch defaults pinned in the catalogue, `switch.rs` and `utilities.rs`; agent usage, vitals, process folds, the mixer, the awake loop, the auto-clear session watch and clipboard transform start and stop with their switches; one switch per utility in Settings). A4 (synthetic input out of keep-awake). A1 (pages and wiring in one place, Settings split per section). A2 (one action table for shortcuts and tray, D-Bus answers unchanged per D16). | A5 and A6 later. Plan: `2026-12-05-architecture.md`. |
| 3b. Tools page (D15) | Nothing yet. | T1 quick toggles, T2 transcribe a file, T3 `Meta+K` shortcut guide. |
| 4. Release | Nothing yet. | R1 the author commits his own staged work on `main`; R2 CI green; R3 version and tag `v0.7.0` (asked before pushing); R4 install from the GitHub release; R5 `v0.7.1` proves self-update. |

Order from here (D19; the author: finish the architecture and what is pending, other models in a
later version): self-update Task 4, P3.5, campfire (P4b.4), quick toggles (T1), `Meta+K` guide
(T3), A6 (A5 only if an overlay needs drag; the guide does not), by-hand checks, release
`v0.7.0`; then file transcription (T2) and `v0.7.1` through self-update. A3, A1, A2 and P3.4
are done. The handoff for a
fresh session is `.superpowers/HANDOFF.md` in the worktree (not committed).

## Why

The author wants to talk to the computer and have the words land in whatever has focus: a
terminal running a coding agent, a document, a browser field. An earlier attempt (a separate
Python daemon) typed the text one key at a time through `ydotool type`: slow, broken by any
focus change while it typed, and wrong for `ñ` and accented letters on a Spanish layout.

## Decisions by the author

- **D1. Order:** dictation first and most urgent, then self-update, then architecture work.
  Architecture work that dictation needs to land cleanly comes in as part of dictation.
- **D2. Live words.** While speaking, an overlay shows words as they are recognised: tentative
  faded, settled solid. When dictation ends the whole text is pasted at once, never typed key
  by key.
- **D3. Whisper, managed in the app.** Models are downloaded, deleted and switched from
  Kavverna. Users never fetch a model by hand.
- **D4. Nothing to install apart from Kavverna.** No `whisper-cpp`, no `ydotool` daemon, no
  `wl-copy`. Only open source libraries built into the app. Build tools (cmake, Vulkan headers,
  SPIR-V headers, glslc) are for CI and packagers only.
- **D5. The no-network promise changes.** The network is used for exactly two things: a model
  download the user asked for, and self-update from GitHub releases. README and
  `docs/PRIVACY.md` say so in the same change that adds the code.
- **D6. Self-update with fallback.** If a new version crashes, Kavverna goes back to the
  previous one by itself.
- **D10. Self-update is optional and off by default.** Kavverna never contacts GitHub until the
  user switches updates on in settings. With it off, the only network use left is a model
  download the user starts.
- **D11. The dictation pill sits at the bottom, centred** on the screen that holds the focused
  window, above the panel: torch mark burning with the voice, live words (settled solid,
  tentative faded), elapsed time; it grows to three lines and then scrolls. Built straight in the
  app, no separate mockup round.
- **D12. The dictation key is `Meta+H`.** Any `Alt` chord reaches a terminal as Esc when
  Kavverna is not running to grab it, and Esc interrupts a coding agent; `Meta` chords do not.
- **D13. Self-update goes through pacman.** pacman stays the record of what is installed; each
  update, and each rollback, asks for the administrator password through polkit.
- **D14. Updates are staged and announced.** With updates switched on, Kavverna downloads and
  verifies a new release in the background and shows "Restart to update"; it never applies
  one in the middle of a dictation.
- **D15. More tools on the panel's Tools page**, chosen by the author: quick toggles, file
  transcription, and a shortcut guide shown as a centred overlay in the style of Omarchy, opened
  with `Meta+K`.
- **D16. D-Bus answers stay as they are** for a switched-off or removed utility: no new error.
- **D17. Dark mode through Plasma's own `plasma-apply-lookandfeel`**, chosen by the author: it
  ships with Plasma, nothing to install. The one external program Kavverna runs.
- **D18. The night light button really turns night light on**, even when it was never set up
  (constant 4500 K until switched off, then the earlier settings come back).
- **D19. What each release carries**, chosen by the author: `v0.7.0` has dictation, the
  architecture work, self-update, the campfire, quick toggles and the `Meta+K` guide; `v0.7.1`
  brings file transcription and arrives through self-update, which proves it (R5).
- **D7. The main graphics card**, chosen per machine: NVIDIA here, whatever the main card is
  elsewhere.
- **D8. A recommended model per machine**, from the card found and the dictation language.
- **D9. Utilities unload when switched off.** Said in the author's own dictation test:
  switching a utility off should free its memory, and it should always be removable.

## Calls by the implementer, open to correction

- **C1. Engine: whisper.cpp linked in through `whisper-rs` (feature `vulkan`), plus CPU.**
  CUDA is NVIDIA's closed runtime and serves one vendor; Vulkan is open, drives NVIDIA, AMD and
  Intel from one binary and runs on the NVIDIA card here. Pending P0.2's comparison; if Vulkan
  is far slower than CUDA, it goes back to the author.
- **C2. Model loaded on key press, unloaded after idle.** Load takes 0.6 s (turbo) to 1.0 s
  (large-v3) with CUDA, hidden behind the first second of speech. Nothing holds 1.6 to 3 GB of
  video memory while idle. Vulkan load times to be measured.
- **C3. One key, two gestures.** Hold to talk, release to paste; a short tap starts hands-free
  dictation and a second tap ends it. KGlobalAccel reports press, repeat and release (seen
  live with busctl), so it is a normal KDE shortcut. Default `Meta+H` (D12).
- **C4. Paste where dictation started.** The window that had focus at the start is refocused
  through a KWin script before the paste (proved in P0.6), so clicking elsewhere while speaking
  does not misplace the text. If that window has closed, the text stays in the clipboard and the
  overlay says so.
- **C5. Paste through the clipboard, then restore it.** Set clipboard and primary with
  Kavverna's own data-control code, send one paste chord, then restore the previous content
  after a short delay. Whether a `send` event can time the restore is unproven, because
  clipboard managers read every new offer too (P0.7). The dictation stays in history, so a
  paste that lands wrong is recoverable with `Ctrl+Alt+V`.
- **C6. Keystrokes through KWin's fake input protocol, not ydotool.** KWin grants
  `org_kde_kwin_fake_input` to clients whose desktop file lists it in
  `X-KDE-Wayland-Interfaces` (KDE Connect and the KDE portal do). Mouse jiggle moves to it as
  well, so ydotool leaves Kavverna. Verified in P0.4.
- **C7. Custom vocabulary.** The models wrote "Kavverna" as "Cabrera" and "caverna", "pactl"
  as "pack T1", "PipeWire" as "PyWire". A word list in settings becomes Whisper's initial
  prompt.
- **C8. Input level always visible.** The overlay shows the microphone level and says when
  nothing is arriving. The default microphone here is a filter chain whose noise gate outputs
  exact zeros on silence, so "zeros" alone does not mean a broken microphone.
- **C9. Spoken punctuation.** The author said "coma" aloud while dictating. Spanish and English
  commands for comma, full stop, new line and new paragraph are replaced after transcription.
- **C10. A graphics card override** in settings for the rare machine where the automatic choice
  is wrong.
- **C11. Bounded live window.** The live preview re-decodes at most the last ~25 s that are not
  yet settled; settled text is kept and not re-decoded. Cost stays flat in long hands-free
  dictation.
- **C12. How a pacman update applies and rolls back.** It applies when the person presses
  "Restart to update" (one password prompt), never on its own at login, so no polkit dialog
  appears unasked. The running old version installs the new package with
  `pkexec pacman -U`, releases the single-instance name, starts the new binary and watches it:
  if it exits or has not reported healthy (tray registered, panel loaded) within about 60 s,
  the old version reinstalls the previous package (a second prompt), restarts itself and marks
  the failed version so it is never offered again. Both packages, the new one and the one
  currently installed, are downloaded from the GitHub release and verified before anything is
  applied. Releases carry an ed25519 signature made in CI; the public key is built into the app.
  Only a pacman install of Kavverna offers updates; a hand-copied binary does not.

- **C13. Files are decoded in Rust, not through FFmpeg.** symphonia covers MP4/AAC, MKV/WebM,
  Ogg, MP3, FLAC and WAV; libopus (stable soname for a decade, already on every Plasma system)
  covers Opus. Linking FFmpeg would tie the whole app's start to FFmpeg's soname on a rolling
  distribution, dictation included. HE-AAC, AC-3 and DTS are refused with a clear message.

## Measured so far

On the author's machine (RTX 5070 12 GB, Ryzen 7 9700X, KWin 6.8.3).

Synthetic Spanish, 18 s, CUDA:

| Model | Load | Transcribe, warm | Live pass at 15 s of audio |
|---|---|---|---|
| large-v3-turbo | 0.6 s | 0.3 s | 160 ms |
| large-v3 | 1.0 s | 0.7 s | 600 ms |

Real voice, 22 s takes read aloud, word error rate on the two scripted takes, seconds per take
including load:

| Model | Backend | s/take | Take 1 | Take 2 |
|---|---|---|---|---|
| large-v3 | CUDA | 1.39 | 11.4% | 10.0% |
| large-v3 | Vulkan, NVIDIA | 1.83 | 11.4% | 10.0% |
| turbo | CUDA | 0.80 | 8.6% | 12.5% |
| turbo | Vulkan, NVIDIA | 0.70 | 8.6% | 12.5% |
| turbo q5_0 | Vulkan, NVIDIA | 1.72 | 8.6% | 12.5% |
| turbo q5_0 | Vulkan, AMD iGPU | 8.72 | 8.6% | 12.5% |
| turbo q5_0 | CPU, 8 threads | 8.01 | 8.6% | 12.5% |
| small | Vulkan, AMD iGPU | 2.22 | 14.3% | 7.5% |
| small | CPU, 8 threads | 1.81 | 14.3% | 7.5% |
| base | CPU, 8 threads | 1.06 | 28.6% | 12.5% |

(With VAD and the vocabulary prompt.) What it settles:

- **C1 holds.** Vulkan on the NVIDIA card matches CUDA for turbo; large-v3 is slower there but
  is not the default. No CUDA.
- **Turbo is the default model.** Same accuracy as large-v3 on this voice at half the time,
  and the only large model fast enough for the live preview.
- **Recommendation table (D8), first version:** a dedicated card with 4 GB or more gets turbo;
  an integrated card or CPU only gets small (turbo takes 8 s per 22 s take there). Base only
  below that. Multilingual models for any language that is not English.
- **Remaining errors are not the model's size:** most are proper nouns and tool names (C7) and
  the spoken "coma" (C9). The vocabulary prompt alone did not fix "pactl" or "Kavverna";
  C7 also needs replacement rules after transcription.

## How the work runs

- **Base:** 121 files are staged on `main` and not committed. That work is the author's. The
  branches below start from a commit made out of a snapshot of the index (`write-tree` and
  `commit-tree`), which leaves `main`'s HEAD and index untouched. When the author commits that
  work, the branches are rebased onto it.
- **Worktrees:** one per track, so tracks never share a working tree.
- **One heavy build at a time.** Every cargo or cmake build runs under
  `flock /tmp/kavverna-build.lock`. Check `free -h` before each one; if swap is above 22 GiB or
  less than 6 GiB is available, wait.
- **CI rules hold:** `cargo test --workspace --exclude kavverna-shell` passes and every build
  runs with `RUSTFLAGS="-D warnings"`.

## 1. Dictation

### P0. Spike (throwaway, nothing in the repository)

- [x] P0.1 Speed of turbo and large-v3 with CUDA on synthetic audio.
- [x] P0.2 Real voice, done. See "Real voice" under Measured so far.
- [x] P0.3 Live latency, done. Turbo stays under 450 ms per pass up to 48 s on both backends;
      large-v3 reaches 1.4 to 1.5 s, too slow to feel live.
- [x] P0.4 Fake input works on KWin 6.8.3: a throwaway client bound `org_kde_kwin_fake_input`
      (advertised at version 6), sent Ctrl+Alt+K with `keyboard_key`, and KGlobalAccel reported
      press and release. It worked even without the desktop file entry; Kavverna declares it
      anyway (P5.3) in case a later KWin enforces it.
- [x] P0.5 Shift+Insert, with clipboard and primary both set, pasted a Spanish test string
      (ñ, accents, ¿?) exactly into Ghostty, Konsole and Kate, sent through fake input. One chord
      for terminals and editors alike; no per-application shortcut table. Browsers and VS Code
      are checked by hand in P4.5.
- [x] P0.6 A KWin script setting `workspace.activeWindow` refocused a window by caption before
      the paste in every P0.5 run. Refocusing the starting window is feasible.
- [ ] P0.7 What reads a new clipboard offer (Kavverna's watcher, Klipper). The existing
      data-control code already offers both clipboard and primary (`selection.rs`).
- [ ] P0.8 One take through the default microphone (the filter chain) instead of the raw device.

### P1. What dictation needs from the shell

The smallest slice of the architecture work that dictation stands on. The rest waits for part 3.

- [x] P1.1 Shortcuts carry press and release, not only a press (part of A2).
- [x] P1.2 A utility's thread starts and stops with its enable key, applied to dictation
      first (part of A3, and D9).
- [x] P1.3 Synthetic input moves out of keep-awake into a `desktop/` crate backed by fake input
      (A4). Mouse jiggle uses it; ydotool leaves the selftest.

### P2. Dictation core (new crates, no Qt)

- [x] P2.1 `features/dictation`: microphone capture through PipeWire at 16 kHz mono, the live
      loop (decode every ~0.5 s, settle words two passes agree on, bounded window C11), the
      final pass, vocabulary prompt (C7), spoken punctuation (C9), cancel. Tested headless
      against WAV fixtures; tests needing a model file carry `#[ignore]` and say so.
- [x] P2.2 Engine adapter over `whisper-rs` (Vulkan + CPU): device choice (D7, C10), load on
      demand, unload after idle (C2).
- [x] P2.3 Paste path in the clipboard feature's Wayland code: clipboard and primary set, chord
      sent through the P1.3 crate, clipboard restored (C5).

### P3. Model manager (needed before dictation can ship: D3, D4)

- [x] P3.1 Curated list (tiny, base, small, medium, large-v3-turbo, large-v3, quantised
      variants) with sizes and SHA-256; download with progress and resume, checksum verified,
      atomic rename; delete; switch. Pure Rust HTTP and TLS (no OpenSSL, no curl).
- [x] P3.2 Recommendation by card and language (D8), from the P0.2 table.
- [x] P3.3 README and PRIVACY wording (D5).

- [x] P3.4 Models already on disk are found, never downloaded again (asked by the author for
      `v0.7.0`). Besides Kavverna's own folder, the store looks in the folders other Whisper apps
      use (`~/.local/share/whisper`, and the model folders of Handy and similar apps once
      checked on disk); a file whose size matches a catalogue entry is checked against its
      SHA-256 once, then adopted into Kavverna's folder by a reflink clone (btrfs, XFS), a hard
      link on the same filesystem, or a copy as the last resort, and shown as downloaded. Never
      moves or deletes the other app's file. Runs off the Qt thread with progress for the
      checksum; a mismatch is ignored silently.

- [x] P3.5 The recommendation uses the compressed turbo where it earns its place (asked by the
      author, `v0.7.0`): a discrete card with 4 GiB or more gets `turbo`; a discrete card with
      2 to 4 GiB gets `turbo-q5` (same word error rate as turbo in P0.2, a third of the memory);
      anything else gets `small`, because `turbo-q5` on the CPU took 8 s per take. Tests pin
      the three bands and their edges.

### P4. Dictation in the shell

- [x] P4.1 Shortcut with hold and tap (C3).
- [x] P4.2 Overlay as a layer surface that never takes keyboard focus (like the shelf's edge
      strip): live words, level meter (C8), states listening, thinking, pasted, copied,
      cancelled. Every colour and size from `Theme.qml`, no explanatory text. Placement and look
      per D11; the torch mark animates with the input level while listening and a light sweeps
      the text while thinking.
- [x] P4.3 Settings: language, model (with the P3 manager), vocabulary, card override.
- [x] P4.4 Catalogue entry, `--selftest` lines for the Vulkan device and the model.
- [ ] P4.5 By hand: dictating into Ghostty with a coding agent, Kate and a browser field;
      moving focus while speaking; a long hands-free dictation; switching the utility off frees
      the model.

### P4b. Dictation in the panel (asked by the author after first use)

- [x] P4b.1 Pill redesign after the first try: compact capsule that grows with the words, a real
      flame flickering like fire in a cave with its light on the pill, clean enter and exit,
      and a muted-microphone state (the author's first test failed silently on a muted mic).
- [x] P4b.2 A Dictation card on the panel's Tools page beside the other tools: on/off, state,
      model in use with a quick switch among installed models and Download for the
      recommended one, language, the `Meta+H` hint, and a link to the full settings section.
- [x] P4b.3 Long hands-free dictation ends by itself or by a click: a check button on the pill
      finishes and pastes (beside the cancel cross); after N seconds without voice the dictation
      finishes and pastes on its own, hands-free only (a hold ends on release). N is a setting:
      off, 3, 5 or 10 s, default 5, shown in the panel card and in Settings. Voice means the
      level above a floor or new words from the live pass, since a gated microphone gives exact
      zeros and an ungated one a noise floor.

- [x] P4b.4 The pill's flame becomes Kavverna's own campfire: the logo's fire
      (`docs/assets/logo.svg`, the mark drawn in `main.qml`'s header) animated with the same kind
      of flicker as today's flame, coloured from the theme in use at that moment (Torch, Tide or
      Ember, light or dark) rather than fixed fire colours. Asked by the author after trying the
      redesign: "it is fine, but it is not Kavverna's campfire".

### P5. Packaging

- [x] P5.1 CI: whisper.cpp with Vulkan builds (cmake, vulkan-headers, spirv-headers, shaderc);
      tests of the new crates run.
- [x] P5.2 PKGBUILD `makedepends` and `depends` (vulkan-icd-loader), `.SRCINFO`, checksum.
- [x] P5.3 Desktop file declares `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`.

## 2. Self-update

Decided: D6, D10, D13, D14; how it works: C12. Its own implementation plan, then:

- [x] U1. Signing: an ed25519 key made by the author's tooling, the private half as a GitHub
      Actions secret and in the vault (with a printed recovery copy), the public half in the app.
      The release job signs the package and publishes the signature beside it.
- [x] U2. Update check: at most once a day while switched on (off by default, D10), by following
      the `/releases/latest` redirect to learn the newest tag; no GitHub API, no account.
- [x] U3. Staging: download the new package and the currently installed version's package,
      verify both signatures, keep them under `$XDG_CACHE_HOME/kavverna/updates/`.
- [x] U4. Apply and watch: "Restart to update" in the panel and tray; the old process applies
      with pkexec pacman, supervises the new one, rolls back on failure and remembers bad
      versions.
- [ ] U5. Verified by hand on a pacman install: an update applies; a deliberately broken release
      rolls back; switching updates off stops every request.

## 3. Architecture improvements

From the read-only review of 2026-12-05 (module, interface, seam, adapter, depth, leverage,
locality). P1 already takes the parts dictation needs.

- [x] A1. Gather what a utility wires up in one place inside the shell (candidate 1). Stays
      inside the shell: no registry or trait, since the removed `feature-runtime` crate is not
      coming back.
- [x] A2. One action table for shortcut and tray (D-Bus answers unchanged, D16), with one rule for "installed"
      (candidate 2, finishing P1.1).
- [x] A3. Every utility starts and stops with its enable key (candidate 3, finishing P1.2).
- [x] A4. Done in P1.3 (candidate 7).
- [ ] A5. Screen geometry and drag shared by panel, shelf and overlay (candidate 4), if the
      overlay needs it.
- [ ] A6. Candidates 5 and 6, after the above.

| # | Candidate | Main files | Friction | Strength |
|---|---|---|---|---|
| 1 | Gather what a utility wires up in the shell | main.rs, settings.rs, shortcuts.rs, tray.rs, remote.rs, panel.rs, selftest.rs, build.rs, main.qml, SettingsPage.qml | A new utility touches ~14 files, 20+ points; the id appears in ~57 QML literals; grouping repeated by hand | Strong |
| 2 | One action table for shortcut, tray and D-Bus | shortcuts.rs, tray.rs, remote.rs, kde-bridge/shortcuts.rs | Each action wired three times with three rules for "installed"; shortcuts carry only a press as a String | Strong |
| 3 | A lifecycle that honours the enable keys | descriptor.rs and every `*_state.rs` | 9 of 14 enable keys never read (verified by grep); only the clipboard starts and stops with its setting | Strong |
| 4 | Screen geometry and ghost drag | panel.rs, shelf_view.rs, panel_anchor.rs, main.qml | Drag code copied between panel and shelf; an overlay would be the third copy | Worth exploring |
| 5 | Keep-awake, jiggle and theme out of KavvernaPanel | panel.rs | 41 properties, 30 invokables, most `choose_*` only forward | Worth exploring |
| 6 | Qt-free logic out of the Qt crate | process_state.rs, process_view.rs, clipboard_view.rs | Ranking, text and JSON only need `crate::panel`; CI clippy skips the shell | Worth exploring |
| 7 | ydotool out of keep-awake | mouse_jiggle.rs | Dictation would depend on keep-awake or duplicate input synthesis | Promoted by D4 |

## 3b. Tools page additions (D15)

- [ ] T1. Quick toggles (plan: `2026-12-05-tools-and-campfire.md`): dark mode, lock screen, screens off, night light, eject removable
      disks; each a KDE D-Bus call, a row of icon buttons on the Tools page.
- [ ] T2. Transcribe a file: drop or pick a video or audio file, get plain text or `.srt`/`.vtt`
      with timestamps from the same Whisper engine; decoder chosen within D4 when it is built.
- [ ] T3. Shortcut guide: `Meta+K` opens a centred overlay (layer surface, keyboard focus on
      demand, Esc closes) listing every global shortcut KGlobalAccel knows, grouped by component,
      with search; styled like the dictation pill and the panel.

## 4. Release

Once dictation, self-update and the architecture work have been validated by hand on the
author's machine:

- [ ] R1. The author's own staged work on `main` is committed (by the author or with his
      message); the work branches are rebased onto it and merged.
- [ ] R2. CI green on `main`, including the Vulkan build dependencies.
- [ ] R3. Version raised in the three places that move together (workspace `Cargo.toml`,
      `packaging/PKGBUILD` with a recomputed checksum, `.SRCINFO`), tag `vX.Y.Z`, the release
      job publishes the package.
- [ ] R4. The author installs from the published GitHub release, not from a local build, and
      confirms it is the new version; then a friend updates the same way.
- [ ] R5. A second release (`v0.7.1`) proves self-update for real: the installed `v0.7.0` with
      updates switched on finds it, shows "Restart to update", applies it with one password
      prompt; a deliberately broken release afterwards rolls back on its own.

Pushing to `main`, tagging and publishing are asked for at that moment, never assumed.

- [ ] R6. After `v0.7.1`, everything new is told everywhere (asked by the author):
      - GitHub: README, `docs/` (PRIVACY, TROUBLESHOOTING, clipboard and a dictation page),
        CHANGELOG for 0.7.0 and 0.7.1, with fresh screenshots of the panel, the pill (campfire in
        each theme), Settings sections, quick toggles, the `Meta+K` guide and file transcription.
      - The website (`docs/index.html`, GitHub Pages) with the same features and screenshots.
      - A LinkedIn post in English with photos, in a desktop folder like the one for 0.6.0
        (`~/Escritorio/Kavverna 0.7 LinkedIn/` with `post.txt`, `links.txt`, `photos/`), for the
        author to publish himself. Always in English.
      Screenshots are taken with the author's real setup, nothing private on screen.

## Next version (after 0.7)

Taken from a look at Handy, another open-source dictation app, and redone Kavverna's way
(KDE-native, live words in the pill, paste where dictation started, the clipboard history and
the mixer already in the same app). Not committed; each item gets its own decision first.

- **Dictation history** (the author's first pick for a later version, from Handy's screens):
  - The last dictations and file transcriptions, newest first, each with date and time, the text
    (long ones folded with "Show more"), and actions: copy, favourite, re-transcribe (same or
    another model), delete.
  - The recording kept beside it with a small player (play, position, length); off by default.
  - Settings: "History limit" (entries, default 5, a number field) and "Delete recordings
    automatically" (keep the last N, keep favourites, or never). Favourites never expire.
  - Buttons at the top: "Transcribe a file" (the T2 flow) and "Open recordings folder".
  - Kavverna's way: a Dictations view next to the clipboard history, favourites behave like pins,
    stored in Kavverna's own data dir with the same 0600/0700 rules as the clipboard.
- **Model catalogue, second version**: search; per-language accuracy and speed measured on
  Kavverna's own benchmark (as in P0.2), not taken from model cards; a "for your languages"
  group; badges for live-capable and translation. More engines than Whisper: NVIDIA Parakeet TDT
  0.6B v3 and Canary 1B v2 (25 European languages, faster), Qwen3-ASR; whisper.cpp 1.9.5 already
  ships a Parakeet runtime, to check before choosing.
- **Engines beyond Whisper, shortlisted by the author** (models Handy grades A or better in
  Spanish and English): NVIDIA Parakeet TDT 0.6B v3 and Canary 1B v2, Qwen3-ASR 1.7B, Mistral
  Voxtral Mini 3B. Handy's grades are not ours: first a throwaway spike measures each against
  turbo on the author's recordings (`~/.cache/kavverna-spike/voice/voz/`), word error rate and
  seconds per take on the RTX 5070, as in P0.2. Only a model that beats turbo on accuracy or
  speed is integrated, one engine at a time, built into the app (D4): Parakeet and Canary through
  an ONNX runtime (sherpa-onnx) or whisper.cpp's own Parakeet support if it has arrived; Qwen3-ASR
  and Voxtral through llama.cpp if it supports them by then. Each engine plugs in behind the
  dictation crate's `Recognizer`.
- **A newer whisper.cpp**: `whisper-rs` 0.16.0 (the latest published, bundling whisper.cpp 1.8.3)
  lags upstream. Either build a newer whisper.cpp through the `-sys` crate or wait for the
  bindings; measure turbo on the author's card before and after (as in P0.2) and ship it in a
  `0.7.x` that arrives through self-update. Asked by the author: "can other versions be newer?"
- **Model updates**: a published model never changes (weights fixed, pinned by SHA-256), so
  there is nothing to refresh. What changes is the catalogue: when a Kavverna release adds a
  model that the recommendation (card and language) ranks above the one in use, the dictation
  card shows "Better model available: <name>" once, with a Download button; nothing switches
  without a press. Asked by the author.
- **Languages**: several preferred languages instead of one plus Automatic; a translate-to-English
  switch (Whisper's translate task).
- **Microphone picker** in the dictation settings.
- **Quieter room while dictating**: lower or mute what is playing and restore it afterwards,
  through Kavverna's own mixer.
- **Start and stop sounds**, optional.
- **Auto-send**: press Enter after the paste, off by default, possibly per application (chat
  boxes, coding agents in a terminal).
- **Post-processing, one TRANSCRIPTION group in Settings** (from Handy's screen), each a switch
  with a tooltip, nothing written under it:
  - Voice activity detection (on; today always on, becomes a switch).
  - Split long audio (on; today the live window's force-settle, becomes visible).
  - Remove filler words ("eh", "este", "o sea", "um", "uh"), per language.
  - Custom words: an inline field and Add button feeding the vocabulary that exists today.
  - Add a trailing space after the pasted text (off).
- **Paste method**: paste (today) or type, for applications that block paste; an option to leave
  the clipboard untouched instead of restoring it.
- **Shortcut behaviour** setting (hold, toggle or both, today both) and a button that opens the
  KDE shortcut for rebinding.
- **A dedicated dictation window** with sections (general, history, models, advanced), tooltips
  on an info icon for every explanation; the panel card stays as the quick view.

## Ideas, not committed

Transcribing video and audio files to `.srt`, `.vtt` or text with timestamps (from the shelf or
the panel). Translating to English. Live captions of whatever is playing. A history of
dictations. A port to Windows, mentioned by the author as "later".

## Replan log

- 2026-12-05: plan written. P0 in progress.
- 2026-12-05: P0.2 and P0.3 done. Vulkan confirmed (C1), turbo is the default model.
- 2026-12-05: P0.4 passed, C6 confirmed. Fake input needs no daemon and no uinput access.
- 2026-12-05: dictation in the app built and installed locally (refocus, model downloads over
  HTTPS only with checksum, settings section, pill, Meta+H). P4.5, the by-hand checks, waits
  for the author.
- 2026-12-05 evening: Next version gains the author's detail for dictation history and a
  post-processing group, from Handy's screens.
- 2026-12-05 evening: R6, documentation, website and a LinkedIn post folder after `v0.7.1`.
- 2026-12-05 evening: the author is happy with turbo; engines beyond Whisper wait for a later
  version. A6 joins `v0.7.0` after the tools.
- 2026-12-05 evening: P3.5, `turbo-q5` recommended for 2-4 GiB cards.
- 2026-12-05 evening: the author chose to adopt every model found and keep the four; a newer
  whisper.cpp is noted under Next version.
- 2026-12-05 evening: P3.4, models already on disk in other apps' folders are adopted, not
  downloaded; goes in `v0.7.0`.
- 2026-12-05 evening: D19, file transcription moves to `v0.7.1`, which proves self-update.
- 2026-12-05 evening: D17 (dark mode through Plasma's own tool) and D18 (night light
  really on); plan `2026-12-05-tools-and-campfire.md` for P4b.4 and T1-T3.
- 2026-12-05 evening: the author wants the pill's flame to be the logo's campfire in the current
  theme's colours (P4b.4).
- 2026-12-05 evening: status table added at the top; Next version section from a look at Handy.
- 2026-12-05: the author chose more tools for the Tools page (D15: quick toggles, file
  transcription, a Meta+K shortcut guide in Omarchy's style) and unchanged D-Bus answers (D16);
  architecture plan written: 2026-12-05-architecture.md.
- 2026-12-05: the author wants the finished work installed from the published release for a real
  test; self-update needs a second release to be tested (R5).
- 2026-12-05: the author chose pacman for self-update (D13) and staged updates with a notice
  (D14); C12 rewritten for pacman: apply on the button, supervise and roll back from the old
  process.
- 2026-12-05: the author asked for long dictation to end on a click or after seconds of silence
  (P4b.3).
- 2026-12-05: first real use: dictation works (the first failure was a muted microphone); the
  pill was judged ugly and is being redesigned (P4b.1); the author asked for a Dictation card
  in the panel's Tools page so models and language are at hand without Settings (P4b.2).
- 2026-12-05: the author wants the finished work installed from a GitHub release so a friend can
  update too; added part 4, Release.
- 2026-12-05: core API settled during review: the session hands the recognizer back
  (`finish` -> text plus recognizer), `WhisperRecognizer::load` takes the Silero VAD path,
  whisper-rs 0.16 bundles whisper.cpp 1.8.3 and needs three workarounds (raw abort callback,
  standalone VAD with timestamp mapping, a process-wide load mutex), and CI must install the
  Vulkan build headers before this branch reaches main.
- 2026-12-05: the author chose `Meta+H` for dictation (D12).
- 2026-12-05: dictation core done (8 tasks, reviewed). Part 3's wiring consolidation (A1) moves
  after dictation reaches the app, so the author can dictate sooner; dictation is wired with
  today's per-utility pattern and A1 absorbs it. Plan: 2026-12-05-dictation-in-the-app.md.
- 2026-12-05: the author chose the bottom-centred pill and no mockup round (D11).
- 2026-12-05: the author made self-update opt-in, off by default (D10).
- 2026-12-05: P0.5 and P0.6 done. Shift+Insert works everywhere tested, and refocusing the
  starting window works, so C4 now pastes where dictation started.
- 2026-12-05: the author set three pieces of work (dictation, self-update, architecture).
  The model manager moved into dictation because users must not fetch models by hand. File
  transcription moved to ideas. Only the architecture slices dictation needs (P1) run before
  dictation; the rest is part 3.
