# Agent instructions

Soundcrate is a desktop sample browser in Rust: `core/` (audio decoding,
analysis, name reading, the SQLite library, CLAP through ONNX Runtime, similar
search, the `soundcrate` command line) and `desktop/` (the GPUI app, playback,
drag out, the model download). `models/` holds Python scripts used only in
development. `assets/` has the icon and logo, built by `scripts/make-icons.py`.

## Read before working

1. Confirm the branch, revision and pending changes. Keep work that isn't yours.
2. Read [docs/engineering/DEVELOPMENT-STANDARDS.md](docs/engineering/DEVELOPMENT-STANDARDS.md)
   for the rules that touch your task (naming, languages, commits, checks).
3. Read [docs/engineering/DOMAIN-GLOSSARY.md](docs/engineering/DOMAIN-GLOSSARY.md)
   when the task touches samples, clips, embeddings or similarity.
4. Read [docs/phase0.md](docs/phase0.md) before changing the model, the ONNX
   export or the audio pipeline: it has the measured results the stack rests on.

A link is not a read. Open the files above when the task needs them.

## Rules that matter most here

- Code, identifiers, comments and technical docs in English. Commit
  descriptions and PR text in Brazilian Portuguese, with English Conventional
  Commit types and scopes (`feat(core): ...`). The window's text lives in
  `desktop/src/i18n.rs` in Portuguese, English and Spanish; add all three.
- Never write, move or delete the user's sample files. The app reads them.
- Keep `core/` free of UI code; `desktop/` uses it as a library.
- The window's colours are in `desktop/src/theme.rs`, taken from the logo
  (ink, paper, crate wood, label green). Flat colours only: no gradients,
  glow, glass effects or purple, electric blue or cyan. Text uses the built-in
  Soundcrate Sans (`desktop/src/fonts.rs`). Pack covers without an image use
  the flat `COVERS` colours there.
- The bundled font has no symbol glyphs (stars, play, gear). Window icons are
  16x16 SVGs in `assets/ui/`, built into the app by `desktop/src/assets.rs`
  and drawn with `svg().path("ui/<name>.svg")`; add new ones to its list.
- Packs are found by `core/src/packs.rs` after a scan has seen every folder
  (`Library::set_packs`); until then a new file goes in its folder's known
  pack, or the first folder. A pack is told apart by its folder
  (`files.pack_dir`), not its name. `core/src/covers.rs`
  picks its cover; `desktop/src/covers.rs` keeps square thumbnails in the
  data folder's `covers/`. Never write into the pack folder.
- On macOS GPUI draws no text unless `gpui_platform` has the `font-kit`
  feature. `soundcrate-desktop --check-text` exits with 1 when the app can't
  draw text; CI runs it on every system and on the packaged apps.
- A tempo in a file name never makes it a loop by itself: the audio decides,
  and the name's tempo only weighs whether the length is whole bars
  (`Library::save_analysis`). Changing the analysis means raising
  `ANALYSIS_VERSION`, which measures everything again, unanalyzed files first.
- Nothing that reads the whole library runs on the window's thread: the
  sidebar, counts and list are read in the background, and lists that can
  hold thousands of items use `uniform_list`.
- Check official docs for the installed versions (`Cargo.lock`): GPUI 0.3.0,
  ort 2.0.0-rc.15, rodio 0.23, symphonia 0.5, rubato 0.16, rusqlite 0.44,
  notify 8, ureq 3, drag 2.2.0.
- The app goes online only to download the model, as recorded in the
  standards file. Don't add other network calls.
- Don't add dependencies, upgrade versions or refactor outside the task.
- Don't claim a check ran unless you ran it. Drag into a DAW and audio on a real
  device can only be checked on a real Mac or Windows machine.

## Verified commands

Run from the repository root. Evidence is in the standards file.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked -p soundcrate_core
cargo test --locked -p soundcrate-desktop
cargo run -p soundcrate-desktop -- <sample folder>
cargo run -p soundcrate-desktop -- --check-text
```

`cargo test -p soundcrate_core` downloads ONNX Runtime at build time. To use a
local copy instead: `--no-default-features --features ort-dynamic` with
`ORT_DYLIB_PATH` pointing at `libonnxruntime`.

## Git

Hugo Masuk is the author of commits; an agent that helped adds itself as
`Co-Authored-By`. One logical change per commit. Don't push to `main`, merge,
tag or publish a release unless Hugo asked for it in the task. Releases come
only from the Release workflow (`.github/workflows/release.yml`). Never force push.
