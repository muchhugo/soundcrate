//! Describes a sound for browsing and filtering: loop or one shot, tempo, key,
//! root note, loudness, peak, brightness and envelope times.
//!
//! Everything is estimated from the samples alone. Spectral work runs at a fixed
//! internal rate ([`RATE`]); loudness, peak and envelope times use the original
//! samples. No input (empty, silent, NaN, a few samples) makes it panic.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};

use crate::audio::{MonoAudio, resample};

/// Internal rate for the spectral features. Keeps every sound on the same
/// frequency grid, and halves the work for 44.1/48 kHz files.
const RATE: u32 = 22_050;
const LUFS_FLOOR: f32 = -70.0;
/// Peak of digital silence. A finite floor keeps the value valid in JSON.
const DB_FLOOR: f32 = -120.0;

const ONSET_WIN: usize = 1024;
const ONSET_HOP: usize = 256;
const CHROMA_WIN: usize = 4096;
const CHROMA_HOP: usize = 2048;

const BPM_MIN: f32 = 70.0;
const BPM_MAX: f32 = 180.0;
/// Onset-curve autocorrelation at the beat needed to call it a beat.
const MIN_PERIODICITY: f32 = 0.25;
const KEY_MIN_CONFIDENCE: f32 = 0.3;

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Krumhansl-Kessler key profiles, tonic first.
const MAJOR_PROFILE: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR_PROFILE: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Pitch class of the tonic, 0 = C .. 11 = B.
    pub tonic: u8,
    pub minor: bool,
    /// 0..1: how tonal the sound is times how clearly this key beats the others.
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub duration_secs: f32,
    /// Loop or one shot, judged from the sound.
    pub is_loop: bool,
    /// How sure the sound is a loop: above [`LOOP_THRESHOLD`] it is one.
    /// What the name says can add to it later.
    #[serde(default)]
    pub loop_score: f32,
    /// Only for loops with a clear beat, folded into 70..180.
    pub bpm: Option<f32>,
    /// Only when the sound is tonal enough.
    pub key: Option<Key>,
    /// MIDI note of a clearly pitched one shot; None for drums, noise and loops.
    pub root_note: Option<u8>,
    /// Integrated loudness (ITU-R BS.1770 K-weighting, absolute and relative gates).
    pub loudness_lufs: f32,
    /// Sample peak in dBFS.
    pub peak_db: f32,
    /// Mean spectral centroid over the non-silent frames.
    pub brightness_hz: f32,
    /// From the first crossing of -40 dB re peak to the peak (the first point
    /// within 1 dB of the maximum).
    pub attack_ms: f32,
    /// From that peak until the envelope stays below -40 dB re peak.
    pub tail_ms: f32,
}

/// Analyzes one decoded sound.
pub fn analyze(audio: &MonoAudio) -> Analysis {
    let sr = audio.sample_rate;
    let x: Vec<f32> = audio
        .samples
        .iter()
        .map(|&s| if s.is_finite() { s } else { 0.0 })
        .collect();
    let duration_secs = if sr > 0 {
        (x.len() as f64 / f64::from(sr)) as f32
    } else {
        0.0
    };
    let peak = x.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    let mut out = Analysis {
        duration_secs,
        is_loop: false,
        loop_score: 0.0,
        bpm: None,
        key: None,
        root_note: None,
        loudness_lufs: LUFS_FLOOR,
        peak_db: amp_to_db(peak),
        brightness_hz: 0.0,
        attack_ms: 0.0,
        tail_ms: 0.0,
    };
    if sr == 0 || peak <= 1e-6 {
        return out;
    }

    out.loudness_lufs = integrated_loudness(&x, sr);
    (out.attack_ms, out.tail_ms) = envelope_times(&x, sr, peak);
    if duration_secs < 0.01 {
        return out;
    }

    let y = if sr == RATE {
        x
    } else {
        match resample(&x, sr, RATE) {
            Ok(y) => y,
            Err(_) => return out,
        }
    };
    if y.is_empty() {
        return out;
    }

    let mut planner = FftPlanner::<f32>::new();
    let onset_spec = stft(&y, ONSET_WIN, ONSET_HOP, &mut planner);
    out.brightness_hz = mean_centroid(&onset_spec);
    let fps = RATE as f32 / ONSET_HOP as f32;
    let rhythm = rhythm(&spectral_flux(&onset_spec), fps);
    out.loop_score = loop_score(&y, duration_secs, &rhythm);
    out.is_loop = out.loop_score > LOOP_THRESHOLD;
    if out.is_loop {
        out.bpm = rhythm.bpm.map(|b| snap_to_bars(b, duration_secs));
    }

    let chroma_spec = stft(&y, CHROMA_WIN, CHROMA_HOP, &mut planner);
    out.key = estimate_key(&chroma_spec);
    if !out.is_loop {
        out.root_note = root_note(&y, &mut planner);
    }
    out
}

/// Min and max sample in each of `buckets` equal slices, for drawing a waveform.
/// Empty input gives zeros; with more buckets than samples, slices share samples.
pub fn waveform_peaks(samples: &[f32], buckets: usize) -> Vec<(f32, f32)> {
    if samples.is_empty() {
        return vec![(0.0, 0.0); buckets];
    }
    let n = samples.len() as u128;
    let b = buckets as u128;
    (0..buckets)
        .map(|i| {
            let start = (i as u128 * n / b) as usize;
            let end = (((i as u128 + 1) * n / b) as usize)
                .max(start + 1)
                .min(samples.len());
            let start = start.min(end - 1);
            let (lo, hi) = samples[start..end]
                .iter()
                .filter(|s| s.is_finite())
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &s| {
                    (lo.min(s), hi.max(s))
                });
            if lo.is_finite() { (lo, hi) } else { (0.0, 0.0) }
        })
        .collect()
}

