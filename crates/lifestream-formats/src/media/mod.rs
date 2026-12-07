//! Reads the properties of the standard media files: Ogg Vorbis and WAVE music tracks and Matroska movies.
//!
//! The game plays these files with general decoders, so the files are their
//! own source. The readers return the properties that the players depend
//! on, for validation; they do not decode audio or video.

pub mod matroska;
pub mod ogg;
pub mod wav;

pub use matroska::{MovieInfo, MovieTrack};
pub use ogg::{OggVorbisInfo, TrackLoop};
pub use wav::WavInfo;
