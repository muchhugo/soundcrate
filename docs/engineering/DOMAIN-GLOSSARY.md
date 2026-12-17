# Domain glossary

The words the code uses for the same things. Use these names; don't invent
synonyms.

| Concept | Meaning | Name in code | Type or unit | Source |
|---|---|---|---|---|
| Sample | One audio file in the user's folders | `Sample` | `path`, `name`, `folder` (relative to the chosen folder), `kind` | `desktop/src/scan.rs` |
| Sample `kind` (today) | The file extension shown in the list (`wav`, `mp3`...). Not the sound type yet | `Sample::kind` | string | `desktop/src/scan.rs` |
| Sound type (planned) | Kick, snare, hat, loop, one shot... Not in the code yet. When it lands it needs a name that doesn't clash with `kind` above | none yet | | plan |
| Mono audio | Decoded samples, channels averaged | return of `decode_mono`, `load_mono_at` | `Vec<f32>` plus rate in Hz | `core/src/audio.rs` |
| Clip | The 10 s window the model sees | `prepare_clip`, `clip_for_file` | `CLIP_SAMPLES` = 480 000 samples at `SAMPLE_RATE` = 48 000 Hz. Shorter sounds are repeated and the rest is silence; longer ones keep their first 10 s | `core/src/clap.rs` |
| Embedding | The model's vector for one clip, scaled to length 1 | `embed_clips`, `embed_file` | `Vec<f32>` of `DIM` = 512 | `core/src/clap.rs` |
| Similarity | Cosine between two embeddings; 1 is identical | `cosine` | `f32`, -1 to 1 | `core/src/clap.rs` |
| CLAP model | The ONNX export of `laion/larger_clap_music`'s audio half | `ClapAudio` | input `waveform` `[B, 480000]`, output `embedding` `[B, 512]` | `models/export_clap.py` |
| Drag out | Dragging a sample from the window into another app | `drag_out::start` | file path | `desktop/src/drag_out.rs` |