/// "F# min", "C maj". Uses sharps.
pub fn key_name(key: &Key) -> String {
    let mode = if key.minor { "min" } else { "maj" };
    format!("{} {mode}", NOTE_NAMES[usize::from(key.tonic % 12)])
}

/// "A1" for 33, "C4" for 60.
pub fn note_name(midi: u8) -> String {
    let octave = i32::from(midi / 12) - 1;
    format!("{}{octave}", NOTE_NAMES[usize::from(midi % 12)])
}

fn amp_to_db(amp: f32) -> f32 {
    if amp > 1e-6 {
        (20.0 * amp.log10()).max(DB_FLOOR)
    } else {
        DB_FLOOR
    }
}

// ---------------------------------------------------------------------------
// Loudness and envelope (original rate)

#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

/// BS.1770 K-weighting for any rate, derived the way libebur128 does it, so the
/// coefficients match the standard's 48 kHz table exactly.
fn k_weighting(sr: f64) -> [Biquad; 2] {
    let f0 = 1681.974450955533;
    let g = 3.999843853973347;
    let q = 0.7071752369554196;
    let k = (std::f64::consts::PI * f0 / sr).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    let f0 = 38.13547087602444;
    let q = 0.5003270373238773;
    let k = (std::f64::consts::PI * f0 / sr).tan();
    let a0 = 1.0 + k / q + k * k;
    let highpass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    [shelf, highpass]
}

/// Integrated loudness. A sound shorter than one 400 ms block is measured as a
/// single block, so short one shots still get a usable value.
fn integrated_loudness(x: &[f32], sr: u32) -> f32 {
    if x.is_empty() || sr == 0 {
        return LUFS_FLOOR;
    }
    // Both stages in one pass: the CPU overlaps their dependency chains.
    let [f, g] = k_weighting(f64::from(sr));
    let mut fs = [0.0f64; 4];
    let mut gs = [0.0f64; 4];
    let mut prefix = Vec::with_capacity(x.len() + 1);
    prefix.push(0.0f64);
    let mut acc = 0.0;
    for &s in x {
        let x0 = f64::from(s);
        let y0 = f.b[0] * x0 + f.b[1] * fs[0] + f.b[2] * fs[1] - f.a[0] * fs[2] - f.a[1] * fs[3];
        fs = [x0, fs[0], y0, fs[2]];
        let z0 = g.b[0] * y0 + g.b[1] * gs[0] + g.b[2] * gs[1] - g.a[0] * gs[2] - g.a[1] * gs[3];
        gs = [y0, gs[0], z0, gs[2]];
        acc += z0 * z0;
        prefix.push(acc);
    }
    let len = x.len();

    let block = ((0.4 * f64::from(sr)) as usize).max(1);
    let step = ((0.1 * f64::from(sr)) as usize).max(1);
    let powers: Vec<f64> = if len <= block {
        vec![prefix[len] / len as f64]
    } else {
        (0..=(len - block) / step)
            .map(|i| (prefix[i * step + block] - prefix[i * step]) / block as f64)
            .collect()
    };
    let lufs = |p: f64| -0.691 + 10.0 * p.log10();
    let gated_mean = |threshold: f64| {
        let kept: Vec<f64> = powers
            .iter()
            .copied()
            .filter(|&p| p > 0.0 && lufs(p) > threshold)
            .collect();
        (!kept.is_empty()).then(|| kept.iter().sum::<f64>() / kept.len() as f64)
    };
    let Some(abs_mean) = gated_mean(f64::from(LUFS_FLOOR)) else {
        return LUFS_FLOOR;
    };
    let relative = lufs(abs_mean) - 10.0;
    let mean = gated_mean(relative).unwrap_or(abs_mean);
    (lufs(mean) as f32).max(LUFS_FLOOR)
}

/// Attack and tail in ms, using the rectified signal as the envelope. The peak
/// is where the sound first comes within 1 dB of its maximum, so a sustained
/// sound does not report the attack at whichever later crest happens to be the
/// highest.
fn envelope_times(x: &[f32], sr: u32, peak: f32) -> (f32, f32) {
    let threshold = peak * 0.01;
    let Some(peak_idx) = x.iter().position(|s| s.abs() >= peak * 0.891) else {
        return (0.0, 0.0);
    };
    let first = x.iter().position(|s| s.abs() >= threshold).unwrap_or(0);
    let last = x.iter().rposition(|s| s.abs() >= threshold).unwrap_or(0);
    let ms = |n: usize| (n as f64 * 1000.0 / f64::from(sr)) as f32;
    (
        ms(peak_idx.saturating_sub(first)),
        ms(last.saturating_sub(peak_idx)),
    )
}

// ---------------------------------------------------------------------------
// Spectra (analysis rate)

struct Spectrogram {
    win: usize,
    bins: usize,
    frames: usize,
    /// Magnitudes scaled so a full-scale sine reads about 1.0.
    mags: Vec<f32>,
}

impl Spectrogram {
    fn frame(&self, i: usize) -> &[f32] {
        &self.mags[i * self.bins..(i + 1) * self.bins]
    }

    fn bin_hz(&self) -> f32 {
        RATE as f32 / self.win as f32
    }
}

fn stft(y: &[f32], win: usize, hop: usize, planner: &mut FftPlanner<f32>) -> Spectrogram {
    let fft = planner.plan_fft_forward(win);
    let window: Vec<f32> = (0..win)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / win as f32).cos())
        .collect();
    let norm = 2.0 / window.iter().sum::<f32>();
    // Only whole frames: a zero-padded last frame of a sound cut mid-note
    // would read as a broadband onset.
    let frames = if y.len() <= win {
        1
    } else {
        1 + (y.len() - win) / hop
    };
    let bins = win / 2 + 1;
    let mut mags = Vec::with_capacity(frames * bins);
    let mut buf = vec![Complex::new(0.0f32, 0.0); win];
    let mut scratch = vec![Complex::new(0.0f32, 0.0); fft.get_inplace_scratch_len()];
    for f in 0..frames {
        let start = f * hop;
        for (i, c) in buf.iter_mut().enumerate() {
            let s = y.get(start + i).copied().unwrap_or(0.0);
            *c = Complex::new(s * window[i], 0.0);
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        mags.extend(buf[..bins].iter().map(|c| c.norm() * norm));
    }
    Spectrogram {
        win,
        bins,
        frames,
        mags,
    }
}

