//! Plays one sample at a time on the default output, either straight from its
//! file or from audio prepared in memory (a version in the project's key and
//! tempo, or a section).

use std::fs::File;
use std::num::NonZero;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rodio::DeviceTrait;
use rodio::cpal::traits::HostTrait;
use rodio::cpal::{self, BufferSize, ErrorKind};
use rodio::stream::{DeviceSinkBuilder, DeviceSinkError};
use soundcrate_core::audio::PlanarAudio;

/// Opens the output the system uses now, or any other that works.
///
/// rodio's own default asks the device for a fixed 50 ms buffer. Some Mac
/// outputs refuse that size (an audio interface, Bluetooth, a device another
/// app holds) and the whole open fails. Here each device first gets its own
/// default buffer, then every format it lists, before moving to the next.
fn open_output(broken: &Arc<AtomicBool>) -> Result<rodio::MixerDeviceSink, String> {
    let host = cpal::default_host();
    let default = host.default_output_device();
    let default_id = default.as_ref().and_then(|d| d.id().ok());
    let others = host
        .output_devices()
        .map(|all| {
            all.filter(|d| default_id.is_none() || d.id().ok() != default_id)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut first_error = None;
    for device in default.into_iter().chain(others) {
        match open_device(device, broken) {
            Ok(sink) => return Ok(sink),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| describe(&DeviceSinkError::NoDevice)))
}

fn open_device(
    device: cpal::Device,
    broken: &Arc<AtomicBool>,
) -> Result<rodio::MixerDeviceSink, String> {
    let flag = broken.clone();
    let on_error = move |e: cpal::Error| {
        // A missed buffer is a click, not a dead output.
        if e.kind() != ErrorKind::Xrun {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let config = device
        .default_output_config()
        .map_err(|e| describe(&DeviceSinkError::DefaultSinkConfigError(e)))?;
    let builder = DeviceSinkBuilder::default()
        .with_device(device)
        .with_supported_config(&config)
        .with_buffer_size(BufferSize::Default)
        .with_error_callback(on_error);
    builder.open_sink_or_fallback().map_err(|e| describe(&e))
}

/// The error and what the system said under it, so a report says why.
fn describe(e: &DeviceSinkError) -> String {
    match std::error::Error::source(e) {
        Some(cause) => format!("{e}: {cause}"),
        None => e.to_string(),
    }
}

pub struct Player {
    /// Opened on the first play, so the app starts even with no sound device.
    device: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    started: Option<Instant>,
    length: Option<Duration>,
    /// 0 to 1.
    volume: f32,
    /// Set by the sound system when the output stops working.
    broken: Arc<AtomicBool>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            device: None,
            player: None,
            started: None,
            length: None,
            volume: 0.8,
            broken: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Player {
    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(p) = &self.player {
            p.set_volume(self.gain());
        }
    }

    /// The slider's position as a gain: the ear hears loudness roughly on a
    /// curve, so the slider's middle should sound like the middle.
    fn gain(&self) -> f32 {
        self.volume * self.volume
    }

    /// Jumps to `fraction` (0 to 1) of the sound playing. False when the
    /// sound can't jump there.
    pub fn seek(&mut self, fraction: f32) -> bool {
        let (Some(p), Some(len)) = (&self.player, self.length) else {
            return false;
        };
        let to = len.mul_f32(fraction.clamp(0.0, 0.999));
        if p.try_seek(to).is_err() {
            return false;
        }
        p.play();
        true
    }

    fn device(&mut self) -> Result<&rodio::MixerDeviceSink, String> {
        // The output went away (unplugged headphones, another app took the
        // interface): open whatever is the default now.
        if self.broken.swap(false, Ordering::Relaxed) {
            self.player = None;
            self.device = None;
        }
        if self.device.is_none() {
            let mut device = open_output(&self.broken)?;
            device.log_on_drop(false);
            self.device = Some(device);
        }
        Ok(self.device.as_ref().expect("opened above"))
    }

    pub fn stop(&mut self) {
        if let Some(p) = self.player.take() {
            p.stop();
        }
        self.started = None;
    }

    /// Stops what is playing and starts `path` from the top.
    pub fn play_file(&mut self, path: &Path, length: Option<f32>) -> Result<(), String> {
        self.stop();
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = rodio::Decoder::try_from(file).map_err(|e| e.to_string())?;
        // The file's own header knows best. The measured length is only a
        // fallback: analysis stops reading at five minutes.
        let length = rodio::Source::total_duration(&source).or(length.map(Duration::from_secs_f32));
        let player = rodio::Player::connect_new(self.device()?.mixer());
        player.set_volume(self.gain());
        player.append(source);
        self.player = Some(player);
        self.started = Some(Instant::now());
        self.length = length;
        Ok(())
    }

    pub fn play_buffer(&mut self, audio: &PlanarAudio) -> Result<(), String> {
        self.stop();
        let channels = audio.channels.len().max(1);
        let frames = audio.channels.first().map_or(0, Vec::len);
        let mut data = Vec::with_capacity(frames * channels);
        for i in 0..frames {
            for c in &audio.channels {
                data.push(c[i]);
            }
        }
        let ch = NonZero::new(channels as u16).ok_or("no channels")?;
        let rate = NonZero::new(audio.sample_rate).ok_or("no sample rate")?;
        let source = rodio::buffer::SamplesBuffer::new(ch, rate, data);
        let player = rodio::Player::connect_new(self.device()?.mixer());
        player.set_volume(self.gain());
        player.append(source);
        self.player = Some(player);
        self.started = Some(Instant::now());
        self.length = Some(Duration::from_secs_f64(
            frames as f64 / f64::from(audio.sample_rate),
        ));
        Ok(())
    }

    /// How far through the sound playback is, 0 to 1, while it plays.
    /// How long the sound playing lasts, when known.
    pub fn length(&self) -> Option<f32> {
        self.length.map(|l| l.as_secs_f32())
    }

    pub fn progress(&self) -> Option<f32> {
        self.started?;
        let len = self.length?;
        let player = self.player.as_ref()?;
        if player.empty() {
            return None;
        }
        let p = player.get_pos().as_secs_f32() / len.as_secs_f32().max(0.001);
        (p < 1.0).then_some(p)
    }

    /// A sound is loaded and not finished, playing or paused.
    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.empty())
    }

    pub fn is_paused(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.is_paused())
    }

    /// Pauses a sound that plays, or goes on with a paused one.
    pub fn toggle_pause(&mut self) {
        if let Some(p) = &self.player {
            if p.is_paused() {
                p.play();
            } else {
                p.pause();
            }
        }
    }

    /// Jumps `secs` forward (or back, when negative) in the sound playing.
    pub fn nudge(&mut self, secs: f32) -> bool {
        let (Some(p), Some(len)) = (&self.player, self.length) else {
            return false;
        };
        let now = p.get_pos().as_secs_f32();
        let to = (now + secs).clamp(0.0, (len.as_secs_f32() - 0.05).max(0.0));
        p.try_seek(Duration::from_secs_f32(to)).is_ok()
    }
}
