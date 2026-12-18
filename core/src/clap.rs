//! The CLAP model, run with ONNX Runtime: [`ClapAudio`] turns sounds into
//! vectors and [`ClapText`] turns typed phrases into vectors in the same space,
//! so text search is a cosine between the two.
//!
//! The audio ONNX file is made by `models/export_clap.py`. It takes the raw
//! waveform and does the mel spectrogram itself, so this side only has to decode,
//! resample to 48 kHz and fit the sound into a 10 second clip the way CLAP was
//! trained: short sounds are repeated, then padded with silence; long ones keep
//! their start.
//!
//! The text ONNX file and its `tokenizer.json` are made by
//! `models/export_clap_text.py`.

use std::path::Path;
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow, ensure};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

use crate::audio;

/// CLAP listens at 48 kHz.
pub const SAMPLE_RATE: u32 = 48_000;
/// Ten seconds at 48 kHz.
pub const CLIP_SAMPLES: usize = 480_000;
/// Length of one embedding.
pub const DIM: usize = 512;

/// Fits mono 48 kHz samples into exactly one clip ("repeatpad"): repeat the
/// sound as many whole times as fit, then pad with silence. Longer sounds keep
/// their first ten seconds.
pub fn prepare_clip(samples: &[f32]) -> Vec<f32> {
    let mut clip = Vec::with_capacity(CLIP_SAMPLES);
    if samples.len() >= CLIP_SAMPLES {
        clip.extend_from_slice(&samples[..CLIP_SAMPLES]);
        return clip;
    }
    if !samples.is_empty() {
        let repeats = CLIP_SAMPLES / samples.len();
        for _ in 0..repeats {
            clip.extend_from_slice(samples);
        }
    }
    clip.resize(CLIP_SAMPLES, 0.0);
    clip
}

/// Cosine similarity of two embeddings.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

/// The ONNX Runtime environment, made once and shared by every model: `ort`
/// allows only one per process, even after the first is dropped.
fn environment() -> Result<Environment> {
    static ENV: Mutex<Option<Environment>> = Mutex::new(None);
    let mut env = ENV
        .lock()
        .map_err(|_| anyhow!("ONNX Runtime environment lock poisoned"))?;
    if let Some(e) = env.as_ref() {
        return Ok(e.clone());
    }
    let e = ort::init()
        .with_name("soundcrate")
        .build()
        .map_err(|e| anyhow!("starting ONNX Runtime: {e}"))?;
    *env = Some(e.clone());
    Ok(e)
}

/// Loads a model to run on the CPU, kept small in memory: no prepacked copy
/// of the weights and no memory arena. With both, the audio model took about
/// 1 GB; without them it takes about 400 MB, at the same speed for the one
/// or two clips it hears at a time.
fn load_session(model: &Path) -> Result<Session> {
    let env = environment()?;
    let mut builder = Session::builder(&env)
        .map_err(|e| anyhow!("{e}"))?
        .with_prepacking(false)
        .map_err(|e| anyhow!("{e}"))?
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(|e| anyhow!("{e}"))?;
    builder
        .commit_from_file(model)
        .map_err(|e| anyhow!("loading {}: {e}", model.display()))
}

/// Takes the `[batch, DIM]` "embedding" output and returns unit-length rows.
fn embeddings(outputs: &ort::session::SessionOutputs, batch: usize) -> Result<Vec<Vec<f32>>> {
    let (shape, data) = outputs
        .get("embedding")
        .ok_or_else(|| anyhow!("model did not return an embedding"))?
        .try_extract_tensor::<f32>()
        .map_err(|e| anyhow!("{e}"))?;
    ensure!(
        shape.len() == 2 && shape[0] as usize == batch && shape[1] as usize == DIM,
        "unexpected output shape {shape:?}"
    );
    ensure!(
        data.iter().all(|x| x.is_finite()),
        "model returned non-finite embeddings"
    );
    Ok(data
        .as_chunks::<DIM>()
        .0
        .iter()
        .map(|c| {
            let mut v = c.to_vec();
            normalize(&mut v);
            v
        })
        .collect())
}

pub struct ClapAudio {
    session: Session,
}

impl ClapAudio {
    pub fn load(model: &Path) -> Result<Self> {
        Ok(Self {
            session: load_session(model)?,
        })
    }

