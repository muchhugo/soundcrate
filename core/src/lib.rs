//! Soundcrate's engine. Phase 0 holds only what the technical tests need:
//! reading any common audio file as mono samples, and the CLAP audio model.

pub mod audio;
#[cfg(feature = "clap")]
pub mod clap;
