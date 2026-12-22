//! Reads audio files (WAV, AIFF, FLAC, MP3, OGG, M4A/AAC, ALAC) with symphonia and
//! hands them back as mono f32 samples, resampled when asked.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

// Keep background work bounded even when a file is opened without a duration limit.
const MAX_DECODED_SAMPLES: usize = 64 * 1024 * 1024;
const MAX_PACKET_SAMPLES: usize = 8 * 1024 * 1024;
const MAX_PACKETS_WITHOUT_FRAMES: usize = 4096;
const MAX_SAMPLE_RATE: u32 = 768_000;

/// A decoded sound, mixed down to one channel.
#[derive(Debug, Clone)]
pub struct MonoAudio {
    pub sample_rate: u32,
    /// Channels in the file before the mix-down.
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl MonoAudio {
    pub fn duration_secs(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.sample_rate)
    }
}

/// A decoded sound with its channels kept apart.
#[derive(Debug, Clone)]
pub struct PlanarAudio {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

/// Decodes the whole file. `max_secs` stops early, which keeps a long loop from
/// being read entirely when only its start is needed.
pub fn decode_mono(path: &Path, max_secs: Option<f64>) -> Result<MonoAudio> {
    let mut samples: Vec<f32> = Vec::new();
    let (sample_rate, channels) = decode_with(path, max_secs, false, |inter, channels| {
        if channels <= 1 {
            samples.extend_from_slice(inter);
        } else {
            let scale = 1.0 / channels as f32;
            samples.extend(
                inter
                    .chunks_exact(channels)
                    .map(|frame| frame.iter().sum::<f32>() * scale),
            );
        }
    })?;
    if let Some(l) = frame_limit(max_secs, sample_rate) {
        samples.truncate(l);
    }
    Ok(MonoAudio {
        sample_rate,
        channels,
        samples,
    })
}

/// Decodes the whole file, one buffer per channel, all the same length.
pub fn decode_planar(path: &Path) -> Result<PlanarAudio> {
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let (sample_rate, _) = decode_with(path, None, true, |inter, channels| {
        let channels = channels.max(1);
        if planar.len() < channels {
            let len = planar.first().map_or(0, Vec::len);
            planar.resize(channels, vec![0.0; len]);
        }
        for frame in inter.chunks_exact(channels) {
            for (dst, &s) in planar.iter_mut().zip(frame) {
                dst.push(s);
            }
        }
        // A channel the stream stopped sending stays aligned with silence.
        let len = planar[..channels].iter().map(Vec::len).max().unwrap_or(0);
        for ch in &mut planar[channels..] {
            ch.resize(len, 0.0);
        }
    })?;
    Ok(PlanarAudio {
        sample_rate,
        channels: planar,
    })
}

fn frame_limit(max_secs: Option<f64>, sample_rate: u32) -> Option<usize> {
    max_secs.map(|s| (s * f64::from(sample_rate)).ceil() as usize)
}

/// The file's length in seconds as its header states it, without decoding.
/// None when the format doesn't say.
pub fn header_duration(path: &Path) -> Option<f64> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let frames = track.codec_params.n_frames?;
    let rate = track.codec_params.sample_rate.filter(|&r| r > 0)?;
    Some(frames as f64 / f64::from(rate))
}