fn mean_centroid(spec: &Spectrogram) -> f32 {
    let energies: Vec<f32> = (0..spec.frames)
        .map(|i| spec.frame(i).iter().map(|m| m * m).sum())
        .collect();
    let max_e = energies.iter().copied().fold(0.0f32, f32::max);
    if max_e <= 1e-12 {
        return 0.0;
    }
    let df = spec.bin_hz();
    let (mut sum, mut count) = (0.0f64, 0usize);
    for (i, &e) in energies.iter().enumerate() {
        if e < max_e * 1e-5 {
            continue;
        }
        let frame = spec.frame(i);
        let total: f32 = frame.iter().sum();
        if total > 0.0 {
            let weighted: f32 = frame
                .iter()
                .enumerate()
                .map(|(k, m)| k as f32 * df * m)
                .sum();
            sum += f64::from(weighted / total);
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f64) as f32
    }
}

/// Onset strength: positive change of log magnitude, summed over bins.
fn spectral_flux(spec: &Spectrogram) -> Vec<f32> {
    let mut prev = vec![0.0f32; spec.bins];
    (0..spec.frames)
        .map(|i| {
            let mut flux = 0.0;
            for (p, &m) in prev.iter_mut().zip(spec.frame(i)) {
                let cur = (1.0 + 1000.0 * m).ln();
                flux += (cur - *p).max(0.0);
                *p = cur;
            }
            flux
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Rhythm, loop or one shot

struct Rhythm {
    onsets: usize,
    /// Autocorrelation of the onset curve at the beat period, 0..1.
    periodicity: f32,
    bpm: Option<f32>,
}

fn rhythm(flux: &[f32], fps: f32) -> Rhythm {
    let n = flux.len();
    // Removing the local mean leaves the onsets and drops steady noise.
    let half = 8;
    let mut prefix = vec![0.0f64; n + 1];
    for (i, &f) in flux.iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(f);
    }
    let o: Vec<f64> = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(n);
            let mean = (prefix[hi] - prefix[lo]) / (hi - lo) as f64;
            (f64::from(flux[i]) - mean).max(0.0)
        })
        .collect();
    let onsets = count_onsets(&o);
    let none = Rhythm {
        onsets,
        periodicity: 0.0,
        bpm: None,
    };

    let lag_of = |bpm: f32| f64::from(60.0 * fps / bpm);
    let longest = lag_of(BPM_MIN);
    let max_lag = (n * 3 / 4).min(n.saturating_sub(1));
    if (max_lag as f64) < longest + 2.0 {
        return none;
    }
    let acf: Vec<f64> = (0..=max_lag)
        .map(|l| o[..n - l].iter().zip(&o[l..]).map(|(a, b)| a * b).sum())
        .collect();
    if acf[0] <= 0.0 {
        return none;
    }
    // Unbiased, so later beats are not penalized for having fewer pairs.
    let unbiased: Vec<f64> = acf
        .iter()
        .enumerate()
        .map(|(l, v)| v / (n - l) as f64)
        .collect();
    let at = |lag: f64| interp(&unbiased, lag);

    let best_between = |lo: f32, hi: f32| {
        let mut best = (lag_of(lo), f64::NEG_INFINITY);
        let steps = ((hi - lo) / 0.05).round() as usize;
        for s in 0..=steps {
            let lag = lag_of(lo + s as f32 * 0.05);
            let score = at(lag);
            if score > best.1 {
                best = (lag, score);
            }
        }
        best
    };
    let mut best = best_between(BPM_MIN, BPM_MAX);
    // An even pulse fits both T and 2T. When the faster one fits nearly as well,
    // every beat is there, so take it (170 rather than 85 for drum and bass).
    let slow_bpm = (60.0 * f64::from(fps) / best.0) as f32;
    if 2.0 * slow_bpm <= BPM_MAX * 1.01 {
        let fast = best_between(
            (2.0 * slow_bpm * 0.985).max(BPM_MIN),
            (2.0 * slow_bpm * 1.015).min(BPM_MAX),
        );
        if fast.1 >= 0.9 * best.1 {
            best = fast;
        }
    }

    // Every multiple of the period that fits sharpens the estimate.
    let reach = (n / 2).min(max_lag) as f64;
    let (coarse, _) = best;
    let mut refined = (coarse, f64::NEG_INFINITY);
    let mut lag = coarse * 0.98;
    while lag <= coarse * 1.02 {
        let multiples = (reach / lag).floor().max(1.0) as usize;
        let score = (1..=multiples).map(|k| at(k as f64 * lag)).sum::<f64>() / multiples as f64;
        if score > refined.1 {
            refined = (lag, score);
        }
        lag += 0.005;
    }
    let period = refined.0;
    let lo = period.floor() as usize;
    let periodicity =
        (acf.get(lo).copied().unwrap_or(0.0)).max(acf.get(lo + 1).copied().unwrap_or(0.0)) / acf[0];
    let periodicity = periodicity as f32;
    let bpm = (60.0 * f64::from(fps) / period) as f32;
    Rhythm {
        onsets,
        periodicity,
        bpm: (periodicity >= MIN_PERIODICITY).then_some(bpm.clamp(BPM_MIN, BPM_MAX)),
    }
}

fn interp(v: &[f64], x: f64) -> f64 {
    if x < 0.0 {
        return 0.0;
    }
    let i = x.floor() as usize;
    let f = x - i as f64;
    match (v.get(i), v.get(i + 1)) {
        (Some(a), Some(b)) => a * (1.0 - f) + b * f,
        (Some(a), None) => *a,
        _ => 0.0,
    }
}

