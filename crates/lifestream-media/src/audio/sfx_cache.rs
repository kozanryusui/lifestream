//! Sound effect atlas loading and clip caching.
//!
//! The [`SoundEffectCache`] resource loads `audio.fmt` once during init and
//! keeps the raw `audio.dat` bytes in memory. Individual sound clips are
//! built on demand via [`resolve`](SoundEffectCache::resolve) and cached as
//! Bevy asset handles.
//!
//! [`SoundEffectCache::substitutes`] replaces sounds by other sounds of the
//! atlas. The callers keep the requested sound ID; the cache builds the clip
//! and reports the stream behaviour of the replacement.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use anyhow::Result;
use bevy::{asset::Handle, prelude::*};
use lifestream_formats::{Parsable, SoundAtlas};
use log::{debug, error};

use crate::vfs::VFS;

use super::sfx_clip::SfxClip;

const AUDIO_FMT_PATH: &str = "ff7/data/sound/audio.fmt";
const AUDIO_DAT_PATH: &str = "ff7/data/sound/audio.dat";

/// Largest atlas data length in bytes that a non-looping channel sound loads into its channel buffer.
const STREAMED_LENGTH: u32 = 0x20000;

/// Resource that provides lazy access to all 750 FF7 sound effects.
///
/// The atlas metadata from `audio.fmt` and the raw audio data from
/// `audio.dat` are loaded once at init. Individual WAV clips are built and
/// cached on first access via [`resolve`](Self::resolve).
#[derive(Resource, Default)]
pub struct SoundEffectCache {
    /// Sound atlas metadata for all 750 entries.
    atlas: Option<SoundAtlas>,
    /// Raw audio.dat bytes kept in memory for on-demand WAV construction.
    dat_bytes: Option<Arc<Vec<u8>>>,
    /// Cached clip handles keyed by 1-based sound ID.
    clip_handles: HashMap<u16, Handle<SfxClip>>,
    /// Set after the first init attempt to avoid retrying on failure.
    load_attempted: bool,
    /// Replacement sound ID per requested 1-based sound ID; a sound without
    /// an entry plays itself.
    ///
    /// The randomizer writes it. A replacement must have the same
    /// [`SoundKind`] as the requested sound, so that the loop and stream
    /// behaviour that the scripts expect stays the same.
    pub substitutes: HashMap<u16, u16>,
}

/// Playback behaviour of a sound that its replacement must keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundKind {
    /// Plays its loop until a stop.
    Repeating,
    /// Plays once through the streaming buffer of channel 1; see
    /// [`SoundEffectCache::streams`].
    Streamed,
    /// Plays once on the addressed channel.
    Short,
}

/// Loads `audio.fmt` and `audio.dat` once the VFS becomes available.
pub fn initialize_sound_effect_cache(vfs: Res<VFS>, mut cache: ResMut<SoundEffectCache>) {
    if let Err(e) = cache.initialize(&vfs) {
        error!("Failed to load sound effect data: {}", e);
    }
}

impl SoundEffectCache {
    /// Loads the atlas and raw data from the VFS.
    pub fn initialize(&mut self, vfs: &VFS) -> Result<()> {
        if self.atlas.is_some() || self.load_attempted {
            return Ok(());
        }

        self.load_attempted = true;

        let fmt_data = vfs.get(AUDIO_FMT_PATH)?;
        let atlas = SoundAtlas::from_bytes(&fmt_data)?;
        debug!("loaded sound atlas: {} populated entries", atlas.len());

        let dat_bytes = vfs.get(AUDIO_DAT_PATH)?;
        debug!("loaded audio.dat: {} bytes", dat_bytes.len());

        self.atlas = Some(atlas);
        self.dat_bytes = Some(Arc::new(dat_bytes));
        Ok(())
    }