    /// Embeds clips already made by [`prepare_clip`]. Returns one unit-length
    /// vector of [`DIM`] numbers per clip.
    pub fn embed_clips(&mut self, clips: &[Vec<f32>]) -> Result<Vec<Vec<f32>>> {
        if clips.is_empty() {
            return Ok(Vec::new());
        }
        let mut flat = Vec::with_capacity(clips.len() * CLIP_SAMPLES);
        for c in clips {
            ensure!(
                c.len() == CLIP_SAMPLES,
                "a clip must be {CLIP_SAMPLES} samples"
            );
            flat.extend_from_slice(c);
        }
        let input = Tensor::from_array(([clips.len(), CLIP_SAMPLES], flat.into_boxed_slice()))
            .map_err(|e| anyhow!("{e}"))?;
        let outputs = self
            .session
            .run(ort::inputs!["waveform" => input])
            .map_err(|e| anyhow!("running CLAP: {e}"))?;
        embeddings(&outputs, clips.len())
    }

    /// Reads a file and embeds it.
    pub fn embed_file(&mut self, path: &Path) -> Result<Vec<f32>> {
        let clip = clip_for_file(path)?;
        Ok(self.embed_clips(&[clip])?.remove(0))
    }
}

/// Decodes a file and turns it into the clip CLAP takes.
pub fn clip_for_file(path: &Path) -> Result<Vec<f32>> {
    let a = audio::load_mono_at(path, SAMPLE_RATE, Some(10.5))
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(prepare_clip(&a.samples))
}

/// Most tokens the text model takes, `<s>` and `</s>` included. RoBERTa has 514
/// positions and the first two are reserved for padding.
pub const MAX_TOKENS: usize = 512;

/// The CLAP text model: turns phrases like "dark dry kick" into vectors that
/// can be compared with [`ClapAudio`]'s by [`cosine`].
pub struct ClapText {
    session: Session,
    tokenizer: Tokenizer,
}

impl ClapText {
    /// Loads `clap_text.onnx` and the `tokenizer.json` written next to it.
    pub fn load(model: &Path, tokenizer: &Path) -> Result<Self> {
        let tokenizer = load_tokenizer(tokenizer)?;
        Ok(Self {
            session: load_session(model)?,
            tokenizer,
        })
    }

    /// Token ids for each text, as the model sees them (before padding).
    pub fn token_ids(&self, texts: &[&str]) -> Result<Vec<Vec<u32>>> {
        let (batch, _) = encode(&self.tokenizer, texts)?;
        Ok(batch
            .iter()
            .map(|e| {
                e.get_ids()
                    .iter()
                    .zip(e.get_attention_mask())
                    .filter(|&(_, &m)| m == 1)
                    .map(|(&id, _)| id)
                    .collect()
            })
            .collect())
    }

    /// Embeds phrases. Returns one unit-length vector of [`DIM`] numbers per text.
    pub fn embed(&mut self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let (batch, seq) = encode(&self.tokenizer, texts)?;
        let mut ids = Vec::with_capacity(texts.len() * seq);
        let mut mask = Vec::with_capacity(texts.len() * seq);
        for e in &batch {
            ids.extend(e.get_ids().iter().map(|&x| i64::from(x)));
            mask.extend(e.get_attention_mask().iter().map(|&x| i64::from(x)));
        }
        let shape = [texts.len(), seq];
        let ids =
            Tensor::from_array((shape, ids.into_boxed_slice())).map_err(|e| anyhow!("{e}"))?;
        let mask =
            Tensor::from_array((shape, mask.into_boxed_slice())).map_err(|e| anyhow!("{e}"))?;
        let outputs = self
            .session
            .run(ort::inputs!["input_ids" => ids, "attention_mask" => mask])
            .map_err(|e| anyhow!("running CLAP text: {e}"))?;
        embeddings(&outputs, texts.len())
    }
}

/// Reads a `tokenizer.json`. The export writes the padding and truncation the
/// Python side uses; a file without them gets the same defaults here: pad on
/// the right to the longest text with `<pad>`, cut at [`MAX_TOKENS`].
fn load_tokenizer(path: &Path) -> Result<Tokenizer> {
    let mut tokenizer =
        Tokenizer::from_file(path).map_err(|e| anyhow!("loading {}: {e}", path.display()))?;
    if tokenizer.get_padding().is_none() {
        let pad_token = "<pad>".to_string();
        let pad_id = tokenizer
            .token_to_id(&pad_token)
            .with_context(|| format!("{} has no padding and no {pad_token}", path.display()))?;
        tokenizer.with_padding(Some(PaddingParams {
            strategy: PaddingStrategy::BatchLongest,
            pad_id,
            pad_token,
            ..Default::default()
        }));
    }
    if tokenizer.get_truncation().is_none() {
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: MAX_TOKENS,
                ..Default::default()
            }))
            .map_err(|e| anyhow!("{e}"))?;
    }
    if let Some(t) = tokenizer.get_truncation() {
        ensure!(
            t.max_length <= MAX_TOKENS,
            "{} truncates at {} tokens, the model takes {MAX_TOKENS}",
            path.display(),
            t.max_length
        );
    }
    Ok(tokenizer)
}