fn count_onsets(o: &[f64]) -> usize {
    let max = o.iter().copied().fold(0.0f64, f64::max);
    if max <= 0.0 {
        return 0;
    }
    let threshold = 0.1 * max;
    let min_gap = 4;
    let mut last: Option<usize> = None;
    let mut count = 0;
    for i in 0..o.len() {
        let lo = i.saturating_sub(2);
        let hi = (i + 3).min(o.len());
        let is_peak = o[i] >= threshold && o[lo..hi].iter().all(|&v| v <= o[i]);
        if is_peak && last.is_none_or(|l| i >= l + min_gap) {
            count += 1;
            last = Some(i);
        }
    }
    count
}

/// Scores the evidence for a loop: a regular beat, sound still going at the end,
/// energy spread over the whole file, and length.
/// A sound whose [`Analysis::loop_score`] is above this is a loop.
pub const LOOP_THRESHOLD: f32 = 1.0;

/// Scores how much a sound behaves like a loop: cut at a bar line, with a
/// steady beat, energy all the way through and a length of whole bars.
/// Melodic one shots and drum fills have a beat too, but they ring out at the
/// end and their length doesn't fit whole bars.
fn loop_score(y: &[f32], duration: f32, rhythm: &Rhythm) -> f32 {
    if duration < 1.2 {
        return -5.0;
    }
    let peak = y.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    if peak <= 0.0 {
        return -5.0;
    }
    let mut score = 0.0f32;

    let end_peak = y[y.len() * 9 / 10..]
        .iter()
        .fold(0.0f32, |m, &s| m.max(s.abs()));
    // A loop is cut at a bar line, often mid-sound; a one shot fades out,
    // and one that rings down to silence almost never loops.
    score += if end_peak >= 0.03 * peak {
        1.0
    } else if end_peak >= 0.01 * peak {
        -0.5
    } else {
        -1.0
    };

    if rhythm.onsets >= 3 && rhythm.periodicity >= MIN_PERIODICITY {
        score += 2.0;
    } else if rhythm.onsets <= 1 {
        score -= 1.5;
    } else {
        score -= 1.0;
    }

    let total: f64 = y.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    if total > 0.0 {
        let mut acc = 0.0;
        let t90 = y
            .iter()
            .position(|&s| {
                acc += f64::from(s) * f64::from(s);
                acc >= 0.9 * total
            })
            .unwrap_or(y.len());
        let spread = t90 as f32 / y.len() as f32;
        if spread > 0.6 {
            score += 1.0;
        } else if spread < 0.3 {
            score -= 1.0;
        }
    }

    if duration > 6.0 {
        score += 0.5;
    } else if duration < 2.0 {
        score -= 0.5;
    }

    // Loops are whole bars long. Only a measured tempo can say so here; the
    // tempo in the name is weighed when the result is saved.
    if let Some(bpm) = rhythm.bpm {
        score += if fits_bars(duration, bpm) { 1.0 } else { -1.0 };
    }
    score
}

/// True when `duration` is a whole number of bars (1, 2, 4, 8 or 16 bars of
/// 4/4) at `bpm`, or at half or double it, since a measured tempo can be
/// off by an octave.
pub fn fits_bars(duration: f32, bpm: f32) -> bool {
    if duration <= 0.0 || bpm <= 0.0 {
        return false;
    }
    [bpm, bpm / 2.0, bpm * 2.0].iter().any(|&t| {
        let beats = duration * t / 60.0;
        [4.0f32, 8.0, 16.0, 32.0, 64.0]
            .iter()
            .any(|&b| (beats - b).abs() / b < 0.025)
    })
}

/// Loops are usually whole bars long: when the length fits a whole number of
/// bars at the measured tempo, the length gives the tempo more precisely.
fn snap_to_bars(bpm: f32, duration: f32) -> f32 {
    let beats = duration * bpm / 60.0;
    let bars = (beats / 4.0).round();
    let snapped = if bars >= 1.0 && (beats - bars * 4.0).abs() / (bars * 4.0) < 0.02 {
        bars * 4.0 * 60.0 / duration
    } else {
        bpm
    };
    let snapped = if (BPM_MIN..=BPM_MAX).contains(&snapped) {
        snapped
    } else {
        bpm
    };
    (snapped * 10.0).round() / 10.0
}

// ---------------------------------------------------------------------------
// Key

