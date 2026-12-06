<p align="center">
  <img src="docs/assets/logo.svg" width="132" alt="Kavverna">
</p>

<h1 align="center">Kavverna</h1>

<p align="center">
  One tray icon for the utilities a Linux desktop is missing.<br>
  Free, open source, and everything runs on your own machine.
</p>

<p align="center">
  <a href="https://novasvilla.github.io/kavverna/">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#everything-it-does">Features</a> ·
  <a href="docs/PRIVACY.md">Privacy</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="https://www.linkedin.com/in/novasvilla/">Contact</a> ·
  <a href="https://github.com/sponsors/novasvilla">Buy Me a Coffee</a>
</p>

<p align="center">
  <a href="https://github.com/novasvilla/kavverna/actions/workflows/ci.yml"><img src="https://github.com/novasvilla/kavverna/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status"></a>
  <a href="https://github.com/novasvilla/kavverna/releases"><img src="https://img.shields.io/github/v/release/novasvilla/kavverna?label=release&color=e9b44c" alt="Latest release"></a>
  <a href="#what-you-need"><img src="https://img.shields.io/badge/KDE%20Plasma%206-Wayland-e9b44c" alt="KDE Plasma 6 on Wayland"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License GPL 3.0 or later"></a>
</p>

<p align="center">
  <a href="https://github.com/sponsors/novasvilla"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-GitHub%20Sponsors-e9b44c?logo=githubsponsors&logoColor=white" alt="Buy me a coffee through GitHub Sponsors"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-sound.png">
    <img src="docs/assets/readme/light-sound.png" width="186" alt="Sound: every output with live volumes, and one row per application">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-monitoring.png">
    <img src="docs/assets/readme/light-monitoring.png" width="186" alt="Monitoring: processor, memory, pressure and both graphics cards">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-monitoring-folds.png">
    <img src="docs/assets/readme/light-monitoring-folds.png" width="186" alt="Monitoring with Apps using CPU open: one row per application and its share of the processor">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-agents.png">
    <img src="docs/assets/readme/light-agents.png" width="186" alt="AI agents: how much of each Claude Code and Codex window is used, and when it resets">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-tools.png">
    <img src="docs/assets/readme/light-tools.png" width="186" alt="Tools: quick toggles, the dictation card with its model, language and silence, and the mouse jiggle">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-clipboard.png">
    <img src="docs/assets/readme/light-clipboard.png" width="186" alt="Clipboard history with search and quick paste shortcuts">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-settings.png">
    <img src="docs/assets/readme/light-settings.png" width="186" alt="Settings, an index of groups with one open at a time">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-settings-dictation.png">
    <img src="docs/assets/readme/light-settings-dictation.png" width="186" alt="Settings, Dictation: speech models to download, use or delete, language, silence, sounds, words and graphics card">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-shelf.png">
    <img src="docs/assets/readme/light-shelf.png" width="186" alt="The shelf, holding files, a pile and a link until they are dragged on">
  </picture>
</p>

<p align="center">
  <img src="docs/assets/readme/theme-torch-dark.png" width="140" alt="The Torch theme, dark">
  <img src="docs/assets/readme/theme-torch-light.png" width="140" alt="The Torch theme, light">
  <img src="docs/assets/readme/theme-tide-dark.png" width="140" alt="The Tide theme, dark">
  <img src="docs/assets/readme/theme-tide-light.png" width="140" alt="The Tide theme, light">
  <img src="docs/assets/readme/theme-ember-dark.png" width="140" alt="The Ember theme, dark">
  <img src="docs/assets/readme/theme-ember-light.png" width="140" alt="The Ember theme, light">
</p>

<p align="center">
  <sub>The same page in every light the cavern has: Torch, Tide and Ember, each dark and
  light, following the desktop or pinned to either.</sub>
</p>

Per application volume and routing, a real system monitor, clipboard history with a picker on
a shortcut, a shelf that holds files mid-task, dictation that never leaves the machine, quick
toggles, every global shortcut on one screen, keep awake, and a pointer that refuses to go
idle. The tools a Plasma desktop spreads across half a dozen applets, or does not ship at all,
behind one icon in the tray, with no account, no telemetry and no subscription.

