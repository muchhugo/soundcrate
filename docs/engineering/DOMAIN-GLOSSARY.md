# Domain glossary

The words the code uses for the same things. Use these names; don't invent
synonyms.

| Concept | Meaning | Name in code | Type or unit | Source |
|---|---|---|---|---|
| Root | A sample folder the user added. Offline when its drive isn't plugged in | `Root` | `id`, `path`, `name`, `online`, `files` | `core/src/db.rs` |
| Sample | One audio file under a root, as the list shows it | `Row` | `id`, `path`, `name`, `folder` (between the root and the file), `pack`, `ext` | `core/src/db.rs` |
| Library | The SQLite database with every sample, its analysis, labels, vectors, collections and settings | `Library` | `library.db` in the data folder | `core/src/db.rs` |
| Scan | Walking a root to find new, changed, moved and missing files | `scan_root`, `ScanReport` | | `core/src/scan.rs` |
| Fingerprint | A cheap identity for a file (size plus bytes from its start and end), used to notice moves and exact duplicates | `fingerprint` | string | `core/src/scan.rs` |
| Kind | Loop or one shot | `Kind` | `Loop`, `OneShot` | `core/src/tags.rs` |
| Instrument | Kick, snare, hat, bass, piano... | `Row::instrument` | string | `core/src/tags.rs`, `core/src/similar.rs` |
| Name tags | What a file and folder name say: instrument, kind, BPM, key, genre | `NameTags`, `from_path` | | `core/src/tags.rs` |
| Source | Where a value came from, weakest first: measured, AI guess, name, user. A stronger source wins | `Source` | `Dsp`, `Ai`, `Name`, `User` | `core/src/db.rs` |
| Analysis | What is measured from the audio: length, BPM, key, root note, loudness, brightness, loop or one shot | `Analysis`, `analyze` | | `core/src/analysis.rs` |
| Key | Pitch class 0 (C) to 11 (B) and whether it is minor | `Key`, `KeySig`, `(u8, bool)` in the library | | `core/src/analysis.rs`, `core/src/tags.rs` |
| Mono audio | Decoded samples, channels averaged | `MonoAudio`, `decode_mono`, `load_mono_at` | `Vec<f32>` plus rate in Hz | `core/src/audio.rs` |
| Clip | The 10 s window the model sees | `prepare_clip`, `clip_for_file` | `CLIP_SAMPLES` = 480 000 samples at `SAMPLE_RATE` = 48 000 Hz. Shorter sounds are repeated and the rest is silence; longer ones keep their first 10 s | `core/src/clap.rs` |
| Embedding | The model's vector for one clip or one phrase, scaled to length 1 | `embed_clips`, `embed_file`, `ClapText::embed` | `Vec<f32>` of `DIM` = 512 | `core/src/clap.rs` |
| Similarity | Cosine between two embeddings; 1 is identical | `cosine`, `dot` | `f32`, -1 to 1 | `core/src/clap.rs`, `core/src/similar.rs` |
| Vector index | Every embedding in memory, searched for the nearest ones | `VectorIndex`, `nearest` | | `core/src/similar.rs` |
| Suggestion | An instrument or genre guessed from labelled neighbours, with a confidence | `Guess`, `classify` | `confidence` 0 to 1 | `core/src/similar.rs` |
| CLAP model | The ONNX export of `laion/larger_clap_music`: an audio half and a text half | `ClapAudio`, `ClapText` | audio in `waveform` `[B, 480000]`, out `embedding` `[B, 512]` | `models/export_clap.py`, `models/export_clap_text.py` |
| Project-key copy | A copy of a sample moved to the project's key and tempo, or cut to a section, written to the temp folder for dragging | `adjust`, `slice`, `write_wav` | WAV | `core/src/stretch.rs` |
| Drag out | Dragging a sample from the window into another app | `drag_out::start` | file path | `desktop/src/drag_out.rs` |
| Model download | Fetching the model files once on first start and checking each one | `download::download` | SHA-256 and size per file | `desktop/src/download.rs` |