fn estimate_key(spec: &Spectrogram) -> Option<Key> {
    let df = spec.bin_hz();
    let lo = ((60.0 / df).ceil() as usize).max(1);
    let hi = ((5000.0 / df).floor() as usize).min(spec.bins.saturating_sub(2));
    if hi <= lo + 2 {
        return None;
    }
    let band_energy = |i: usize| -> f32 { spec.frame(i)[lo..=hi].iter().map(|m| m * m).sum() };
    let energies: Vec<f32> = (0..spec.frames).map(band_energy).collect();
    let max_e = energies.iter().copied().fold(0.0f32, f32::max);
    if max_e <= 1e-12 {
        return None;
    }

    let mut chroma = [0.0f64; 12];
    let (mut flat_sum, mut weight) = (0.0f64, 0.0f64);
    for (i, &e) in energies.iter().enumerate() {
        if e < max_e * 1e-4 {
            continue;
        }
        let frame = spec.frame(i);
        let band = &frame[lo..=hi];
        let max_p = band.iter().fold(0.0f32, |m, &v| m.max(v * v));
        let eps = f64::from(max_p) * 1e-10 + 1e-20;
        let (mut log_sum, mut lin_sum) = (0.0f64, 0.0f64);
        for &m in band {
            let p = f64::from(m * m) + eps;
            log_sum += p.ln();
            lin_sum += p;
        }
        let count = band.len() as f64;
        let flatness = (log_sum / count).exp() / (lin_sum / count);
        flat_sum += flatness * f64::from(e);
        weight += f64::from(e);

        // Peaks only, so a partial counts once and not across its window lobe.
        let floor = 0.03 * max_p.sqrt();
        for k in lo..=hi {
            let (a, b, c) = (frame[k - 1], frame[k], frame[k + 1]);
            if b < floor || b <= a || b < c {
                continue;
            }
            // Interpolating in log magnitude also undoes the window's scalloping,
            // so equal notes weigh the same wherever they fall between bins.
            let (la, lb, lc) = (a.max(1e-12).ln(), b.ln(), c.max(1e-12).ln());
            let denom = la - 2.0 * lb + lc;
            let shift = if denom < 0.0 {
                (0.5 * (la - lc) / denom).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            let amp = (lb - 0.25 * (la - lc) * shift).exp();
            let hz = (k as f32 + shift) * df;
            let midi = 69.0 + 12.0 * (hz / 440.0).log2();
            let pc = (midi.round() as i32).rem_euclid(12) as usize;
            chroma[pc] += f64::from(amp);
        }
    }
    if weight <= 0.0 {
        return None;
    }
    // White noise has a flatness of about 0.56; pure tones are near 0.
    let tonality = (1.0 - 2.0 * flat_sum / weight).clamp(0.0, 1.0);

    let mut scores: Vec<(f64, u8, bool)> = Vec::with_capacity(24);
    for tonic in 0..12u8 {
        for (profile, minor) in [(&MAJOR_PROFILE, false), (&MINOR_PROFILE, true)] {
            let rotated: [f64; 12] =
                std::array::from_fn(|pc| profile[(pc + 12 - usize::from(tonic)) % 12]);
            scores.push((pearson(&chroma, &rotated)?, tonic, minor));
        }
    }
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best, tonic, minor) = scores[0];
    let margin = best - scores[1].0;
    let confidence = (tonality * best.clamp(0.0, 1.0) * (margin / 0.1).clamp(0.0, 1.0)) as f32;
    (confidence >= KEY_MIN_CONFIDENCE).then_some(Key {
        tonic,
        minor,
        confidence,
    })
}

fn pearson(a: &[f64; 12], b: &[f64; 12]) -> Option<f64> {
    let ma = a.iter().sum::<f64>() / 12.0;
    let mb = b.iter().sum::<f64>() / 12.0;
    let (mut cov, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        cov += (x - ma) * (y - mb);
        va += (x - ma) * (x - ma);
        vb += (y - mb) * (y - mb);
    }
    let denom = (va * vb).sqrt();
    (denom > 1e-12).then(|| cov / denom)
}

// ---------------------------------------------------------------------------
// Root note

const PITCH_MIN_HZ: f32 = 27.5;
const PITCH_MAX_HZ: f32 = 2100.0;
const YIN_WIN: usize = 2048;
const YIN_THRESHOLD: f64 = 0.15;
const MAX_PITCH_FRAMES: usize = 16;

/// YIN on the sustained part (after the attack click), median over the frames
/// that are clearly periodic.
fn root_note(y: &[f32], planner: &mut FftPlanner<f32>) -> Option<u8> {
    let n = y.len();
    let (peak_idx, peak) = y.iter().enumerate().fold((0, 0.0f32), |(bi, bv), (i, &s)| {
        if s.abs() > bv { (i, s.abs()) } else { (bi, bv) }
    });
    if peak <= 0.0 {
        return None;
    }
    let rate = RATE as usize;
    let tau_min = (RATE as f32 / PITCH_MAX_HZ).floor() as usize;
    let tau_max_full = (RATE as f32 / PITCH_MIN_HZ).ceil() as usize;

    let start = (peak_idx + rate / 50).min(n);
    let sounding_end = y
        .iter()
        .rposition(|s| s.abs() >= 0.03 * peak)
        .map_or(0, |i| i + 1);
    let end = sounding_end.min(start + rate * 3 / 2);
    let full = YIN_WIN + tau_max_full;

    let (w, tau_max, starts) = if end.saturating_sub(start) >= full {
        let span = end - start - full;
        let count = (span / (rate / 40) + 1).min(MAX_PITCH_FRAMES);
        let starts: Vec<usize> = (0..count)
            .map(|i| start + if count > 1 { i * span / (count - 1) } else { 0 })
            .collect();
        (YIN_WIN, tau_max_full, starts)
    } else {
        // A short sound gets one frame over what is left of the file.
        let avail = n - start;
        if avail >= full {
            (YIN_WIN, tau_max_full, vec![start])
        } else {
            let tau_max = (avail / 3).min(tau_max_full);
            if tau_max < tau_min * 4 {
                return None;
            }
            (avail - tau_max, tau_max, vec![start])
        }
    };

    let min_power = f64::from(peak * 0.01).powi(2);
    let mut valid = 0usize;
    let mut first_valid = None;
    let mut notes: Vec<f32> = Vec::new();
    for s in starts {
        let frame = &y[s..s + w + tau_max];
        let power = frame[..w]
            .iter()
            .map(|&v| f64::from(v) * f64::from(v))
            .sum::<f64>()
            / w as f64;
        if power < min_power {
            continue;
        }
        valid += 1;
        first_valid.get_or_insert(s);
        if let Some(hz) = yin(frame, w, tau_min, tau_max, planner) {
            notes.push(69.0 + 12.0 * (hz / 440.0).log2());
        }
    }
    if notes.is_empty() || notes.len() * 2 < valid {
        return None;
    }
    notes.sort_by(f32::total_cmp);
    let median = notes[notes.len() / 2];
    let agreeing = notes.iter().filter(|m| (*m - median).abs() <= 0.5).count();
    if agreeing * 5 < notes.len() * 3 {
        return None;
    }
    let hz = 440.0 * 2f32.powf((median - 69.0) / 12.0);
    if !has_low_partials(&y[first_valid?..], hz, planner) {
        return None;
    }
    let midi = median.round();
    (0.0..=127.0).contains(&midi).then_some(midi as u8)
}

