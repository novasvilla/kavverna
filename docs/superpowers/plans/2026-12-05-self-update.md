# Self-Update Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With updates switched on, Kavverna learns of a new GitHub release, downloads and
verifies it, offers "Restart to update", applies it through pacman, and goes back to the
previous version by itself if the new one fails to start.

**Architecture:** Kavverna's only network code moves into one crate, `network/https-download`
(HTTPS only, resumable, verified), used by the dictation model store and by a new
`features/updates` crate that finds the latest release, stages the new and the current
packages with their ed25519 signatures, remembers bad versions, and holds the pure supervision
logic. The release job signs packages. The shell applies with `pkexec pacman -U`, hands the
single-instance name to the new process, watches it for a healthy report and rolls back on
failure. The shell wiring waits for the architecture part's A1, which gathers a utility's
wiring in one place.

**Tech Stack:** Rust 2024, ureq 3 with rustls (as in dictation), minisign-verify, zbus 5,
cxx-qt 0.10.

**Spec:** `docs/superpowers/plans/2026-12-05-dictation-and-architecture.md` (D5, D6, D10, D13,
D14, C12; tasks U1-U5).

## Global Constraints

- Network only while updates are switched on (default off) or a model download was pressed.
  No request at start-up while off; no GitHub API; no account; a plain User-Agent.
- Every download is HTTPS only, redirects included; every package is verified against the
  ed25519 public key built into the app before pacman sees it. An unsigned or badly signed
  package is never installed, including for a rollback.
- Only a pacman install offers updates: the running binary is `/usr/bin/kavverna-shell` and
  `/var/lib/pacman/local/kavverna-*` exists. Detection reads the filesystem; `pkexec` and
  `pacman` are used only to apply or roll back, after a press.
- An update never applies during a dictation.
- Builds: `flock /tmp/kavverna-build.lock`, `CMAKE_PREFIX_PATH=$HOME/.cache/kavverna-spike/prefix`,
  `CARGO_BUILD_JOBS=4`, `RUSTFLAGS="-D warnings"`, `free -h` first. Domain names, comments only
  for why, no AI attribution, Context7 before using a library API.

## Review Focus

- **A release without a signature, or with a signature from another key**, is refused with a
  clear state, never installed. Task 2.
- **The redirect from `/releases/latest` points somewhere odd** (not a `/tag/vX.Y.Z` path on
  github.com): no update is offered. Task 2.
- **The new version dies before it can report** (a missing system library stops it in the
  dynamic linker): the old process still rolls back, because it watches from outside. Task 4.
- **The person cancels the password prompt**: nothing changes, the staged update stays offered.
  Task 4.
- **A version that failed once is offered again**: never; the bad list survives restarts. Task 2.

---

### Task 1: One crate for network code

**Files:**
- Create: `network/https-download/{Cargo.toml,src/lib.rs}`, move the fake-server tests from
  `features/dictation/src/models/served.rs`
- Modify: `features/dictation/src/models.rs` (use the crate), workspace `Cargo.toml`,
  `CLAUDE.md` (architecture block: `network/https-download  The only network code: HTTPS-only
  resumable downloads, verified by the caller. Used by the dictation model store and updates.`)

**Interfaces:**
- Produces: `pub fn download(url: &str, part: &Path, expected_bytes: Option<u64>, progress:
  impl FnMut(u64, u64), cancel: &AtomicBool) -> Result<(), DownloadError>` (HTTPS only, resume
  with Range, restart on 200 or a wrong offset, 30 s read timeout); `pub fn head_redirect(url:
  &str) -> Result<String, DownloadError>` (one HEAD request without following redirects,
  returning the `Location`).
- The dictation crate keeps its public API (`ModelStore`, `download(store, model, ..)`), now
  verifying SHA-256 after `https_download::download`.

- [ ] **Step 1:** Move the transfer and its tests; all dictation tests pass unchanged in meaning.
- [ ] **Step 2:** Test `head_redirect` against the local fake server (plain HTTP through the
      crate-private test path, as today).
- [ ] **Step 3:** Commit: "Gather Kavverna's network code in one crate".

### Task 2: The updates crate

**Files:**
- Create: `features/updates/{Cargo.toml,src/lib.rs,src/release.rs,src/staging.rs,src/watch.rs}`