/// Runs symphonia over the file and hands each decoded packet to `sink` as
/// interleaved samples with its channel count. Returns the sample rate and the
/// last channel count seen.
fn decode_with(
    path: &Path,
    max_secs: Option<f64>,
    keep_channels: bool,
    mut sink: impl FnMut(&[f32], usize),
) -> Result<(u32, usize)> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .with_context(|| format!("unsupported or damaged file: {}", path.display()))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("no audio track in {}", path.display()))?;
    let track_id = track.id;
    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| anyhow!("unknown sample rate in {}", path.display()))?;
    ensure!(
        (1..=MAX_SAMPLE_RATE).contains(&sample_rate),
        "unsupported sample rate"
    );
    ensure!(
        max_secs.is_none_or(|s| s.is_finite() && s >= 0.0),
        "invalid decode duration"
    );
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .with_context(|| format!("no decoder for {}", path.display()))?;

    let limit = frame_limit(max_secs, sample_rate);
    let mut channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(0);
    let mut frames = 0usize;
    let mut buffered_channels = 1;
    let mut without_frames = 0;
    let mut buf: Option<SampleBuffer<f32>> = None;

    loop {
        if limit.is_some_and(|l| frames >= l) {
            break;
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        without_frames += 1;
        ensure!(
            without_frames <= MAX_PACKETS_WITHOUT_FRAMES,
            "audio did not yield samples"
        );
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A damaged packet is skipped, as players do.
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(e).with_context(|| format!("decoding {}", path.display())),
        };
        let spec = *decoded.spec();
        channels = spec.channels.count();
        ensure!(
            channels > 0 && spec.rate == sample_rate,
            "unsupported audio format change"
        );
        let needed = decoded
            .capacity()
            .checked_mul(channels)
            .filter(|&n| n <= MAX_PACKET_SAMPLES)
            .ok_or_else(|| anyhow!("decoded audio packet is too large"))?;
        let sb = match &mut buf {
            Some(b) if b.capacity() >= needed => b,
            _ => buf.insert(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)),
        };
        sb.copy_interleaved_ref(decoded);
        // A damaged float file can hold NaN or infinity. Left in, it breaks
        // resampling and the AI model further on, so it plays as silence.
        for x in sb.samples_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        let inter = sb.samples();
        if inter.is_empty() {
            continue;
        }
        without_frames = 0;
        let available = inter.len() / channels;
        let accepted = limit.map_or(available, |l| available.min(l - frames));
        let total = frames + accepted;
        if keep_channels {
            buffered_channels = buffered_channels.max(channels);
        }
        ensure!(
            total <= MAX_DECODED_SAMPLES / buffered_channels,
            "decoded audio exceeds the memory limit"
        );
        frames = total;
        sink(&inter[..accepted * channels], channels);
    }
    if channels == 0 || (frames == 0 && limit != Some(0)) {
        bail!("no audio samples in {}", path.display());
    }
    Ok((sample_rate, channels))
}

/// Converts mono samples to another rate (band-limited FFT resampler).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Result<Vec<f32>> {
    ensure!(
        (1..=MAX_SAMPLE_RATE).contains(&from) && (1..=MAX_SAMPLE_RATE).contains(&to),
        "unsupported resampling rate"
    );
    if from == to || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    const CHUNK: usize = 1024;
    let expected = (samples.len() as f64 * f64::from(to) / f64::from(from)).round() as usize;
    ensure!(
        expected <= MAX_DECODED_SAMPLES,
        "resampled audio exceeds the memory limit"
    );
    let mut rs = FftFixedIn::<f32>::new(from as usize, to as usize, CHUNK, 2, 1)
        .context("creating resampler")?;
    let delay = rs.output_delay();
    let mut out = Vec::with_capacity(expected + delay + CHUNK);
    let mut pos = 0;
    while pos + CHUNK <= samples.len() {
        let res = rs.process(&[&samples[pos..pos + CHUNK]], None)?;
        out.extend_from_slice(&res[0]);
        pos += CHUNK;
    }
    // The tail and the resampler's delay are flushed with silence.
    let mut tail = samples[pos..].to_vec();
    tail.resize(CHUNK, 0.0);
    let res = rs.process(&[&tail], None)?;
    out.extend_from_slice(&res[0]);
    while out.len() < expected + delay {
        let res = rs.process(&[&[0.0f32; CHUNK][..]], None)?;
        out.extend_from_slice(&res[0]);
    }
    Ok(out[delay..delay + expected].to_vec())
}

