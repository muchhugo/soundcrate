# Soundcrate model files

These files let Soundcrate find similar sounds, search by a phrase and
suggest instruments and genres. Soundcrate reads them from this folder and
never sends anything over the network. Release builds download them by
themselves the first time and check each one's SHA-256.

| File | What it is |
| --- | --- |
| `clap_audio.onnx` | Turns 10 seconds of audio into a 512-number vector. |
| `clap_text.onnx` | Turns a phrase into a vector in the same space. |
| `tokenizer.json` | Splits a phrase into the tokens the text model reads. |

They are an export of [`laion/larger_clap_music`](https://huggingface.co/laion/larger_clap_music)
(CLAP, by LAION), licensed under the Apache License 2.0. The export scripts
are in `models/` in the Soundcrate repository.
