# Testing 0.1.0

What was checked for the first complete build, and what still needs a real
computer with a real sample library and a DAW.

## Checked

| What | How |
|---|---|
| Name reading, analysis, library, scanning, moved files, similar search, label suggestions, pitch and tempo | `cargo test -p soundcrate_core`: 46 tests |
| Every string and label in Portuguese, English and Spanish | `cargo test -p soundcrate-desktop` |
| CLAP in Rust matches Python, audio and text | CI job `clap` with the real weights |
| The app adds a folder, analyses and embeds every sound with the real model | CI job `app` on Linux |
| The app opens on macOS, Windows and Linux | CI job `desktop` smoke test |
| The app draws text with its built-in typeface on macOS, Windows and Linux | CI job `desktop`, `--check-text`, also on the app inside the Mac disk image and the installed Windows app |
| The Mac disk image has the app and the Applications link; the Windows installer installs, adds the Start menu entry and uninstalls | CI job `desktop` |
| First-start model download: progress, SHA-256 check, a bad file thrown away, Try again | A build with the release settings pointed at a local server, under Xvfb |
| Browsing by hand: list, filters, similar sounds, phrase search, collections, favorites, corrections, keyboard, sections and the project-key copy | Driven under Xvfb on Linux with synthetic samples and a model with random weights, so the rankings were not meaningful |

## Needs a real computer

- **Model download from GitHub**: the first start of a release build on a
  real connection, about 780 MB.
- **Dragging into a DAW** from the new screen, rows and prepared copies, in
  Ableton Live and FL Studio on macOS and Windows. Phase 0 showed the drag
  itself works; the new screen calls the same code.
- **Playback**: the test machine had no sound card. Check that a click plays
  at once, space stops, and the playhead follows.
- **Label suggestions on a real library**: how often the suggested
  instrument and genre are right. The defaults (15 neighbours, at least 3
  labelled examples per label, 45% confidence to show) are a starting point.
- **Key and BPM on real loops**: the measured key and BPM, and how the
  project-key copy sounds. Drum one shots no longer get a key.
- **Large libraries**: a first scan of tens of thousands of files, the time
  the model takes to listen to all of them, and the list scrolling while it
  works.
- **External drives**: unplugging and plugging back a drive with samples.
- **The int8 model**: a smaller model file, used only if its vectors stay
  within 0.98 of the full one. Not shipped yet.
- **App icon**: the crate shows in the Dock and Finder on macOS and in the
  taskbar, title bar and Explorer on Windows. The Windows build embeds it in
  the .exe; the Mac app gets it from `Soundcrate.app/Contents/Resources`.
- **Installers**: the Mac disk image window (background, the app on the
  left, Applications on the right), Open Anyway in Privacy & Security, and the
  Windows setup pages with the crate pictures, in English, Portuguese and
  Spanish.
- **Windows data removal**: in a disposable Windows profile, populate the
  default Soundcrate data directory with a test database and files in
  `covers/` and `models/`. Confirm that declining or silently uninstalling
  preserves them and that accepting removes the directory. Repeat with a
  directory junction inside the data folder pointing at a disposable external
  directory: the link should go, but the target's contents should stay. If
  the Soundcrate data directory itself is a junction, it should be left alone.
- **Pack covers on real libraries**: packs from Splice, Loopmasters and
  others name their artwork in many ways. Check that the right image shows
  and that big images don't slow the grid.
- **Big libraries**: with 100,000 samples or more, the window should stay
  smooth while a scan and the analysis run, and a folder holding many packs
  should open up into those packs once the scan ends.
- **Loop or one shot**: melodic one shots and drum fills with a tempo in
  their name should end up as one shots once analyzed.
- **Mac permissions**: macOS asks before an app reads Desktop, Documents or
  Downloads. Allow it when it asks.
