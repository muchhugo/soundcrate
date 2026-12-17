# Phase 0 results

Three technical tests before building the app. All numbers come from the
`Phase 0` workflow on GitHub Actions runners, so they are server CPUs, not
music laptops.

## Decision

- **Stack:** Rust for everything, GPUI 0.3.0 for the window. Kept.
- **Model:** `laion/larger_clap_music` (Apache-2.0), audio half exported to one
  ONNX file with the mel spectrogram inside, run with ONNX Runtime through
  `ort` 2.0.0-rc.15. Kept.
- **Open:** whether CLAP alone can name sound types (kick, snare, loop) from
  text. See below.

## Test 1: window, preview, drag out

| | macOS 26 (universal) | Windows x64 | Linux x64 |
|---|---|---|---|
| Builds | yes | yes | yes |
| Opens and stays open 15 s in CI | yes | yes | yes |
| Plays on click | needs a real machine | needs a real machine | needs a sound card (CI has none) |
| Drag into Ableton Live | needs a real machine | needs a real machine | no drag out; copies the path |
| Drag into FL Studio | needs a real machine | needs a real machine | |

The drag uses the `drag` crate 2.2.0. On macOS it starts inside the
mouse-move handler, as AppKit requires; on Windows it runs outside GPUI's
borrow of the app.

## Test 2: CLAP in Rust

- **Same result as Python:** cosine between the Rust vector and the original
  model in Python was 1.000000 for all 10 test files (minimum and mean).
- **Mel spectrogram in the graph:** differs from Hugging Face's by 0.00003 dB
  at most.
- **ONNX file:** 280 MB (fp32).

Time per file, one 10 s clip:

| Runner | Model load | Decode | Embed, one at a time | Embed, batches of 8 |
|---|---|---|---|---|
| Linux x64 | 1.0 s | 0.5 ms | 169 ms | 163 ms |
| Windows x64 | 2.1 s | 1.5 ms | 392 ms | 325 ms |
| macOS (Apple silicon) | pending | | | |

At about 0.2 to 0.4 s per file, a first scan of 10 000 samples takes roughly
half an hour to an hour on these runners. Phase 1 needs to run it in the
background, save the vectors, and only process new or changed files.

### What the test sounds can't tell us

The 10 test files are synthetic (sine kicks, noise hats, simple loops). On
them:

- Nearest sound mostly made sense: hats with hats, kicks with kicks, snares
  with snares. But every sound's closest match scored between 0.92 and
  1.00, so the scores don't separate much.
- Naming the sound from text (`"a kick drum one shot"`, `"a drum loop"`...)
  picked "drum loop" for all 10.

Both need a check with real samples before phase 1 relies on them. Sorting by
type may need folder and file names, or a small classifier trained on the
vectors, rather than text alone.

## Test 3: model license

`laion/larger_clap_music` is published under Apache-2.0 on Hugging Face. The
app can ship the weights with the license text and a notice.
