# Soundcrate

A sample browser for the sounds already on your computer, in the spirit of
Splice: point it at your sample folders and it sorts them by type (kick, snare,
loop, one shot), key, tempo and genre, finds sounds that are alike, plays them
on click and lets you drag them straight into your DAW.

[Leia em português](README.pt-BR.md)

## What it does

- **Library**: add any number of sample folders. Soundcrate scans them, keeps
  watching for new files, notices files that moved, and copes with a drive
  that isn't plugged in.
- **Reads the names**: instrument, loop or one shot, BPM, key, genre and pack
  from file and folder names (`FBR_Kick_01.wav`, `Dark_Melody_140_Am.wav`),
  in English and Portuguese.
- **Listens**: measures length, BPM, key, root note, loudness and brightness,
  and with the AI model, turns every sound into a vector.
- **Similar sounds**: the ≈ button lists the closest sounds in the library.
  You can also search by a phrase ("dark dry kick", "lofi piano loop") or drop
  any audio file on the window to find sounds like it.
- **Suggests labels**: sounds with no name to go by get an instrument and
  genre from their nearest labelled neighbours, marked as a suggestion with
  how sure it is. Every label can be corrected, and corrections win.
- **Browse**: search, filters (type, instrument, genre, BPM, key and
  compatible keys), favorites, collections, recent, duplicates.
- **Preview and drag**: plays on click, with the waveform. Select part of the
  waveform to keep a section, or turn on "In project" to hear and drag a copy
  in your project's key and tempo. Drag any row, or the prepared copy, into
  Ableton Live, FL Studio or any DAW.
- **Private**: everything stays on your computer. No account, no network.
- **Languages**: Portuguese, English and Spanish.

## Status

Version 0.1.0, the first complete build for testing. The CI workflow builds it
for macOS and Windows on every change, and keeps the model files as a separate
download. What still needs a real computer to confirm is listed in
[docs/testing.md](docs/testing.md). The phase 0 results that chose the stack
are in [docs/phase0.md](docs/phase0.md).

## Trying it

1. On GitHub, open **Actions**, the latest green **CI** run, and download
   `Soundcrate-macOS` (Apple silicon, M1 or newer) or `Soundcrate-Windows`,
   plus `Soundcrate-models`.
2. Unzip the app. On a Mac, the build is not notarized yet, so run this once
   in Terminal before opening it:
   `xattr -dr com.apple.quarantine Soundcrate.app`
3. Unzip `Soundcrate-models` anywhere, open **Settings** in Soundcrate and
   choose that folder under the AI model. Without it everything works except
   similar sounds, phrase search and label suggestions.
4. Add your sample folders and let it analyse. It works while you browse.

## Model

[`laion/larger_clap_music`](https://huggingface.co/laion/larger_clap_music),
a CLAP model trained on music, released under Apache-2.0. Its audio and text
halves are exported with `models/export_clap.py` and
`models/export_clap_text.py` into ONNX files; the mel spectrogram is inside
the audio graph, so the app only decodes, resamples and pads.

## Layout

- `core/`: the engine in Rust: decoding, analysis (BPM, key, loudness),
  name reading, the SQLite library with full-text search, folder scanning,
  CLAP through ONNX Runtime, similar-sound search and label suggestions, and
  pitch and tempo changes. `soundcrate` is its command line for tests.
- `desktop/`: the GPUI app.
- `models/`: Python scripts that export the model and check the Rust output
  against it. They are only for development; the app does not need Python.

## Building

```sh
cargo test -p soundcrate_core                    # engine
cargo run -p soundcrate-desktop -- ~/Samples     # app, adding a folder
```

On Linux the app needs the X11, Wayland, Vulkan, fontconfig and ALSA
development packages (see `.github/workflows/ci.yml`). Set `SOUNDCRATE_DATA`
to keep a test library apart from your own.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and send a change,
and [SECURITY.md](SECURITY.md) to report a security problem. The project's rules
are in [docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md).

## License

MIT. GPUI is Apache-2.0; the CLAP weights are Apache-2.0.
