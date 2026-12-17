//! Changes a sound's tempo and pitch, cuts slices of it and writes the result
//! as WAV. Tempo uses WSOLA (overlap-add of ~40 ms frames, each placed where it
//! lines up best with the one before), pitch is a stretch followed by a
//! band-limited resample.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::audio::{PlanarAudio, resample};

const FRAME_SECS: f64 = 0.040;
/// How far a frame may move from its nominal place to line up. Must cover about
/// half a period of the lowest pitch that should stay clean.
const TOLERANCE_SECS: f64 = 0.012;
const FADE_SECS: f64 = 0.005;
/// Pitch factors are rounded to `n / PITCH_BASE` so the resampler gets integer
/// rates; the error is under one cent.
const PITCH_BASE: usize = 1000;

/// Changes length by `ratio` (new_len / old_len, 0.25..=4.0) keeping pitch. WSOLA, ~40 ms frames.
pub fn time_stretch(samples: &[f32], sample_rate: u32, ratio: f32) -> Vec<f32> {
    if is_unity(ratio) || !ratio.is_finite() || samples.is_empty() || sample_rate == 0 {
        return samples.to_vec();
    }
    let ratio = f64::from(ratio.clamp(0.25, 4.0));
    let target = (samples.len() as f64 * ratio).round() as usize;
    let mut out = render(&[samples], sample_rate, ratio, None, target);
    out.pop().unwrap_or_default()
}

/// Moves pitch by `semitones` (-24..=24) keeping length: stretch then resample.
pub fn pitch_shift(samples: &[f32], sample_rate: u32, semitones: f32) -> Vec<f32> {
    if is_zero(semitones) || !semitones.is_finite() || samples.is_empty() || sample_rate == 0 {
        return samples.to_vec();
    }
    let (from, to) = pitch_rates(semitones);
    let ratio = from as f64 / to as f64;
    let mut out = render(
        &[samples],
        sample_rate,
        ratio,
        Some((from, to)),
        samples.len(),
    );
    out.pop().unwrap_or_default()
}