/// A chord is periodic too, at the common period of its notes: C4-E4-G4 repeats
/// at C2. A single pitched note has real energy at its first or second harmonic;
/// a chord's virtual fundamental has none.
fn has_low_partials(y: &[f32], f0: f32, planner: &mut FftPlanner<f32>) -> bool {
    const N: usize = 8192;
    let len = y.len().min(N);
    if len == 0 {
        return false;
    }
    let fft = planner.plan_fft_forward(N);
    let mut buf: Vec<Complex<f32>> = (0..N)
        .map(|i| {
            let v = if i < len {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len as f32).cos();
                y[i] * w
            } else {
                0.0
            };
            Complex::new(v, 0.0)
        })
        .collect();
    fft.process(&mut buf);
    let df = RATE as f32 / N as f32;
    let mags: Vec<f32> = buf[..N / 2].iter().map(|c| c.norm()).collect();
    let low = (20.0 / df) as usize;
    let strongest = mags[low.min(mags.len())..]
        .iter()
        .fold(0.0f32, |m, &v| m.max(v));
    if strongest <= 0.0 {
        return false;
    }
    let around = |hz: f32| {
        let reach = (hz * 0.03 / df).max(2.0);
        let lo = ((hz / df - reach).floor().max(0.0)) as usize;
        let hi = ((hz / df + reach).ceil() as usize).min(mags.len() - 1);
        if lo > hi {
            return 0.0;
        }
        mags[lo..=hi].iter().fold(0.0f32, |m, &v| m.max(v))
    };
    around(f0).max(around(2.0 * f0)) >= 0.25 * strongest
}

