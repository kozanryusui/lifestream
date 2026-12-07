//! Audio-related FF7 data formats.
//!
//! - [`adpcm::AdpcmFormat`] — the Microsoft ADPCM format of a sound effect.
//! - [`TrackList`] — maps numeric music IDs to track names (`music.idx`).
//! - [`SoundAtlas`] — sound effect metadata and WAV construction
//!   (`audio.fmt` + `audio.dat`), and the writer of both files.

pub mod adpcm;
mod sound_atlas;
mod tracklist;

pub use sound_atlas::{SoundAtlas, SoundEntry, SoundLoop, SoundSource, SOUND_SLOTS};
pub use tracklist::TrackList;