/// Both at once for every channel; tempo_ratio is the speed factor (1.2 = 20 % faster, so shorter).
/// Does the work in one stretch + one resample per channel; channels stay aligned (same length).
pub fn adjust(audio: &PlanarAudio, semitones: f32, tempo_ratio: f32) -> PlanarAudio {
    let semitones = if semitones.is_finite() {
        semitones
    } else {
        0.0
    };
    let tempo = if tempo_ratio.is_finite() && tempo_ratio > 0.0 {
        tempo_ratio.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let len = audio.channels.iter().map(Vec::len).max().unwrap_or(0);
    if (is_zero(semitones) && is_unity(tempo)) || len == 0 || audio.sample_rate == 0 {
        return audio.clone();
    }
    let target = (len as f64 / f64::from(tempo)).round() as usize;
    let (stretch, rates) = if is_zero(semitones) {
        (1.0 / f64::from(tempo), None)
    } else {
        let (from, to) = pitch_rates(semitones);
        (from as f64 / to as f64 / f64::from(tempo), Some((from, to)))
    };
    // Shorter channels are padded so every channel shares one timeline.
    let padded: Vec<Vec<f32>>;
    let inputs: Vec<&[f32]> = if audio.channels.iter().all(|c| c.len() == len) {
        audio.channels.iter().map(Vec::as_slice).collect()
    } else {
        padded = audio
            .channels
            .iter()
            .map(|c| {
                let mut c = c.clone();
                c.resize(len, 0.0);
                c
            })
            .collect();
        padded.iter().map(Vec::as_slice).collect()
    };
    PlanarAudio {
        sample_rate: audio.sample_rate,
        channels: render(&inputs, audio.sample_rate, stretch, rates, target),
    }
}

/// Cuts [start_secs, end_secs) (clamped), with 5 ms fades at both cut points when the cut is inside the sound.
pub fn slice(audio: &PlanarAudio, start_secs: f64, end_secs: f64) -> PlanarAudio {
    let rate = f64::from(audio.sample_rate);
    let len = audio.channels.iter().map(Vec::len).max().unwrap_or(0);
    let to_frame = |secs: f64| {
        if secs.is_nan() {
            0
        } else {
            ((secs * rate).round().max(0.0) as usize).min(len)
        }
    };
    let start = to_frame(start_secs);
    let end = to_frame(end_secs).max(start);
    let fade = ((FADE_SECS * rate).round() as usize).min((end - start) / 2);
    let channels = audio
        .channels
        .iter()
        .map(|c| {
            let mut out: Vec<f32> = (start..end)
                .map(|i| c.get(i).copied().unwrap_or(0.0))
                .collect();
            if fade > 0 {
                let n = out.len();
                if start > 0 {
                    for (i, s) in out[..fade].iter_mut().enumerate() {
                        *s *= i as f32 / fade as f32;
                    }
                }
                if end < len {
                    for (i, s) in out[n - fade..].iter_mut().enumerate() {
                        *s *= (fade - 1 - i) as f32 / fade as f32;
                    }
                }
            }
            out
        })
        .collect();
    PlanarAudio {
        sample_rate: audio.sample_rate,
        channels,
    }
}

/// Writes a 24-bit PCM WAV (interleaved), clipping to [-1, 1].
pub fn write_wav(path: &Path, audio: &PlanarAudio) -> Result<()> {
    if audio.channels.is_empty() {
        bail!("no channels to write to {}", path.display());
    }
    let channels = u16::try_from(audio.channels.len()).context("too many channels")?;
    let spec = hound::WavSpec {
        channels,
        sample_rate: audio.sample_rate,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .with_context(|| format!("creating {}", path.display()))?;
    let len = audio.channels.iter().map(Vec::len).max().unwrap_or(0);
    const FULL_SCALE: f32 = 8_388_607.0;
    for i in 0..len {
        for c in &audio.channels {
            let s = c.get(i).copied().unwrap_or(0.0);
            let s = if s.is_nan() { 0.0 } else { s.clamp(-1.0, 1.0) };
            writer.write_sample((s * FULL_SCALE).round() as i32)?;
        }
    }
    writer
        .finalize()
        .with_context(|| format!("writing {}", path.display()))
}

/// Semitones to move `from` key/note to the nearest `to` (result in -6..=6), pitch classes 0..11.
pub fn semitones_between(from: u8, to: u8) -> i32 {
    let d = (i32::from(to) - i32::from(from)).rem_euclid(12);
    if d > 6 { d - 12 } else { d }
}

fn is_unity(ratio: f32) -> bool {
    (ratio - 1.0).abs() < 1e-6
}

fn is_zero(semitones: f32) -> bool {
    semitones.abs() < 1e-6
}

/// Integer resampler rates whose ratio is the pitch factor of `semitones`.
fn pitch_rates(semitones: f32) -> (usize, usize) {
    let factor = 2f64.powf(f64::from(semitones.clamp(-24.0, 24.0)) / 12.0);
    let from = ((factor * PITCH_BASE as f64).round() as usize).max(1);
    (from, PITCH_BASE)
}

/// Stretches every channel by `stretch` with one shared set of frame positions,
/// resamples by `rates` (from, to) when given and fits each to `target` frames.
fn render(
    channels: &[&[f32]],
    sample_rate: u32,
    stretch: f64,
    rates: Option<(usize, usize)>,
    target: usize,
) -> Vec<Vec<f32>> {
    let len = channels.first().map_or(0, |c| c.len());
    let plan = if (stretch - 1.0).abs() < 1e-9 {
        None
    } else {
        // Frame positions come from the mix so every channel is cut at the same
        // places; picking them per channel would smear the stereo image.
        let mix: Vec<f32> = if channels.len() == 1 {
            channels[0].to_vec()
        } else {
            let scale = 1.0 / channels.len() as f32;
            (0..len)
                .map(|i| channels.iter().map(|c| c[i]).sum::<f32>() * scale)
                .collect()
        };
        Some(Wsola::plan(&mix, sample_rate, stretch))
    };
    channels
        .iter()
        .map(|c| {
            let stretched = match &plan {
                Some(p) => p.apply(c),
                None => c.to_vec(),
            };
            let mut out = match rates {
                // The rates are never zero, so the resampler cannot refuse them.
                Some((from, to)) => {
                    resample(&stretched, from as u32, to as u32).unwrap_or(stretched)
                }
                None => stretched,
            };
            out.resize(target, 0.0);
            out
        })
        .collect()
}

/// Where each output frame is read from in the padded input.
struct Wsola {
    frame: usize,
    hop: usize,
    pre_pad: usize,
    padded_len: usize,
    positions: Vec<usize>,
    out_skip: usize,
    out_len: usize,
}

impl Wsola {
    fn plan(mix: &[f32], sample_rate: u32, stretch: f64) -> Self {
        let rate = f64::from(sample_rate);
        let frame = (((FRAME_SECS * rate).round() as usize).max(8) + 1) & !1;
        let hop = frame / 2;
        let tol = (TOLERANCE_SECS * rate).round() as usize;
        let analysis_hop = hop as f64 / stretch;
        // Two frames of silence in front so the first real samples get full
        // overlap; `tol` more so the search never runs off the start.
        let pre_pad = 2 * frame + tol;
        let out_skip = (2.0 * frame as f64 * stretch).round() as usize;
        let out_len = (mix.len() as f64 * stretch).round() as usize;
        let frames = (out_skip + out_len).div_ceil(hop) + 2;
        let padded_len = pre_pad
            .max((frames as f64 * analysis_hop).ceil() as usize + 2 * tol + 2 * frame + hop)
            .max(pre_pad + mix.len() + frame);
        let x = padded(mix, pre_pad, padded_len);

        // Prefix sums of energy, for normalising the correlation.
        let mut energy = Vec::with_capacity(x.len() + 1);
        energy.push(0.0f64);
        let mut acc = 0.0f64;
        for &s in &x {
            acc += f64::from(s) * f64::from(s);
            energy.push(acc);
        }

        let span = 2 * tol + frame;
        let fft_len = span.next_power_of_two();
        let mut planner = FftPlanner::<f32>::new();
        let fwd = planner.plan_fft_forward(fft_len);
        let inv = planner.plan_fft_inverse(fft_len);
        let mut search = Search {
            fwd,
            inv,
            seg: vec![Complex::default(); fft_len],
            tpl: vec![Complex::default(); fft_len],
            scratch: Vec::new(),
        };
        let scratch_len = search
            .fwd
            .get_inplace_scratch_len()
            .max(search.inv.get_inplace_scratch_len());
        search.scratch = vec![Complex::default(); scratch_len];

        let mut positions = Vec::with_capacity(frames);
        let mut prev: Option<usize> = None;
        for k in 0..frames {
            let nominal = tol + (k as f64 * analysis_hop).round() as usize;
            let pos = match prev {
                Some(p) if tol > 0 => {
                    let template = &x[p + hop..p + hop + frame];
                    let lo = nominal - tol;
                    search.best_offset(&x[lo..lo + span], template, &energy[lo..], tol) + lo
                }
                _ => nominal,
            };
            positions.push(pos);
            prev = Some(pos);
        }
        Self {
            frame,
            hop,
            pre_pad,
            padded_len,
            positions,
            out_skip,
            out_len,
        }
    }

    fn apply(&self, input: &[f32]) -> Vec<f32> {
        let x = padded(input, self.pre_pad, self.padded_len);
        let window: Vec<f32> = (0..self.frame)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / self.frame as f32).cos())
            .collect();
        let total = self.positions.len() * self.hop + self.frame;
        let mut out = vec![0.0f32; total];
        let mut weight = vec![0.0f32; total];
        for (k, &pos) in self.positions.iter().enumerate() {
            let at = k * self.hop;
            let src = &x[pos..pos + self.frame];
            for (((o, w), &s), &win) in out[at..at + self.frame]
                .iter_mut()
                .zip(&mut weight[at..at + self.frame])
                .zip(src)
                .zip(&window)
            {
                *o += s * win;
                *w += win;
            }
        }
        let end = (self.out_skip + self.out_len).min(total);
        out[self.out_skip.min(end)..end]
            .iter()
            .zip(&weight[self.out_skip.min(end)..end])
            .map(|(&o, &w)| if w > 1e-3 { o / w } else { o })
            .collect()
    }
}