**Interfaces:**
- `pub struct Version { major, minor, patch }` with `parse("v0.7.1")`, ordering.
- `release::latest(base: &str /* https://github.com/novasvilla/kavverna */) -> Result<Version,
  UpdateError>`: `head_redirect(base + "/releases/latest")`, accept only
  `https://github.com/novasvilla/kavverna/releases/tag/v<semver>`.
- `pub struct Staged { pub version: Version, pub package: PathBuf, pub previous: PathBuf }`;
  `staging::stage(cache: &Path, base: &str, current: Version, latest: Version, public_key: &str,
  cancel: &AtomicBool) -> Result<Staged, UpdateError>`: downloads
  `releases/download/v<X>/kavverna-x86_64.pkg.tar.zst` and its `.minisig` for both versions,
  verifies both with `minisign-verify`, keeps them under `cache/updates/`.
- `pub struct BadVersions` persisted as JSON in `$XDG_STATE_HOME/kavverna/updates.json`:
  `contains`, `add`.
- `pub fn due(last_check: Option<SystemTime>, now: SystemTime, enabled: bool) -> bool` (at most
  once every 24 h, never when off).
- `watch.rs` pure supervision: `pub enum Outcome { Healthy, Exited, TimedOut }`, `pub struct
  Watch` fed with `child_exited`, `healthy`, `tick(now)`; 60 s budget.

- [ ] **Step 1: Failing tests:** version parsing and order; `latest` refuses a redirect to
      another host or a non-semver tag (unit-test the parsing function the network call uses);
      a package with a signature from a test key verifies, one byte changed fails, a signature
      from another key fails (keys generated in the test); `BadVersions` round-trips through a
      temp file; `due` table; `Watch` outcomes.
- [ ] **Step 2:** Implement; tests pass; no test touches the real network.
- [ ] **Step 3:** Commit: "Find, stage and verify Kavverna releases".

### Task 3: Signed releases (needs the author)

**Files:**
- Create: `packaging/kavverna.pub` (minisign public key)
- Modify: `.github/workflows/release.yml` (sign `*.pkg.tar.zst` with the `MINISIGN_SECRET_KEY`
  secret, publish the `.minisig` files, verify them with `packaging/kavverna.pub` in the job)

- [ ] **Step 1 (author):** generate the key pair; the private key goes to the vault and, after
      the author confirms, to the repository's Actions secrets; print a recovery copy.
- [ ] **Step 2:** Workflow change; a dry run with a test key in a scratch branch proves the
      sign-then-verify step.
- [ ] **Step 3:** Commit: "Sign release packages".

### Task 4: Updates in the shell (after A1)

**Files:**
- Create: `apps/kavverna-shell/src/updates_state.rs`, `src/updates_view.rs`, a Settings section
- Modify: settings (`updates.enabled`, default false), tray and panel ("Restart to update")

**Interfaces and behaviour:**
- While enabled and `due`: `latest`; if newer, not bad and not already staged: `stage` with the
  public key from `include_str!("../../../packaging/kavverna.pub")`; show the notice.
- "Restart to update" (refused while dictating): `pkexec /usr/bin/kavverna-shell --apply-update
  <package> <signature> <version>`, a root path that exits before Qt starts, copies both files
  into a root-owned directory, re-verifies them with the built-in key and only then runs
  `pacman -U --noconfirm` on that copy (a same-user process could otherwise swap the staged
  file between verification and install; pacman's LocalFileSigLevel is Optional here); on a
  cancelled prompt keep the offer; on success release `dev.kavverna.Shell`, start
  `/usr/bin/kavverna-shell`, which writes `$XDG_RUNTIME_DIR/kavverna/healthy-<version>` once
  its tray is registered and its panel loaded; the old process feeds `Watch`; Healthy → exit;
  Exited or TimedOut → kill the child, the same root path with the previous package, add the version
  to `BadVersions`, exec `/usr/bin/kavverna-shell`.
- Settings section "Updates": switch, current version, "Check now", the last result.

- [ ] **Step 1:** Implement; shell builds; tests for the pure decisions.
- [ ] **Step 2:** Commit: "Offer, apply and roll back updates through pacman".

### Task 5: By hand (U5)

- [ ] On a pacman install: switch updates on, a newer signed release is offered, applies with
      one password prompt and reports healthy; a deliberately broken release rolls back with a
      second prompt and is never offered again; switched off, no request leaves the machine
      (checked with `ss -tp` while Kavverna runs).
