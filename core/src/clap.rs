//! The CLAP audio model, run with ONNX Runtime.
//!
//! The ONNX file is made by `models/export_clap.py`. It takes the raw waveform and
//! does the mel spectrogram itself, so this side only has to decode, resample to
//! 48 kHz and fit the sound into a 10 second clip the way CLAP was trained:
//! short sounds are repeated, then padded with silence; long ones keep their start.

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use ort::session::Session;
use ort::value::Tensor;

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

pub struct ClapAudio {
    session: Session,
    _env: ort::environment::Environment,
}

impl ClapAudio {
    pub fn load(model: &Path) -> Result<Self> {
        let env = ort::init()
            .with_name("soundcrate")
            .build()
            .map_err(|e| anyhow!("starting ONNX Runtime: {e}"))?;
        let mut builder = Session::builder(&env).map_err(|e| anyhow!("{e}"))?;
        let session = builder
            .commit_from_file(model)
            .map_err(|e| anyhow!("loading {}: {e}", model.display()))?;
        Ok(Self { session, _env: env })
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
        let (shape, data) = outputs["embedding"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        ensure!(
            shape.len() == 2 && shape[0] as usize == clips.len() && shape[1] as usize == DIM,
            "unexpected output shape {shape:?}"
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

    #[test]
    fn cosine_basics() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    }
}
