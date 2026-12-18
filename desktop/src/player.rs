//! Plays one sample at a time on the default output, either straight from its
//! file or from audio prepared in memory (a version in the project's key and
//! tempo, or a section).

use std::fs::File;
use std::num::NonZero;
use std::path::Path;
use std::time::{Duration, Instant};

use soundcrate_core::audio::PlanarAudio;

pub struct Player {
    /// Opened on the first play, so the app starts even with no sound device.
    device: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
    started: Option<Instant>,
    length: Option<Duration>,
    /// 0 to 1.
    volume: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            device: None,
            player: None,
            started: None,
            length: None,
            volume: 0.8,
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
        // Not measured yet: the file's own header knows.
        let length = length
            .map(Duration::from_secs_f32)
            .or_else(|| rodio::Source::total_duration(&source));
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

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.empty())
    }
}
