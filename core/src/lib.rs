//! Soundcrate's engine: reads audio, measures it, keeps the library in SQLite
//! and runs the CLAP model. It knows nothing about screens.

pub mod analysis;
pub mod audio;
#[cfg(feature = "clap")]
pub mod clap;
pub mod covers;
pub mod db;
pub mod packs;
pub mod scan;
pub mod similar;
pub mod stretch;
pub mod tags;
