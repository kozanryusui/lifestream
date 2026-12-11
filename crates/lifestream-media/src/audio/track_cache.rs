//! Track list loading and BGM file resolution.

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use bevy::{asset::Handle, prelude::*};
use lifestream_formats::TrackList;
use log::error;

use crate::vfs::VFS;

use super::clip::{BgmClip, BgmSourceFormat};

const TRACK_LIST_PATH: &str = "ff7/data/music/music.idx";
const OGG_MUSIC_PATH_PREFIX: &str = "ff7/data/music_ogg";
const WAV_MUSIC_PATH_PREFIX: &str = "ff7/data/music";

/// Cached music track mapping and decoded clip handles.
#[derive(Resource, Default)]
pub struct AudioTrackCache {
    track_list: Option<TrackList>,
    clip_handles: HashMap<u16, Handle<BgmClip>>,
    load_attempted: bool,
    /// Replacement music ID per requested music ID; a track without an entry
    /// plays itself.
    ///
    /// The randomizer writes it. The playback state keeps the requested ID,
    /// and the clip cache keeps the clips by the replacement ID.
    pub substitutes: HashMap<u16, u16>,
}

/// Loads `music.idx` once the VFS becomes available.
pub fn initialize_audio_track_cache(vfs: Res<VFS>, mut track_cache: ResMut<AudioTrackCache>) {
    if let Err(error) = track_cache.initialize(&vfs) {
        error!("Failed to load ff7/data/music/music.idx: {}", error);
    }
}

impl AudioTrackCache {
    /// Loads the music track list if it has not been loaded yet.
    pub fn initialize(&mut self, vfs: &VFS) -> Result<()> {
        if self.track_list.is_some() || self.load_attempted {
            return Ok(());
        }

        self.load_attempted = true;
        self.track_list = Some(vfs.get_parsed::<TrackList>(TRACK_LIST_PATH)?);
        Ok(())
    }

    /// Returns the symbolic track name for a FF7 music id.
    pub fn track_name(&self, track_id: u16) -> Option<&str> {
        self.track_list
            .as_ref()
            .and_then(|track_list| track_list.id_to_name(track_id))
    }

    /// Returns the cached decoded clip handle for a track id, if present.
    pub fn clip_handle(&self, track_id: u16) -> Option<&Handle<BgmClip>> {
        self.clip_handles.get(&track_id)
    }

    /// Stores the decoded clip handle for a track id.
    pub fn cache_clip_handle(&mut self, track_id: u16, handle: Handle<BgmClip>) {
        self.clip_handles.insert(track_id, handle);
    }

    /// Resolves the concrete VFS path for a track id.
    pub fn resolve_track_path(&self, vfs: &VFS, track_id: u16) -> Result<ResolvedTrackPath> {
        let track_name = self
            .track_name(track_id)
            .ok_or_else(|| anyhow!("music track id {} is not present in music.idx", track_id))?;

        // Prefer OGG assets when present, but fall back to the original
        // FF7 WAV assets so both content sources work through the same path.
        let ogg_path = format!("{OGG_MUSIC_PATH_PREFIX}/{track_name}.ogg");
        if vfs.file_exists(&ogg_path) {
            return Ok(ResolvedTrackPath {
                path: ogg_path,
                source_format: BgmSourceFormat::Ogg,
            });
        }

        let wav_path = format!("{WAV_MUSIC_PATH_PREFIX}/{track_name}.wav");
        if vfs.file_exists(&wav_path) {
            return Ok(ResolvedTrackPath {
                path: wav_path,
                source_format: BgmSourceFormat::Wav,
            });
        }

        Err(anyhow!(
            "music track {} ({}) is missing from both {} and {}",
            track_id,
            track_name,
            OGG_MUSIC_PATH_PREFIX,
            WAV_MUSIC_PATH_PREFIX
        ))
    }
}

/// A resolved BGM path inside the VFS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTrackPath {
    /// Concrete VFS path to the audio file.
    pub path: String,
    /// Source format of the resolved audio file.
    pub source_format: BgmSourceFormat,
}
