//! Audio and movie decoding and playback for Lifestream scenes.
//!
//! The crate owns music, sound effect and movie audio playback, and the
//! movie stream decoder and YUV material. Scene crates request playback
//! through messages; this crate has no field, world, battle or menu rules.

pub mod audio;
pub mod movie;

use lifestream_app::{preferences, state, vfs};
