# Development standards

Adopted from [muchhugo/development-standards](https://github.com/muchhugo/development-standards)
at revision `c80f913d0cfab5e63bc850833f1dd214a3b65006`, on 2026-12-17.
This file is the local policy. A newer upstream revision is something to
review and reconcile here, not an automatic change.

**Required** rules are obligations inside the task. **Recommended** rules need
judgment. **Project decisions** are choices made for Soundcrate.

## Project profile

- **Stage:** 0.1.0, the first complete build for testing. What still needs a real
  computer is in [docs/testing.md](../testing.md); the stack decision is in
  [docs/phase0.md](../phase0.md).
- **Languages:** Rust (edition 2024, stable 1.100 or newer), Python 3.13 for the
  model scripts in `models/` only.
- **Packages:**
  - `core/` (`soundcrate_core`): decoding (symphonia), resampling (rubato),
    analysis (BPM, key, loudness), name reading (`tags`), the SQLite library
    with FTS5 search (rusqlite), folder scanning, CLAP through ONNX Runtime
    (`ort`, `tokenizers`), similar-sound search and label suggestions
    (`similar`), pitch and tempo changes (`stretch`), the `soundcrate`
    command line.
  - `desktop/` (`soundcrate-desktop`): GPUI 0.3.0 app, background work
    (`engine`: scanning with `notify`, analysis, the model), playback (rodio),
    drag out to other apps (`drag` crate on macOS and Windows), strings in
    Portuguese, English and Spanish (`i18n`).
  - `models/`: export of `laion/larger_clap_music` to ONNX and checks against
    the Python model. The app never runs Python.
- **Boundaries:** `desktop` depends on `core`; `core` knows nothing about the UI.
  The ONNX model takes raw 48 kHz mono samples; the mel spectrogram lives
  inside the graph.
- **Data:** the user's sample folders, read only. The app writes only its own
  library (`library.db` in the data folder, or `SOUNDCRATE_DATA`) and the
  prepared copies it makes for dragging, in the system temp folder. No server,
  no account. The one network call is the model download described under
  Required.
- **Systems:** macOS on Apple silicon (ONNX Runtime has no prebuilt library
  for Intel Macs), Windows x64, Linux x64 (Linux
  has no drag out; it copies the path instead).

### Commands and evidence

| Purpose | Command (repository root) | Source | Evidence |
|---|---|---|---|
| Format | `cargo fmt --all --check` | rustfmt | Passed locally on Linux at `c40968a`; CI job `lint` |
| Lints | `cargo clippy --locked --workspace --all-targets -- -D warnings` | clippy | Passed locally on Linux at `c40968a` (`ort-dynamic`); CI job `lint` |
| Engine tests | `cargo test --locked -p soundcrate_core` | `core/` | 46 passed, 2 ignored (need the model) locally (`ort-dynamic`); CI job `core` on all three systems |
| App tests | `cargo test --locked -p soundcrate-desktop` | `desktop/` | 6 passed locally (every string and label in three languages, the model download's checks) |
| App | `cargo run -p soundcrate-desktop -- <folder>` | `desktop/` | Driven by hand under Xvfb on Linux with test samples; CI job `app` runs it with the real model until every sound is analysed and embedded; CI smoke test opens it on all three systems |
| Text check | `cargo run -p soundcrate-desktop -- --check-text` | `desktop/src/fonts.rs` | Passed locally on Linux under Xvfb; CI job `desktop` on all three systems, the app inside the Mac disk image and the installed Windows app |
| Mac app and disk image | `scripts/mac-app.sh build && scripts/mac-dmg.sh build` | `scripts/`, `packaging/macos/` | Runs in CI only (Apple silicon, ad-hoc signed); CI mounts the DMG and checks it |
| Windows installer | `iscc /DAppVersion=<version> packaging\windows\soundcrate.iss` | `packaging/windows/` | Runs in CI only; CI installs, checks and uninstalls it |
| Export model | `python models/export_clap.py --out build/clap_audio.onnx` | `models/` | Runs in CI job `clap` with the real weights |
| Compare with Python | `cargo run --release -p soundcrate_core --bin soundcrate -- embed ...` then `python models/reference.py ...` | `.github/workflows/ci.yml` | CI job `clap`: minimum cosine 1.000000 over 10 files |
| Publish a release | Actions > Release > Run workflow, version as in `Cargo.toml` | `.github/workflows/release.yml` | GitHub release with the Mac DMG, the Windows installer, the model files and `SHA256SUMS` |

## Simplicity and responsibilities

**Required:** the smallest solution that solves the whole problem; no layers or
settings for needs nobody has yet; one source of truth for shared rules; fix
the cause, not the symptom. Keep decoding, model and similarity in `core/` and
screens in `desktop/`.

## Reuse and evidence

**Required:** before writing new code, look in `core/` and `desktop/` for
something that already does it, then at the standard library and the installed
crates. Check the official docs for the version in `Cargo.lock`; GPUI changes
between releases and its examples on `main` may not match 0.3.0. If the docs
don't settle it, read the crate source or try a small test, and call a guess a
guess. A new dependency needs a reason: fit, license, maintenance and size.

## Code, names and languages

**Project decision:**

- Code, identifiers, file names, comments, test names and technical docs in
  English.
- Commit descriptions and PR titles and bodies in Brazilian Portuguese; commit
  types and scopes in English.
- The window's text is in Portuguese, English and Spanish, in
  `desktop/src/i18n.rs`, and follows the system language. A new string needs
  all three; the app tests check that none is missing.
- README, CONTRIBUTING and SECURITY have an English file and a `.pt-BR.md` copy.

**Required, Rust:** follow rustfmt and the Rust API naming guidelines:
`snake_case` for functions, variables and modules, `PascalCase` for types,
`UPPER_SNAKE_CASE` for constants. Put the unit in a name when the type doesn't
say it (`sample_rate_hz` style, or a constant like `CLIP_SAMPLES`). Use the
words in the [glossary](DOMAIN-GLOSSARY.md).

**Recommended:** functions around 40 lines and modules around 400 are a signal
to look again, not a limit.

## Comments

**Required:** names and structure explain what the code does. Comments explain
why: a platform quirk (the drag must start inside the mouse-move handler on
macOS), a number that must match the model (48 kHz, 480 000 samples), a choice
that looks wrong but isn't. No banners, no history, no commented-out code.

## Safety and contracts

**Required:**

- The app never writes, moves or deletes a sample file. Opening a folder only
  reads it.
- A bad or unusual audio file must give an error for that file, not crash the
  app or stop a scan.
- The ONNX file's inputs and outputs (`waveform` `[B, 480000]` at 48 kHz in,
  `embedding` `[B, 512]` out) are a contract between `models/` and `core/`.
  Changing one side means changing and checking the other.
- Stored vectors will be tied to one model file. Changing the model means
  computing them again, never mixing vectors from two models.
- No network calls from the app without a decision recorded here first.
  Decided for 0.1.0: release builds download the model files once, from this
  repository's GitHub release, into the default model folder, and check each
  file's SHA-256 and size built in by the Release workflow
  (`SOUNDCRATE_MODEL_URL`, `SOUNDCRATE_MODEL_FILES`). Nothing else goes out.
- Releases are published only by `.github/workflows/release.yml`, started by
  hand or by a `v<version>` tag, with notes in `.github/release-notes/`.

## Verification

**Required:** run the checks that fit the change. Rust changes: fmt, clippy and
the `core` tests. Changes to the model or the audio pipeline: the CI `clap` job
must still show the Rust and Python vectors matching. Window changes: open it
and try the change; say which system you tried it on. Drag into Ableton Live
and FL Studio and audio latency can only be checked on a real Mac or Windows
machine; say so when you couldn't.

## Commits, PRs and review

**Required:** [Conventional Commits](https://www.conventionalcommits.org/) with
a short Portuguese description, verb in the infinitive, no final period, up to
about 72 characters:

```text
feat(core): ler arquivos AIFF
fix(desktop): parar o som ao trocar de pasta
ci: conferir formatação e clippy
```

Types: `feat`, `fix`, `refactor`, `perf`, `docs`, `test`, `build`, `ci`,
`chore`, `revert`. Scopes in use: `core`, `desktop`, `models`, `ci`, `docs`.
One logical change per commit. A security fix is never `chore`.

**Project decision:** Hugo Masuk is the author of commits; an agent that helped
is a `Co-Authored-By`. Hugo is the only maintainer, so there is no second human
reviewer; an agent's own check doesn't count as review. Work from agents goes
to `main` only when Hugo asked for it in the task, otherwise to a short-lived
English-named branch and a PR. Never force push.

## Docs

| File | What it is for |
|---|---|
| `README.md`, `README.pt-BR.md` | What Soundcrate is, its state, how to build |
| `CONTRIBUTING.md`, `CONTRIBUTING.pt-BR.md` | Issues, building, checks, commits, PRs |
| `SECURITY.md`, `SECURITY.pt-BR.md` | How to report a security problem |
| `docs/engineering/DEVELOPMENT-STANDARDS.md` | This file |
| `docs/engineering/DOMAIN-GLOSSARY.md` | The words the code uses |
| `docs/phase0.md` | Phase 0 results and the stack decision |
| `docs/testing.md` | What was checked for 0.1.0 and what needs a real computer |
| `.github/release-notes/` | The notes for each release, read by the Release workflow |
| `models/MODEL.md` | The model, its license and how it is exported |
| `AGENTS.md` | Short entry point for coding agents |

## Local differences from upstream

- The JavaScript/TypeScript naming table is left out; this project is Rust.
- The project profile lives in this file instead of a separate one.
- No continuity vault is set up. Decisions go in `docs/` and in commit and PR
  text.