## Why this exists

I use [Vorssaint](https://github.com/vorssaintapp/vorssaint-utils) every day on my Mac. It puts
a per-application mixer, a system monitor, clipboard history and keep awake behind one menu bar
icon. Moving to Linux on my desktop, I could not find anything covering the same ground. Plasma
ships pieces of it, spread across separate applets, and none of them go as far.

Kavverna is the missing tool, written from scratch in Rust. It is not a port: no line of the
original was copied, and several things here work better because Linux allows what macOS does
not. See [CREDITS.md](CREDITS.md).

## Everything it does

### Sound

- **Volume per application.** One row per application rather than per stream, because a single
  application can hold several and PipeWire gives them nothing to tell apart. The row shows its
  loudest stream and a change reaches all of them. The percentage beside a slider can be
  typed: click it, type the figure, Enter. Outputs stop at 100 and applications at 200.
- **Named and drawn by what it is, not by what it was built with.** A stream calls itself SDL
  Application, Chromium or electron; the desktop knows it as Dota 2 or Vesktop and carries its
  icon. Three ways in: the identity Steam hands a game, the identity a program announces through
  `StartupWMClass` or its own entry file, and the binary it runs. Every Steam game and every
  Electron application is covered rather than a chosen few.
- **Every output and input** with live volumes, mute, and switching which one is the default.
  Device volume is written where it actually lives, on the card's route, so the slider moves
  what you hear.
- **Send each application to its own output.** Music to the speakers, the game to the headset:
  every application row carries where it plays, a tap opens the outputs, and the choice is
  remembered by application. Unplug the chosen device and sound falls back to the default; plug
  it back in and the application returns to it. A stream that refuses to be moved says so on
  its row instead of hiding.
- **The same for microphones.** Applications recording are listed with the source each one
  reads from, and each can be pointed at its own.
- **Mute every microphone** in one click, or from a shortcut.
- **Come back to a preferred microphone**: pin one and it is made the default again whenever it
  is plugged back in.
- **Step through the outputs you choose** from a shortcut or the tray, not through every
  output there is.

### Dictation

- **Hold `Meta+H` and speak**, and the words are pasted where you are typing when the key comes
  up. A short tap starts a dictation that leaves the hands free, and a second tap ends it.
- **Recognised on this computer.** Whisper runs on the main graphics card through Vulkan, so
  nothing you say leaves the machine. The model loads when a dictation starts and leaves video
  memory after five minutes without one. Without a discrete card it runs on the integrated one
  or the processor, and the pill says so.
- **Words as you speak them.** A pill at the bottom of the screen shows the words while they are
  recognised, faded until two passes agree, with the elapsed time and a meter for the voice.
  Kavverna's campfire burns at its left in the theme's colours, rising with the voice and
  banking to embers while the words are worked out, and a caveman beside it moves his jaw as
  you speak. A check finishes and pastes, a cross cancels, and the tray mark burns a small
  flame for as long as a dictation runs.
- **Pasting that works everywhere.** The text goes into whatever has focus, all at once through
  the clipboard with `Shift+Insert`, so terminals take it as readily as editors and accented
  letters arrive intact. What the clipboard held before is put back afterwards.
- **It knows when to stop.** A hands-free dictation ends on its own after three, five or ten
  seconds with neither voice nor new words, or never. A quiet click says the microphone is
  ready and a falling pair says the take has ended. A muted microphone is refused with a
  notice instead of recording silence.
- **Spoken punctuation and your own words.** "Comma", "full stop", "new line" and "new
  paragraph", and their Spanish equivalents, become the marks they name. A list of words in
  Settings teaches Whisper the names it would otherwise mishear.
- **Speech models managed in the app.** Settings lists the Whisper models with their sizes,
  marks the one recommended for this graphics card, and downloads, switches and deletes them.
  A download resumes where it stopped and is checked against its known checksum. Models
  another Whisper application already downloaded are taken in without a second copy.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-dictation.png">
    <img src="docs/assets/readme/light-dictation.png" width="519" alt="The dictation pill: a caveman by the campfire, the voice meter, the words so far with the newest still faded, the elapsed time, a check and a cross">
  </picture>
</p>

### Monitoring

- **The processor by name**, its cores and threads, and the speed of its fastest core right
  now, read from the governor rather than from a privileged table.
- **Processor** load overall and a bar per thread, with temperature read from the chip by name
  rather than by index, since those move between boots.
- **The last two minutes behind each reading**, drawn as a trace, so the spike that was over
  before the panel opened is still there to see.
- **Memory** with the page cache excluded, what applications actually hold, and pressure from
  the kernel's own PSI rather than a guess.
- **Compressed swap** priced by what it really costs in RAM, not by what `free` reports.
- **Both graphics cards**, never summed: usage, temperature, power and VRAM, with the discrete
  one chosen by default.
- **Network by interface**, with local upload and download rates and totals since Kavverna
  started. Container bridge links are left out of the panel.
- **Local storage**, with free capacity and read/write rates for the system volume and distinct
  home or removable volumes. Missing kernel counters are shown as unavailable.
- **AI agents**: how much of Claude Code's and Codex's allowance is used, including Claude's
  weekly caps for a single model, and OpenCode's token totals. While the panel is open the AI
  agents utility asks your installed Claude Code for its usage, at most once a minute. Claude
  Code then contacts Anthropic with its own sign-in, the same as typing `/usage`. Codex and
  OpenCode are read from the files they keep.

### Clipboard

- **History** of text, images and files, with search, pinning, manual ordering and a size limit
  that pinned entries do not count toward.
- **Ctrl+Alt+V** opens it from anywhere with the search field ready. Arrows walk the list, Enter
  or Ctrl+1 to Ctrl+9 put an entry back, and the panel gets out of the way for the paste.
- **Nothing marked as a secret is ever read.** A password manager's copy carries a mime type
  that says so, and the content is never taken. Text shaped like a key is left out too.
- **Take over from Plasma.** Klipper's saved history can be adopted, keeping the times it
  already had, so replacing the built-in tool costs you nothing.
- **Empty the clipboard on its own**, on a timer, when the machine suspends or when the screen
  locks. Saved entries are left alone, and it works with the history switched off.
- **Take the tracking out of copied links**, campaign and click parameters removed the moment a
  link arrives, and everything else left byte for byte as it was. Every rule is listed under
  its site with a switch of its own, a name of your own can apply everywhere or to one site
  and its subdomains, and switching a name off for one site leaves it alone everywhere else.
  The clipboard page names what the last clean took out.
- **Turn what was copied into something else**: plain text, laid out JSON, or Markdown made
  from the copy's own HTML, read at the moment you ask rather than stored. The result is shown
  first with a sentence measuring it, the clipboard changes only when you take it, and the
  original stays in the history.

### The shelf

- **A place to put things down mid-task.** Drop files, folders, text or links onto it and they
  wait until dragged somewhere else: a file manager, an upload field, a chat. Several things
  dropped together stay together as one pile.
- **Dropping stages, never copies.** A local file is held by its path; only content with no
  file behind it, an image dragged out of Firefox or a snippet of text, is written into the
  shelf's own directory. A web address stays a link and is never fetched.
- **Reachable mid-drag.** A thin strip on the right screen edge opens the shelf the moment a
  drag touches it, and Ctrl+Alt+S works even with a file in hand. A drag elsewhere on the
  desktop is invisible to every Wayland client, so the strip is the honest version of a shelf
  that appears when dragging starts.
- **Per item**: open, reveal in the file manager, copy the path, take it off. Items whose file
  has meanwhile vanished dim and say so instead of offering a dead drag.
- **A closer look on hover.** A row opens underneath itself: an image at a readable size, the
  first thousand characters of a dropped text, a link or a path in full, and a file that has
  gone from disk says so.
- **It lives where you put it.** Drag the shelf by its header, with the same live outline the
  panel shows, and it reopens there; pick which edge the strip and the shelf hang from until
  then.
- **It survives restarts** behind a setting, and an item dragged to a destination that accepted
  it leaves the shelf on its own, the way a hand-off should.

<p align="center">
  <img src="docs/assets/readme/shelf.gif" width="220" alt="The shelf filling up and emptying again: things dropped on it wait, then leave for Copy Here">
</p>

<p align="center">
  <sub>The shelf is young, and the idea is already whole: put something down, keep working,
  pick it up where it is needed.</sub>
</p>

### The suite itself

- **Every utility has its own switch** in Settings, in the section for its page, and it takes
  effect at once with no restart. Switched off, a utility's thread ends, its connections,
  handles and readings go with it, and it hides from the panel. Dictation's card keeps a switch
  of its own as well. With all three sound utilities
  off Kavverna leaves the audio graph entirely; with both monitors off it lets go of the
  graphics cards.
- **Utilities can be removed altogether** from the Utilities list, which takes them out of the
  panel and the settings. Putting one back restores what it was configured to do, since
  removing it never writes to its own settings.
- **Three themes, each designed whole.** Torch is the cavern Kavverna has always been; Tide
  floods it in blue-slate; Ember burns it down in red. Every one has a light and a dark
  variant, every text and surface pair was measured against WCAG AA before its values froze,
  and the palette applies the moment it is picked. Following the desktop or pinning light and
  dark works the same in all three.
- **The panel opens where it is useful.** Beside the tray icon by default, wherever your bar
  lives; or wherever you last dragged it, one spot per screen; or the old corner. Drag it by
  its header, and an outline the exact size of the panel shows where it will land. A screen
  that leaves sends the panel and the shelf to the first still connected, and the spot kept on
  the one that left waits for its return.
- **Choose whether the panel floats over everything.** Above every window, fullscreen included,
  is how it has always been; the ordinary panel layer lets fullscreen applications cover it and
  closes the panel once another window takes the focus.
- **A tray menu that reaches the whole suite**, not just keep awake: mute every microphone, move
  to the next output, open the history.
- **A shortcut for every utility worth reaching blind**: the panel, the clipboard, the shelf,
  dictation, the shortcut guide, keep awake, mute every microphone, the next output. Registered through the desktop, so System
  Settings lists them beside every other shortcut and rebinding is done there.
- **Settings are an index, not a scroll.** Thirteen groups, closed, each saying in a line what it
  holds, and one open at a time, so the last setting is a tap away rather than a page of
  scrolling.
- **Each utility says what it costs**: nothing at rest, reads on a timer, watches the
  clipboard. The label sits beside the switch, so the choice is made against a fact.
- **Updates through pacman, off by default.** Switched on under Settings, Updates, a pacman
  install asks GitHub at most once a day, or on Check now, whether a newer release exists,
  downloads it and checks its signature against the key built into the app. Restart to update
  installs it with one password prompt, never in the middle of a dictation. A new version that
  does not start properly within a minute is rolled back and never offered again. Turning them
  on is recommended.
- **`--selftest`** reports what the machine offers of everything Kavverna relies on, one line
  each, the graphics card dictation would use and its model included, so a report from an
  untested distribution arrives as data.

### Energy and tools

- **Keep awake** for a set time or until switched off, with a live countdown in the panel,
  extend while running, and a choice between holding off sleep alone or the displays as well.
  It talks to the power daemon, so it is honoured rather than hoped for.
- **Move the pointer** to a random place at a random interval inside a range you choose, and
  press a key as well or instead, for the idle watchers that only count the keyboard. It goes
  through KWin's own fake input, so there is no daemon to run and no group to join.
- **Quick toggles** in one row: dark mode, night light, lock, screens off and eject. Night
  light turns warm at once even when it was never set up, and turning it off puts back the
  settings it had. Eject unmounts and ejects every removable drive and says why when one
  refuses.
- **Every global shortcut on one screen.** `Meta+K` opens a guide listing every shortcut the
  desktop knows, grouped by application with Kavverna first, with a search field. Escape
  clears the search, then closes.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/dark-guide.png">
    <img src="docs/assets/readme/light-guide.png" width="760" alt="The shortcut guide: every global shortcut grouped by application in three columns, with a search field">
  </picture>
</p>

## Install

### On Arch, building it yourself

The `PKGBUILD` builds from the tagged release and installs the binary, the desktop entry and
the icon the way anything else on the system does:

```sh
git clone https://github.com/novasvilla/kavverna
cd kavverna/packaging
makepkg -si
```

`pacman -R kavverna` removes it again. This is the route to take on a machine you keep: it
links against the Qt 6, PipeWire and SQLite that machine actually has, so a later system
update cannot leave it pointing at a library that has moved.

### On Arch, the package attached to a release

Every [release](https://github.com/novasvilla/kavverna/releases) carries a built
`kavverna-<version>-x86_64.pkg.tar.zst`. It is for Arch or CachyOS on x86_64, running Plasma 6
on Wayland, with the Qt 6 the system already has:

```sh
curl -LO https://github.com/novasvilla/kavverna/releases/latest/download/kavverna-x86_64.pkg.tar.zst
sudo pacman -U kavverna-x86_64.pkg.tar.zst
```

That URL always points at the newest release, and `pacman` takes the version from inside the
package rather than from the file name. Downloaded first rather than handed to `pacman` as a
URL, because a remote file makes pacman look for a GPG signature beside it, and the package
is signed with minisign instead. To check it against the key in
[`packaging/kavverna.pub`](packaging/kavverna.pub):

```sh
curl -LO https://github.com/novasvilla/kavverna/releases/latest/download/kavverna-x86_64.pkg.tar.zst.minisig
minisign -Vm kavverna-x86_64.pkg.tar.zst -P RWRmYEnIxe0qgKcpUT2reqMISKb2ckOoggIKc+PfV5E+2fmP0Y3EDWVU
```

A `.sha256` checksum is published beside it as well.

`pacman` resolves the same dependencies the source build does, since both come from the same
`PKGBUILD`. The trade is that this binary was linked against whatever Arch shipped on the day
of the release rather than against what is on your machine now, which is why building it
yourself is the recommended route.

### Updates

Updates are off by default, so Kavverna sends nothing anywhere until you allow it. Turning them
on is recommended, under Settings → Updates. Either route above is a pacman install, and a pacman
install can update itself once they are on. The update is the release
package, so a copy built with `makepkg` is replaced by the prebuilt one the first time it
updates. A binary run from anywhere other than `/usr/bin` never updates itself.

### Anywhere else

Building needs a Rust toolchain, `clang` (the Rust-to-Qt bridge reads C++ headers through
libclang), `pkgconf`, the development headers for Qt 6 Base, Qt 6 Declarative and PipeWire,
and for dictation's whisper.cpp `cmake`, `vulkan-headers`, `spirv-headers` and `glslc` (from
`shaderc`). Those are the Arch names; other distributions ship the same things with a `-dev`
or `-devel` suffix. Running needs `layer-shell-qt`, `kirigami` and the Vulkan loader beside
the libraries the build linked, `plasma-workspace` for the dark mode toggle, and on a Qt older
than 6.10 also the separate Qt Wayland package, which has since moved into Qt Base.

```sh
git clone https://github.com/novasvilla/kavverna
cd kavverna
cargo build --release
./target/release/kavverna-shell
```

A prebuilt binary is attached to every
[release](https://github.com/novasvilla/kavverna/releases), built on Arch with Qt 6. Either
way, `kavverna-shell --selftest` prints one line per thing the machine must offer, so a
missing piece names itself instead of failing quietly.

## What you need

- KDE Plasma 6 on Wayland. Tested on CachyOS with Plasma 6.7 and Qt 6.11.
- PipeWire for the mixer.
- A Vulkan driver for dictation. A discrete graphics card makes it fast; without one it still
  works, more slowly.

Other distributions are not supported yet, which means untested rather than refused. Everything
KDE specific is reached over D-Bus and QML imports rather than linked, so widening support is a
matter of adding backends rather than rewriting.

## Private by default

Kavverna connects to the network only when you press Download for a speech model, or when you
switch updates on. The model comes from Hugging Face (huggingface.co, which hands it over from its
own download servers), over HTTPS only, and is verified by checksum. Updates are off by default;
switched on, in a pacman install, Kavverna asks GitHub once a day (or on Check now) which release
is the latest and downloads a newer one, verified against the signing key built into the app
before pacman sees it.
There is no account and no telemetry.
The AI agents utility can ask your installed Claude Code for its usage, and Claude Code contacts
Anthropic with its own sign-in to answer, the same as when you type `/usage`. Kavverna makes no
network request and reads no credential for it. What you copy is stored under `$XDG_DATA_HOME/kavverna` in a database only
your user can read, and the settings live beside it with the same permissions. All of it can be
deleted at any time from the panel or by removing the directory.
See [docs/PRIVACY.md](docs/PRIVACY.md).

## What Wayland does not allow

Being straight about this up front, because these limits are not going away:

- **Which application copied something cannot be known.** A selection carries no client
  identity and KWin exposes no foreign toplevel protocol. So there is no source column, and
  exclusions work by the mime type a password manager sets rather than by application.
- **The tray icon cannot show text.** A StatusNotifierItem carries an icon and nothing else,
  so the live numbers live in the panel, one click away.
- **An ordinary window cannot place itself.** Kavverna's surfaces are layer shell, which is
  placed by its own anchors and margins, and the tray click carries the icon's coordinates on
  Plasma, so the panel can open beside the icon and be dragged anywhere. On a desktop without
  layer shell, GNOME among them, the compositor places the panel and every placement setting
  is inert.
- **A drag in progress elsewhere is invisible.** A client learns of a drag only when it
  crosses the client's own surface, so the shelf cannot pop up the moment a drag starts
  anywhere; the always-present edge strip and a shortcut that works mid-drag are the honest
  versions.
- **Emptying the clipboard fights Plasma.** Klipper puts the content straight back unless its
  Prevent empty clipboard option is turned off.
- **Per-process power draw cannot be measured.** RAPL needs root, so anything labelled energy
  use would be an estimate, and none is shown rather than showing a guess.

## What is next

In roughly this order. Anything here is a good place to start if you want to help.

- **Transcribing an audio file** with the same speech models dictation uses, in 0.7.2.
- **A dictation history** of earlier takes.
- **Cleaning up the text after dictating**, before it is pasted.
- **More speech engines and models** to choose from.
- **Keeping the sound output you chose** when a monitor or headset reconnects.
- **Monitor alerts** for sustained load, heat, memory pressure or low storage.
- **Pasting straight from the picker** into the application you were in, which needs synthetic
  input and is why it is not here yet.
- **Text snippets**, expanded through the input method rather than by typing keystrokes, so it
  needs no privilege at all.
- **A scratchpad** for the notes that are on their way somewhere else.
- **Answering in KRunner**, so the history and the snippets are reachable from the launcher
  everyone already uses.
- **A second history for the middle-click selection**, which macOS has no concept of.
- **Fan control**, last, with its own privileged daemon and a thermal watchdog. A fan left
  stopped can damage hardware, so it waits until it can be done properly.

Deliberately not here, because Plasma already does them well: window management and tiling,
another launcher, screen OCR, day and night theme switching, file manager context actions, and
a panel applet for live readings, since Plasma ships seven system monitor applets and being the
eighth is not the point of this suite. The point is one place for everything.

## Contributing

More tools are welcome, and adding one is a smaller job than it looks: a descriptor in the
feature catalogue, a crate that knows nothing about Qt, and a section in the panel.
[CONTRIBUTING.md](CONTRIBUTING.md) walks through it.

## Credit

Written by [@novasvilla](https://github.com/novasvilla),
[on LinkedIn](https://www.linkedin.com/in/novasvilla/).

Inspired by [Vorssaint](https://github.com/vorssaintapp/vorssaint-utils), which is where these
ideas come from. GPL-3.0-or-later, the same licence they chose.

Thanks to Ian Ponce for his early feedback on this software.
