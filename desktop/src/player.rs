//! Plays one sample at a time on the default output, either straight from its
//! file or from audio prepared in memory (a version in the project's key and
//! tempo, or a section).

use std::fs::File;
use std::num::NonZero;
use std::path::Path;
use std::time::{Duration, Instant};

use soundcrate_core::audio::PlanarAudio;

#[derive(Default)]
pub struct Player {
    /// Opened on the first play, so the app starts even with no sound device.
    device: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    started: Option<Instant>,
    length: Option<Duration>,
}

impl Player {
    fn device(&mut self) -> Result<&rodio::MixerDeviceSink, String> {
        if self.device.is_none() {
            let mut device =
                rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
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
        let player = rodio::Player::connect_new(self.device()?.mixer());
        player.append(source);
        self.player = Some(player);
        self.started = Some(Instant::now());
        self.length = length.map(Duration::from_secs_f32);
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
        player.append(source);
        self.player = Some(player);
        self.started = Some(Instant::now());
        self.length = Some(Duration::from_secs_f64(
            frames as f64 / f64::from(audio.sample_rate),
        ));
        Ok(())
    }

    /// How far through the sound playback is, 0 to 1, while it plays.
    pub fn progress(&self) -> Option<f32> {
        let (start, len) = (self.started?, self.length?);
        if self.player.as_ref().is_some_and(|p| p.empty()) {
            return None;
        }
        let p = start.elapsed().as_secs_f32() / len.as_secs_f32().max(0.001);
        (p < 1.0).then_some(p)
    }

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.empty())
    }
}