/// Decodes and resamples in one step.
pub fn load_mono_at(path: &Path, rate: u32, max_secs: Option<f64>) -> Result<MonoAudio> {
    let a = decode_mono(path, max_secs)?;
    let samples = resample(&a.samples, a.sample_rate, rate)?;
    Ok(MonoAudio {
        sample_rate: rate,
        channels: a.channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, rate: u32, channels: u16, frames: &[Vec<f32>]) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for f in frames {
            for s in f {
                w.write_sample((s * 32767.0) as i16).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    #[test]
    fn stereo_is_mixed_to_mono() {
        let dir = std::env::temp_dir().join(format!("sc-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("st.wav");
        let frames: Vec<Vec<f32>> = (0..4410).map(|_| vec![0.5, -0.5]).collect();
        write_wav(&p, 44100, 2, &frames);
        let a = decode_mono(&p, None).unwrap();
        assert_eq!(a.channels, 2);
        assert_eq!(a.sample_rate, 44100);
        assert_eq!(a.samples.len(), 4410);
        assert!(a.samples.iter().all(|s| s.abs() < 1e-3));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resample_keeps_length_and_pitch() {
        let from = 44100;
        let to = 48000;
        let n = from as usize; // one second of 1 kHz
        let sine: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / from as f32).sin())
            .collect();
        let out = resample(&sine, from, to).unwrap();
        assert_eq!(out.len(), to as usize);
        // Count rising zero crossings in the middle: about 1000 a second.
        let mid = &out[4800..43200];
        let crossings = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let per_sec = crossings as f64 / (mid.len() as f64 / to as f64);
        assert!((per_sec - 1000.0).abs() < 5.0, "got {per_sec}");
    }

    #[test]
    fn resample_rejects_an_invalid_rate() {
        assert!(resample(&[0.5], 0, 48_000).is_err());
    }

    #[test]
    fn planar_keeps_channels_apart() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("st.wav");
        let frames: Vec<Vec<f32>> = (0..4410).map(|_| vec![0.5, -0.25]).collect();
        write_wav(&p, 44100, 2, &frames);
        let a = decode_planar(&p).unwrap();
        assert_eq!(a.sample_rate, 44100);
        assert_eq!(a.channels.len(), 2);
        assert!(a.channels.iter().all(|c| c.len() == 4410));
        assert!(a.channels[0].iter().all(|s| (s - 0.5).abs() < 1e-3));
        assert!(a.channels[1].iter().all(|s| (s + 0.25).abs() < 1e-3));
    }

    #[test]
    fn max_secs_stops_early() {
        let dir = std::env::temp_dir().join(format!("sc-audio-max-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("long.wav");
        let frames: Vec<Vec<f32>> = (0..48000 * 3).map(|_| vec![0.1]).collect();
        write_wav(&p, 48000, 1, &frames);
        let a = decode_mono(&p, Some(1.0)).unwrap();
        assert_eq!(a.samples.len(), 48000);
        assert_eq!(decode_mono(&p, Some(0.123)).unwrap().samples.len(), 5904);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn damaged_float_samples_become_silence() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("broken.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for i in 0..44100 {
            let s = match i % 1000 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                _ => 0.25,
            };
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        // Before, resampling this file to 48 kHz panicked inside rubato.
        let a = load_mono_at(&p, 48_000, None).unwrap();
        assert!(!a.samples.is_empty());
        assert!(a.samples.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn the_header_knows_the_whole_length() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("long.wav");
        let frames: Vec<Vec<f32>> = (0..8000 * 3).map(|_| vec![0.1]).collect();
        write_wav(&p, 8000, 1, &frames);
        // Decoding stops at one second; the header still says three.
        let cut = decode_mono(&p, Some(1.0)).unwrap();
        assert_eq!(cut.samples.len(), 8000);
        assert_eq!(header_duration(&p), Some(3.0));
    }
}
