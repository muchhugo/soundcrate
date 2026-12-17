# Soundcrate

A sample browser for the sounds already on your computer, in the spirit of
Splice: point it at your sample folders and it sorts them by type (kick, snare,
loop, one shot), key, tempo and genre, finds sounds that are alike, plays them
on click and lets you drag them straight into your DAW.

[Leia em português](README.pt-BR.md)

## Status

Phase 0: three small technical tests before the app is built.

| Test | Where | What it shows |
|---|---|---|
| 1. Window, preview, drag out | `desktop/` | A GPUI window lists a folder, plays a sample on click and drags it into Ableton Live and FL Studio on macOS and Windows. |
| 2. CLAP in Rust | `core/`, `models/` | The CLAP audio model exported to ONNX and run from Rust gives the same vectors as the original in Python, and how long it takes per file. |
| 3. Model license | below | The weights can ship inside a free app. |

The CI workflow `Phase 0` runs all three on macOS, Windows and Linux and keeps
the test builds of the window as downloads. Results so far are in
[docs/phase0.md](docs/phase0.md).

### Model

[`laion/larger_clap_music`](https://huggingface.co/laion/larger_clap_music),
a CLAP model trained on music, released under Apache-2.0. Its audio half is
exported with `models/export_clap.py` into one ONNX file that takes raw 48 kHz
samples and returns a 512-number vector; the mel spectrogram is inside the
graph, so the app only decodes, resamples and pads.

## Layout

- `core/`: the engine in Rust. Reads any common audio file, resamples it, and
  runs CLAP through ONNX Runtime. `soundcrate embed` and `soundcrate similar`
  are the command line for the tests.
- `desktop/`: the GPUI window.
- `models/`: Python scripts that export the model and check the Rust output
  against it. They are only for development; the app does not need Python.

## Building

```sh
cargo test -p soundcrate_core          # engine
cargo run -p soundcrate-desktop -- ~/Samples   # window
```

On Linux the window needs the X11, Wayland, Vulkan, fontconfig and ALSA
development packages (see `.github/workflows/phase0.yml`).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and send a change,
and [SECURITY.md](SECURITY.md) to report a security problem. The project's rules
are in [docs/engineering](docs/engineering/DEVELOPMENT-STANDARDS.md).

## License

MIT. GPUI is Apache-2.0; the CLAP weights are Apache-2.0.