fn padded(input: &[f32], pre: usize, len: usize) -> Vec<f32> {
    let mut x = vec![0.0f32; len.max(pre + input.len())];
    x[pre..pre + input.len()].copy_from_slice(input);
    x
}

/// FFT cross-correlation of a template against every offset of a segment.
struct Search {
    fwd: Arc<dyn Fft<f32>>,
    inv: Arc<dyn Fft<f32>>,
    seg: Vec<Complex<f32>>,
    tpl: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Search {
    /// Offset in `0..=2 * tol` where `segment` best matches `template`, by
    /// correlation divided by the candidate's RMS so loud spots don't win just
    /// for being loud. Falls back to the nominal offset `tol` on silence.
    fn best_offset(
        &mut self,
        segment: &[f32],
        template: &[f32],
        energy: &[f64],
        tol: usize,
    ) -> usize {
        let n = template.len();
        let tpl_energy: f32 = template.iter().map(|s| s * s).sum();
        if tpl_energy < 1e-9 {
            return tol;
        }
        for (dst, src) in self
            .seg
            .iter_mut()
            .zip(segment.iter().chain(std::iter::repeat(&0.0)))
        {
            *dst = Complex::new(*src, 0.0);
        }
        for (dst, src) in self
            .tpl
            .iter_mut()
            .zip(template.iter().chain(std::iter::repeat(&0.0)))
        {
            *dst = Complex::new(*src, 0.0);
        }
        self.fwd
            .process_with_scratch(&mut self.seg, &mut self.scratch);
        self.fwd
            .process_with_scratch(&mut self.tpl, &mut self.scratch);
        for (s, t) in self.seg.iter_mut().zip(&self.tpl) {
            *s *= t.conj();
        }
        self.inv
            .process_with_scratch(&mut self.seg, &mut self.scratch);

        let mut best = tol;
        let mut best_score = f64::NEG_INFINITY;
        for d in 0..=2 * tol {
            let e = energy[d + n] - energy[d];
            let score = f64::from(self.seg[d].re) / (e + 1e-9).sqrt();
            if score > best_score {
                best_score = score;
                best = d;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, secs: f32) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        (0..n)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    /// Peak of a Hann-windowed FFT over the middle of the signal, refined by
    /// parabolic interpolation.
    fn dominant_freq(x: &[f32], rate: u32) -> f32 {
        let n = 16384.min(x.len().next_power_of_two() / 2);
        let start = (x.len() - n) / 2;
        let mut buf: Vec<Complex<f32>> = x[start..start + n]
            .iter()
            .enumerate()
            .map(|(i, &s)| {
                let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
                Complex::new(s * w, 0.0)
            })
            .collect();
        FftPlanner::new().plan_fft_forward(n).process(&mut buf);
        let mags: Vec<f32> = buf[..n / 2].iter().map(|c| c.norm()).collect();
        let k = (1..n / 2 - 1)
            .max_by(|&a, &b| mags[a].total_cmp(&mags[b]))
            .unwrap();
        let (a, b, c) = (mags[k - 1], mags[k], mags[k + 1]);
        let shift = 0.5 * (a - c) / (a - 2.0 * b + c);
        (k as f32 + shift) * rate as f32 / n as f32
    }

    fn assert_close(got: f32, want: f32, tol: f32) {
        assert!(
            (got - want).abs() <= want * tol,
            "got {got}, want {want} ± {}%",
            tol * 100.0
        );
    }

    #[test]
    fn stretch_doubles_length_keeps_pitch() {
        let rate = 44100;
        let x = sine(440.0, rate, 1.0);
        let y = time_stretch(&x, rate, 2.0);
        assert_close(y.len() as f32, 2.0 * x.len() as f32, 0.01);
        assert_close(dominant_freq(&y, rate), 440.0, 0.02);
        let z = time_stretch(&x, rate, 0.5);
        assert_close(z.len() as f32, 0.5 * x.len() as f32, 0.01);
        assert_close(dominant_freq(&z, rate), 440.0, 0.02);
    }

    #[test]
    fn pitch_up_an_octave() {
        let rate = 44100;
        let x = sine(220.0, rate, 1.0);
        let y = pitch_shift(&x, rate, 12.0);
        assert_close(y.len() as f32, x.len() as f32, 0.01);
        assert_close(dominant_freq(&y, rate), 440.0, 0.02);
        let z = pitch_shift(&x, rate, -7.0);
        assert_close(z.len() as f32, x.len() as f32, 0.01);
        assert_close(
            dominant_freq(&z, rate),
            220.0 * 2f32.powf(-7.0 / 12.0),
            0.02,
        );
    }

    #[test]
    fn neutral_settings_return_input() {
        let x = sine(440.0, 48000, 0.1);
        assert_eq!(time_stretch(&x, 48000, 1.0), x);
        assert_eq!(pitch_shift(&x, 48000, 0.0), x);
        let a = PlanarAudio {
            sample_rate: 48000,
            channels: vec![x.clone(), x.clone()],
        };
        assert_eq!(adjust(&a, 0.0, 1.0).channels, a.channels);
    }

    #[test]
    fn empty_and_short_input_do_not_panic() {
        assert!(time_stretch(&[], 44100, 2.0).is_empty());
        assert!(pitch_shift(&[], 44100, 5.0).is_empty());
        assert_eq!(time_stretch(&[0.5; 10], 44100, 2.0).len(), 20);
        assert_eq!(time_stretch(&[0.5], 44100, 0.25).len(), 0);
        assert_eq!(pitch_shift(&[0.5; 10], 44100, -24.0).len(), 10);
        let empty = PlanarAudio {
            sample_rate: 44100,
            channels: vec![],
        };
        assert!(adjust(&empty, 3.0, 1.5).channels.is_empty());
        let short = PlanarAudio {
            sample_rate: 44100,
            channels: vec![vec![0.1; 3], vec![0.2; 2]],
        };
        let out = adjust(&short, 24.0, 0.25);
        assert_eq!(out.channels[0].len(), 12);
        assert_eq!(out.channels[1].len(), 12);
    }

    #[test]
    fn adjust_keeps_channels_aligned() {
        let rate = 44100;
        let a = PlanarAudio {
            sample_rate: rate,
            channels: vec![sine(220.0, rate, 1.0), sine(330.0, rate, 1.0)],
        };
        let out = adjust(&a, 3.0, 1.2);
        assert_eq!(out.sample_rate, rate);
        assert_eq!(out.channels.len(), 2);
        assert_eq!(out.channels[0].len(), out.channels[1].len());
        assert_close(out.channels[0].len() as f32, rate as f32 / 1.2, 0.01);
        let up = 2f32.powf(3.0 / 12.0);
        assert_close(dominant_freq(&out.channels[0], rate), 220.0 * up, 0.02);
        assert_close(dominant_freq(&out.channels[1], rate), 330.0 * up, 0.02);
    }

    #[test]
    fn slice_clamps_and_fades() {
        let rate = 48000;
        let a = PlanarAudio {
            sample_rate: rate,
            channels: vec![vec![1.0; 48000], vec![-1.0; 48000]],
        };
        let fade = 240;

        let mid = slice(&a, 0.25, 0.75);
        assert_eq!(mid.channels.len(), 2);
        assert!(mid.channels.iter().all(|c| c.len() == 24000));
        let c = &mid.channels[0];
        assert_eq!(c[0], 0.0);
        assert!(c[fade / 2] > 0.4 && c[fade / 2] < 0.6);
        assert_eq!(c[fade], 1.0);
        assert_eq!(c[c.len() - 1], 0.0);
        assert_eq!(c[c.len() - 1 - fade], 1.0);
        assert_eq!(mid.channels[1][0], 0.0);

        // Edges of the sound are not faded.
        let head = slice(&a, -3.0, 0.5);
        assert_eq!(head.channels[0].len(), 24000);
        assert_eq!(head.channels[0][0], 1.0);
        assert_eq!(*head.channels[0].last().unwrap(), 0.0);
        let tail = slice(&a, 0.5, 99.0);
        assert_eq!(tail.channels[0].len(), 24000);
        assert_eq!(tail.channels[0][0], 0.0);
        assert_eq!(*tail.channels[0].last().unwrap(), 1.0);
        let whole = slice(&a, 0.0, 1.0);
        assert_eq!(whole.channels, a.channels);

        assert!(slice(&a, 0.8, 0.2).channels.iter().all(Vec::is_empty));
        // A slice shorter than two fades still fades without panicking.
        let tiny = slice(&a, 0.5, 0.5 + 10.0 / 48000.0);
        assert_eq!(tiny.channels[0].len(), 10);
        assert_eq!(tiny.channels[0][0], 0.0);
    }

    #[test]
    fn wav_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.wav");
        let a = PlanarAudio {
            sample_rate: 48000,
            channels: vec![vec![0.5, -0.5, 2.0, 0.0], vec![-0.25, 0.25, -3.0, 1.0]],
        };
        write_wav(&path, &a).unwrap();
        let mut r = hound::WavReader::open(&path).unwrap();
        let spec = r.spec();
        assert_eq!(spec.bits_per_sample, 24);
        assert_eq!(spec.sample_format, hound::SampleFormat::Int);
        assert_eq!(spec.channels, 2);
        assert_eq!(spec.sample_rate, 48000);
        assert_eq!(r.duration(), 4);
        let s: Vec<i32> = r.samples::<i32>().map(Result::unwrap).collect();
        let full = 8_388_607;
        assert_eq!(
            s,
            vec![
                (full as f32 * 0.5).round() as i32,
                (-full as f32 * 0.25).round() as i32,
                (-full as f32 * 0.5).round() as i32,
                (full as f32 * 0.25).round() as i32,
                full,
                -full,
                0,
                full,
            ]
        );
        assert!(
            write_wav(
                &path,
                &PlanarAudio {
                    sample_rate: 48000,
                    channels: vec![]
                }
            )
            .is_err()
        );
    }

    #[test]
    fn semitones_to_nearest_key() {
        assert_eq!(semitones_between(0, 7), -5);
        assert_eq!(semitones_between(0, 5), 5);
        assert_eq!(semitones_between(11, 0), 1);
        assert_eq!(semitones_between(3, 3), 0);
        assert_eq!(semitones_between(0, 6), 6);
        for from in 0..12 {
            for to in 0..12 {
                let d = semitones_between(from, to);
                assert!((-6..=6).contains(&d));
                assert_eq!((i32::from(from) + d).rem_euclid(12), i32::from(to));
            }
        }
    }

    /// Not a check, a measurement: `cargo test --release -p soundcrate_core
    /// adjust_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn adjust_timing() {
        let rate = 44100;
        let a = PlanarAudio {
            sample_rate: rate,
            channels: vec![sine(220.0, rate, 10.0), sine(331.0, rate, 10.0)],
        };
        for (semis, tempo) in [(0.0, 1.2), (5.0, 1.0), (-7.0, 0.8), (12.0, 1.5)] {
            let t = std::time::Instant::now();
            let out = adjust(&a, semis, tempo);
            println!(
                "adjust 10 s stereo {semis:+} st, tempo {tempo}: {:?} ({} frames)",
                t.elapsed(),
                out.channels[0].len()
            );
        }
    }
}
