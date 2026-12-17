Português: [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md)

# Contributing to Soundcrate

Thanks for wanting to help. This guide explains how the project is built, how
to build it and how to send a change.

Soundcrate is in phase 0: small technical tests before the real app. Expect
things to move.

## Issues

- **Bugs:** open an issue with the [bug template](https://github.com/muchhugo/soundcrate/issues/new?template=bug.md). Tell us what you did, what you expected and what happened, with your system and its version. If it's about dragging into a DAW, say which DAW and version.
- **Ideas:** open an issue with the [idea template](https://github.com/muchhugo/soundcrate/issues/new?template=feature_request.md).
- **Security problems:** don't post the details in a public issue. See the [security policy](SECURITY.md).

You can write in English, Portuguese or Spanish.

## How the project is built

- **Engine in Rust** (`core/`): reads audio files (WAV, AIFF, FLAC, MP3, OGG,
  M4A), resamples them and runs the CLAP model through ONNX Runtime to get one
  vector per sound. Sounds with close vectors sound alike. It knows nothing
  about screens. `soundcrate embed` and `soundcrate similar` are its command
  line.
- **Window in GPUI** (`desktop/`): lists a folder, plays a sample on click and
  drags it into Ableton Live, FL Studio or any app that takes files. It uses
  the engine as a Rust library.
- **Model scripts in Python** (`models/`): export `laion/larger_clap_music` to
  ONNX and check that Rust gives the same vectors as the original. Only for
  development; the app never runs Python.

The words the code uses are in [the glossary](docs/engineering/DOMAIN-GLOSSARY.md),
and the full rules in [the development standards](docs/engineering/DEVELOPMENT-STANDARDS.md).

## Build

You need stable Rust 1.100 or newer (`rustup`).

### Engine (any system)

```bash
cargo test -p soundcrate_core
```

The build downloads ONNX Runtime. To use one you already have, build with
`--no-default-features --features ort-dynamic` and set `ORT_DYLIB_PATH` to
your `libonnxruntime`.

### Window

```bash
cargo run -p soundcrate-desktop -- ~/Samples
```

- **Mac:** Xcode command line tools. `scripts/mac-app.sh` makes a universal
  `Soundcrate.app` in `build/`.
- **Windows:** Visual Studio Build Tools with "Desktop development with C++".
- **Linux** (Ubuntu and Debian names):
  ```bash
  sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
    libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype-dev libasound2-dev
  ```

### Model

You need Python 3.13. The export downloads the full model's weights from
Hugging Face and writes a 280 MB ONNX file.

```bash
python -m venv .venv && . .venv/bin/activate
pip install torch==2.16.0 --index-url https://download.pytorch.org/whl/cpu
pip install -r models/requirements.txt
python models/export_clap.py --out build/clap_audio.onnx
cargo run --release -p soundcrate_core --bin soundcrate -- embed --model build/clap_audio.onnx ~/Samples/kick.wav
```

## Before you open a pull request

1. If the change is big, open an issue first so we can agree on the approach.
2. Run these and make them pass:
   ```bash
   cargo fmt --all --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked -p soundcrate_core
   ```
3. Soundcrate only reads your samples. A change must never write, move or
   delete them.
4. If you change the model export or the audio pipeline, the CI `clap` job must
   still show Rust and Python giving the same vectors.
5. Window changes: open the app and try them. Say which system, and which DAW
   if you tried dragging.
6. Use [Conventional Commits](https://www.conventionalcommits.org/), one change
   per commit. Example: `feat(core): ler arquivos AIFF`.
7. In the pull request, say what changes for people using the app and where you
   tested it.

GitHub Actions runs the engine tests on Mac, Windows and Linux, checks
formatting and lints, exports the real model and compares Rust with Python,
and builds and opens the window on all three systems. The test builds of the
window are kept as downloads on each run.
