//! Plays one sample at a time on the default output.

use std::fs::File;
use std::path::Path;

#[derive(Default)]
pub struct Audio {
    /// Opened on the first play, so the app starts even with no sound device.
    device: Option<rodio::MixerDeviceSink>,
    player: Option<rodio::Player>,
}

impl Audio {
    /// Stops what is playing and starts `path` from the top.
    pub fn play(&mut self, path: &Path) -> Result<(), String> {
        if let Some(player) = self.player.take() {
            player.stop();
        }
        if self.device.is_none() {
            let mut device = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|e| format!("sem saída de áudio ({e})"))?;
            device.log_on_drop(false);
            self.device = Some(device);
        }
        let device = self.device.as_ref().expect("opened above");
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = rodio::Decoder::try_from(file).map_err(|e| e.to_string())?;
        let player = rodio::Player::connect_new(device.mixer());
        player.append(source);
        self.player = Some(player);
        Ok(())
    }
}