/// YIN pitch of `frame` (length >= w + tau_max), or None when it is not periodic.
fn yin(
    frame: &[f32],
    w: usize,
    tau_min: usize,
    tau_max: usize,
    planner: &mut FftPlanner<f32>,
) -> Option<f32> {
    // The lag products come from one FFT cross-correlation instead of
    // w * tau_max multiplies; that matters for the long windows 808s need.
    let m = (w + tau_max).next_power_of_two();
    let fwd = planner.plan_fft_forward(m);
    let inv = planner.plan_fft_inverse(m);
    let mut a = vec![Complex::new(0.0f32, 0.0); m];
    let mut b = vec![Complex::new(0.0f32, 0.0); m];
    for (i, &v) in frame[..w].iter().enumerate() {
        a[i].re = v;
    }
    for (i, &v) in frame[..w + tau_max].iter().enumerate() {
        b[i].re = v;
    }
    fwd.process(&mut a);
    fwd.process(&mut b);
    for (av, bv) in a.iter_mut().zip(&b) {
        *av = av.conj() * bv;
    }
    inv.process(&mut a);

    let mut prefix = vec![0.0f64; w + tau_max + 1];
    for (i, &v) in frame[..w + tau_max].iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(v) * f64::from(v);
    }
    let e0 = prefix[w];
    let mut cmnd = vec![1.0f64; tau_max + 1];
    let mut running = 0.0f64;
    for tau in 1..=tau_max {
        let r = f64::from(a[tau].re) / m as f64;
        let e_tau = prefix[tau + w] - prefix[tau];
        let d = (e0 + e_tau - 2.0 * r).max(0.0);
        running += d;
        cmnd[tau] = if running > 0.0 {
            d * tau as f64 / running
        } else {
            1.0
        };
    }

    let first_dip = (tau_min..=tau_max).find(|&t| cmnd[t] < YIN_THRESHOLD);
    let mut tau = match first_dip {
        Some(t) => t,
        None => {
            let t = (tau_min..=tau_max).min_by(|&p, &q| cmnd[p].total_cmp(&cmnd[q]))?;
            if cmnd[t] > 0.2 {
                return None;
            }
            t
        }
    };
    while tau < tau_max && cmnd[tau + 1] < cmnd[tau] {
        tau += 1;
    }
    let mut refined = tau as f64;
    if tau > tau_min && tau < tau_max {
        let (p, c, q) = (cmnd[tau - 1], cmnd[tau], cmnd[tau + 1]);
        let denom = p - 2.0 * c + q;
        if denom > 0.0 {
            refined += (0.5 * (p - q) / denom).clamp(-0.5, 0.5);
        }
    }
    (refined > 0.0).then(|| (f64::from(RATE) / refined) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SR: u32 = 44_100;

    fn mono(samples: Vec<f32>) -> MonoAudio {
        MonoAudio {
            sample_rate: SR,
            channels: 1,
            samples,
        }
    }

    fn secs(n: f32) -> usize {
        (n * SR as f32) as usize
    }

    /// Deterministic white noise in -1..1.
    fn noise(len: usize, seed: u64) -> Vec<f32> {
        let mut state = seed.max(1);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 11) as f32 / (1u64 << 53) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn chord(freqs: &[f32], seconds: f32) -> Vec<f32> {
        let len = secs(seconds);
        let fade = secs(0.01) as f32;
        (0..len)
            .map(|i| {
                let t = i as f32 / SR as f32;
                let edge = (i as f32 / fade).min((len - i) as f32 / fade).min(1.0);
                let sum: f32 = freqs.iter().map(|f| (TAU * f * t).sin()).sum();
                0.25 * edge * sum
            })
            .collect()
    }

    fn click_track(bpm: f32, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0f32; secs(seconds)];
        let burst = noise(secs(0.02), 7);
        let period = 60.0 / bpm;
        let mut beat = 0;
        loop {
            let at = secs(beat as f32 * period);
            if at >= out.len() {
                break;
            }
            for (j, &v) in burst.iter().enumerate() {
                if let Some(s) = out.get_mut(at + j) {
                    *s += 0.8 * v * (-(j as f32) / SR as f32 * 250.0).exp();
                }
            }
            beat += 1;
        }
        out
    }

    #[test]
    fn decaying_low_sine_is_a_pitched_one_shot() {
        let x: Vec<f32> = (0..secs(1.5))
            .map(|i| {
                let t = i as f32 / SR as f32;
                0.8 * (-4.0 * t).exp() * (TAU * 55.0 * t).sin()
            })
            .collect();
        let a = analyze(&mono(x));
        assert!(!a.is_loop, "{a:?}");
        assert_eq!(a.root_note, Some(33), "{a:?}");
        assert_eq!(a.bpm, None);
        assert!((a.duration_secs - 1.5).abs() < 1e-3);
    }

    #[test]
    fn distorted_808_finds_its_root() {
        // E1 = 41.2 Hz, saturated like an 808, with a short pitch drop at the start.
        let x: Vec<f32> = {
            let mut phase = 0.0f32;
            (0..secs(2.0))
                .map(|i| {
                    let t = i as f32 / SR as f32;
                    let hz = 41.2 + 80.0 * (-t * 40.0).exp();
                    phase += TAU * hz / SR as f32;
                    0.9 * (-1.5 * t).exp() * (3.0 * phase.sin()).tanh()
                })
                .collect()
        };
        let a = analyze(&mono(x));
        assert!(!a.is_loop, "{a:?}");
        assert_eq!(a.root_note, Some(28), "{a:?}");
    }

    #[test]
    fn noise_burst_is_an_unpitched_one_shot() {
        let x: Vec<f32> = noise(secs(0.08), 3)
            .into_iter()
            .enumerate()
            .map(|(i, v)| 0.9 * v * (-(i as f32) / SR as f32 * 60.0).exp())
            .collect();
        let a = analyze(&mono(x));
        assert!(!a.is_loop);
        assert_eq!(a.root_note, None, "{a:?}");
        assert_eq!(a.key, None, "{a:?}");
        assert!(a.tail_ms < 80.0, "{a:?}");
        assert!(a.attack_ms < 5.0, "{a:?}");
        assert!(a.brightness_hz > 3000.0, "{a:?}");
        assert!(a.loudness_lufs > -30.0, "{a:?}");
    }

    #[test]
    fn click_track_is_a_loop_at_120() {
        let a = analyze(&mono(click_track(120.0, 8.0)));
        assert!(a.is_loop, "{a:?}");
        let bpm = a.bpm.expect("tempo");
        assert!((bpm - 120.0).abs() <= 2.0, "{a:?}");
        assert_eq!(a.key, None);
        assert_eq!(a.root_note, None);
    }

    #[test]
    fn click_track_at_95_without_whole_bars() {
        // 7.3 s is not a whole number of bars, so this checks the measurement
        // itself rather than the bar snap.
        let a = analyze(&mono(click_track(95.0, 7.3)));
        assert!(a.is_loop, "{a:?}");
        let bpm = a.bpm.expect("tempo");
        assert!((bpm - 95.0).abs() <= 2.0, "{a:?}");
    }

    #[test]
    fn even_pulse_prefers_every_beat() {
        let fast = analyze(&mono(click_track(170.0, 4.0)));
        assert!((fast.bpm.expect("tempo") - 170.0).abs() <= 2.0, "{fast:?}");
        let slow = analyze(&mono(click_track(80.0, 6.0)));
        assert!((slow.bpm.expect("tempo") - 80.0).abs() <= 2.0, "{slow:?}");
    }

    /// Plucked notes on a grid that then ring out, like a melodic one shot
    /// or a drum fill that ends on a crash.
    fn phrase(bpm: f32, notes: &[f32], step_beats: f32, seconds: f32, decay: f32) -> Vec<f32> {
        let mut out = vec![0.0f32; secs(seconds)];
        let step = 60.0 / bpm * step_beats;
        for (n, &hz) in notes.iter().enumerate() {
            let at = secs(n as f32 * step);
            for (j, s) in out.iter_mut().enumerate().skip(at) {
                let t = (j - at) as f32 / SR as f32;
                let tone = if hz > 0.0 {
                    (TAU * hz * t).sin()
                } else {
                    // Noise hit, for drums.
                    ((j as u32).wrapping_mul(2_654_435_761) >> 16) as f32 / 32_768.0 - 1.0
                };
                *s += 0.3 * (-decay * t).exp() * tone;
            }
        }
        out
    }

    #[test]
    fn melodic_one_shot_with_a_beat_is_not_a_loop() {
        // Four eighth notes at 140 BPM, then the last one rings out. 2.6 s is
        // no whole number of bars at 140.
        let x = phrase(140.0, &[261.63, 311.13, 392.0, 466.16], 0.5, 2.6, 6.0);
        let a = analyze(&mono(x));
        assert!(!a.is_loop, "{a:?}");
    }

    #[test]
    fn drum_fill_into_a_crash_is_not_a_loop() {
        // Sixteenth-note hits for one beat, then a long noisy tail.
        let mut x = phrase(140.0, &[0.0, 0.0, 0.0, 0.0], 0.25, 2.5, 30.0);
        let crash = phrase(140.0, &[0.0], 1.0, 2.5 - 60.0 / 140.0, 2.2);
        let at = secs(60.0 / 140.0);
        for (j, v) in crash.into_iter().enumerate() {
            if let Some(s) = x.get_mut(at + j) {
                *s += v;
            }
        }
        let a = analyze(&mono(x));
        assert!(!a.is_loop, "{a:?}");
    }

    #[test]
    fn whole_bars_fit() {
        assert!(fits_bars(60.0 / 140.0 * 8.0, 140.0));
        assert!(fits_bars(60.0 / 140.0 * 8.0, 70.0));
        assert!(fits_bars(2.0, 120.0));
        assert!(!fits_bars(2.6, 140.0));
        assert!(!fits_bars(1.3, 120.0));
    }

    #[test]
    fn steady_tones_have_no_tempo() {
        let pad = analyze(&mono(chord(&[220.0, 261.63, 329.63], 4.0)));
        assert!(!pad.is_loop, "{pad:?}");
        assert_eq!(pad.bpm, None);
        // A chord has a key but no single root note.
        assert_eq!(pad.root_note, None, "{pad:?}");
        assert!(pad.attack_ms < 50.0, "{pad:?}");
        let drone = analyze(&mono(chord(&[220.0, 261.63, 329.63], 8.0)));
        assert_eq!(drone.bpm, None, "{drone:?}");
    }

    #[test]
    fn c_major_triad() {
        let a = analyze(&mono(chord(&[261.63, 329.63, 392.0], 4.0)));
        let key = a.key.clone().expect("key");
        assert_eq!(key_name(&key), "C maj", "{a:?}");
        assert!(key.confidence > 0.0 && key.confidence <= 1.0);
    }

    #[test]
    fn a_minor_triad() {
        let a = analyze(&mono(chord(&[220.0, 261.63, 329.63], 4.0)));
        let key = a.key.clone().expect("key");
        assert_eq!(key_name(&key), "A min", "{a:?}");
    }

    #[test]
    fn single_sine_has_no_key() {
        let a = analyze(&mono(chord(&[440.0], 3.0)));
        assert_eq!(a.key, None, "{a:?}");
    }

    #[test]
    fn full_scale_sine_loudness_and_peak() {
        let x: Vec<f32> = (0..secs(2.0))
            .map(|i| (TAU * 1000.0 * i as f32 / SR as f32).sin())
            .collect();
        let a = analyze(&mono(x));
        assert!((a.loudness_lufs + 3.0).abs() < 1.0, "{a:?}");
        assert!(a.peak_db.abs() < 0.01, "{a:?}");
        assert!((a.brightness_hz - 1000.0).abs() < 100.0, "{a:?}");
        // 1 kHz sits between B5 (988 Hz) and C6 (1047 Hz), nearer B5.
        assert_eq!(a.root_note, Some(83), "{a:?}");
    }

    #[test]
    fn other_sample_rates_work() {
        let sr = 48_000;
        let x: Vec<f32> = (0..sr as usize * 2)
            .map(|i| (TAU * 1000.0 * i as f32 / sr as f32).sin())
            .collect();
        let a = analyze(&MonoAudio {
            sample_rate: sr,
            channels: 2,
            samples: x,
        });
        assert!((a.loudness_lufs + 3.0).abs() < 0.2, "{a:?}");
        assert!((a.brightness_hz - 1000.0).abs() < 100.0, "{a:?}");
    }

    #[test]
    fn odd_input_does_not_panic() {
        for samples in [
            vec![],
            vec![0.0; 1000],
            vec![f32::NAN; 500],
            vec![f32::INFINITY, -1.0, 0.5],
            vec![0.3; 5],
            noise(200, 9),
        ] {
            let a = analyze(&mono(samples));
            assert!(a.loudness_lufs >= LUFS_FLOOR);
            assert!(a.peak_db.is_finite());
            assert!(!a.is_loop);
        }
        let silent = analyze(&mono(vec![0.0; 44_100]));
        assert_eq!(silent.loudness_lufs, -70.0);
        assert_eq!(silent.peak_db, DB_FLOOR);
        assert_eq!(silent.key, None);
        let no_rate = analyze(&MonoAudio {
            sample_rate: 0,
            channels: 1,
            samples: vec![0.5; 100],
        });
        assert_eq!(no_rate.duration_secs, 0.0);
    }

    #[test]
    fn analysis_round_trips_through_json() {
        let a = analyze(&mono(chord(&[220.0, 261.63, 329.63], 2.0)));
        let json = serde_json::to_string(&a).unwrap();
        let back: Analysis = serde_json::from_str(&json).unwrap();
        assert_eq!(a, back);
    }

    #[test]
    fn waveform_peaks_shapes_and_bounds() {
        let x: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.05).sin() * 0.7).collect();
        let peaks = waveform_peaks(&x, 37);
        assert_eq!(peaks.len(), 37);
        for &(lo, hi) in &peaks {
            assert!(lo <= hi);
            assert!((-0.7..=0.7).contains(&lo) && (-0.7..=0.7).contains(&hi));
        }
        assert!(peaks.iter().any(|p| p.1 > 0.69));

        assert_eq!(waveform_peaks(&[], 4), vec![(0.0, 0.0); 4]);
        assert!(waveform_peaks(&x, 0).is_empty());
        let many = waveform_peaks(&[0.5, -0.5, 0.25], 10);
        assert_eq!(many.len(), 10);
        assert!(many.iter().all(|&(lo, hi)| lo == hi));
        let with_nan = waveform_peaks(&[f32::NAN, 0.2, f32::NAN, f32::NAN], 2);
        assert_eq!(with_nan, vec![(0.2, 0.2), (0.0, 0.0)]);
    }

    #[test]
    fn names() {
        assert_eq!(note_name(33), "A1");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(0), "C-1");
        assert_eq!(note_name(127), "G9");
        let key = Key {
            tonic: 6,
            minor: true,
            confidence: 0.8,
        };
        assert_eq!(key_name(&key), "F# min");
        let key = Key {
            tonic: 0,
            minor: false,
            confidence: 0.8,
        };
        assert_eq!(key_name(&key), "C maj");
    }

    /// `cargo test --release -p soundcrate_core analysis::tests::timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timing() {
        let len = secs(30.0);
        let clicks = click_track(124.0, 30.0);
        let pad = chord(&[220.0, 261.63, 329.63], 30.0);
        let x: Vec<f32> = (0..len).map(|i| 0.5 * clicks[i] + 0.5 * pad[i]).collect();
        let audio = mono(x);
        let shot = mono(chord(&[55.0], 4.0));
        analyze(&audio);
        let runs = 5;
        let t = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(analyze(&audio));
        }
        let loop_ms = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        let t = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(analyze(&shot));
        }
        let shot_ms = t.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        println!("30 s loop: {loop_ms:.1} ms, 4 s one shot: {shot_ms:.1} ms");
        println!("{:?}", analyze(&audio));
    }
}
