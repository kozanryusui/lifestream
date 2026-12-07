//! Movie decoding front end for scene movie runtimes.
//!
//! This module hides container and codec details from movie playback systems.
//! The current implementation opens WebM/Matroska files carrying an `.avi`
//! extension, identifies movie streams, and exposes timing metadata used by the
//! runtime. VP8 frame decode and pixel conversion live here so the runtime
//! receives Bevy-ready frame bytes without depending on codec types.

mod vp8;
mod webm;

pub use vp8::{MovieVideoFrame, MovieYuv420Dimensions, MovieYuv420Planes};
pub use webm::{MovieDecoder, MovieStreamMetadata, MovieVideoStream};