/// Tokenizes a batch and checks every row came out the same length. Returns
/// the encodings and that length.
fn encode(tokenizer: &Tokenizer, texts: &[&str]) -> Result<(Vec<tokenizers::Encoding>, usize)> {
    let batch = tokenizer
        .encode_batch(texts.to_vec(), true)
        .map_err(|e| anyhow!("tokenizing: {e}"))?;
    let seq = batch.first().map_or(0, |e| e.len());
    ensure!(
        batch.iter().all(|e| e.len() == seq),
        "the tokenizer did not pad the batch to one length"
    );
    Ok((batch, seq))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_sound_is_repeated_then_padded() {
        let s: Vec<f32> = (1..=200_000).map(|i| i as f32).collect();
        let c = prepare_clip(&s);
        assert_eq!(c.len(), CLIP_SAMPLES);
        assert_eq!(c[0], 1.0);
        assert_eq!(c[200_000], 1.0); // the second repeat starts here
        assert_eq!(c[399_999], 200_000.0);
        assert!(c[400_000..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn long_sound_keeps_its_start() {
        let s: Vec<f32> = (0..600_000).map(|i| i as f32).collect();
        let c = prepare_clip(&s);
        assert_eq!(c.len(), CLIP_SAMPLES);
        assert_eq!(c[CLIP_SAMPLES - 1], (CLIP_SAMPLES - 1) as f32);
    }

    #[test]
    fn empty_sound_is_silence() {
        assert!(prepare_clip(&[]).iter().all(|&x| x == 0.0));
    }

    /// A tiny word-level tokenizer with RoBERTa's special tokens, written the
    /// way the export writes tokenizer.json but without padding or truncation,
    /// so the defaults in [`load_tokenizer`] are what is tested.
    fn tiny_tokenizer(dir: &Path) -> std::path::PathBuf {
        let json = r#"{
          "version": "1.0",
          "truncation": null,
          "padding": null,
          "added_tokens": [
            {"id": 0, "content": "<s>", "single_word": false, "lstrip": false, "rstrip": false, "normalized": false, "special": true},
            {"id": 1, "content": "<pad>", "single_word": false, "lstrip": false, "rstrip": false, "normalized": false, "special": true},
            {"id": 2, "content": "</s>", "single_word": false, "lstrip": false, "rstrip": false, "normalized": false, "special": true},
            {"id": 3, "content": "<unk>", "single_word": false, "lstrip": false, "rstrip": false, "normalized": false, "special": true}
          ],
          "normalizer": null,
          "pre_tokenizer": {"type": "Whitespace"},
          "post_processor": {"type": "RobertaProcessing", "sep": ["</s>", 2], "cls": ["<s>", 0], "trim_offsets": true, "add_prefix_space": false},
          "decoder": null,
          "model": {"type": "WordLevel", "vocab": {"<s>": 0, "<pad>": 1, "</s>": 2, "<unk>": 3, "dark": 4, "dry": 5, "kick": 6, "vocal": 7, "chop": 8}, "unk_token": "<unk>"}
        }"#;
        let path = dir.join("tokenizer.json");
        std::fs::write(&path, json).unwrap();
        path
    }

    #[test]
    fn tokenizer_pads_and_truncates_like_python() {
        let dir = tempfile::tempdir().unwrap();
        let tok = load_tokenizer(&tiny_tokenizer(dir.path())).unwrap();
        let (batch, seq) = encode(&tok, &["dark dry kick", "vocal chop", ""]).unwrap();
        assert_eq!(seq, 5);
        assert_eq!(batch[0].get_ids(), [0, 4, 5, 6, 2]);
        assert_eq!(batch[1].get_ids(), [0, 7, 8, 2, 1]);
        assert_eq!(batch[1].get_attention_mask(), [1, 1, 1, 1, 0]);
        assert_eq!(batch[2].get_ids(), [0, 2, 1, 1, 1]);

        let long = vec!["kick"; 2 * MAX_TOKENS].join(" ");
        let (batch, seq) = encode(&tok, &[long.as_str()]).unwrap();
        assert_eq!(seq, MAX_TOKENS);
        assert_eq!(batch[0].get_ids()[0], 0);
        assert_eq!(batch[0].get_ids()[MAX_TOKENS - 1], 2);
    }

    #[test]
    fn cosine_basics() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    }
}