    /// Reports whether a sound plays through the streaming buffer of channel 1.
    ///
    /// A sound without the loop flag and with more than [`STREAMED_LENGTH`]
    /// atlas data bytes streams. A channel request for such a sound ends the
    /// playback of channel 1 and plays there, whatever channel it addresses.
    /// Unknown sounds report false. The report is for the sound of
    /// [`Self::substitutes`] for the ID.
    pub fn streams(&self, id: u16) -> bool {
        let id = self.substitutes.get(&id).copied().unwrap_or(id);
        self.atlas
            .as_ref()
            .and_then(|atlas| atlas.get(id))
            .is_some_and(|entry| !entry.loops && entry.data_length > STREAMED_LENGTH)
    }

    /// Returns the [`SoundKind`] of every sound with audio data, in sound ID
    /// order, or an empty list while the atlas is not loaded.
    pub fn sound_kinds(&self) -> Vec<(u16, SoundKind)> {
        let Some(atlas) = &self.atlas else {
            return Vec::new();
        };
        atlas
            .entries()
            .filter(|(_, entry)| entry.data_length > 0)
            .map(|(id, entry)| {
                let kind = if entry.loops {
                    SoundKind::Repeating
                } else if entry.data_length > STREAMED_LENGTH {
                    SoundKind::Streamed
                } else {
                    SoundKind::Short
                };
                (id, kind)
            })
            .collect()
    }

    /// Returns true if the atlas has been loaded.
    pub fn is_loaded(&self) -> bool {
        self.atlas.is_some()
    }

    /// Resolves a 1-based sound ID to a cached [`SfxClip`] handle.
    ///
    /// The clip holds the sound of [`Self::substitutes`] for the ID.
    /// On first access, constructs a WAV blob from `audio.dat`, wraps it in
    /// an [`SfxClip`] with the entry's loop metadata, and caches the handle.
    /// Subsequent calls return the cached handle directly.
    pub fn resolve(&mut self, id: u16, clips: &mut Assets<SfxClip>) -> Option<Handle<SfxClip>> {
        let id = self.substitutes.get(&id).copied().unwrap_or(id);
        // Return cached handle if available.
        if let Some(handle) = self.clip_handles.get(&id) {
            return Some(handle.clone());
        }

        let atlas = self.atlas.as_ref()?;
        let dat_bytes = self.dat_bytes.as_ref()?;
        let entry = atlas.get(id)?;

        if entry.data_length == 0 {
            return None;
        }

        // Build WAV from the atlas entry and audio.dat.
        let mut cursor = Cursor::new(dat_bytes.as_ref());
        let wav_bytes = match atlas.read_wav(id, &mut cursor) {
            Ok(bytes) => bytes,
            Err(e) => {
                error!("Failed to build WAV for sound {}: {}", id, e);
                return None;
            }
        };

        // Convert the entry's PCM-byte loop points to sample frames.
        // The original data stores loop positions in decoded PCM bytes.
        // PCM bytes per frame = channels * 2 (16-bit samples).
        let bytes_per_frame = u32::from(entry.channels) * 2;
        let (loop_start, loop_end) = if entry.loops && bytes_per_frame > 0 {
            let start = u64::from(entry.loop_start / bytes_per_frame);
            let end = if entry.loop_end > 0 {
                Some(u64::from(entry.loop_end / bytes_per_frame))
            } else {
                None
            };
            (Some(start), end)
        } else {
            (None, None)
        };

        let clip = match SfxClip::from_wav_bytes(Arc::from(wav_bytes), loop_start, loop_end) {
            Ok(clip) => clip,
            Err(e) => {
                error!("Failed to create SfxClip for sound {}: {}", id, e);
                return None;
            }
        };

        debug!(
            "created SfxClip for sound {}: {}Hz {}ch, loop={:?}..{:?}",
            id, clip.sample_rate, clip.channel_count, loop_start, loop_end
        );

        let handle = clips.add(clip);
        self.clip_handles.insert(id, handle.clone());
        Some(handle)
    }
}
