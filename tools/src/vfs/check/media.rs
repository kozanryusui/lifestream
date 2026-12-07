//! Checks that music tracks and movies have the properties their players need.
//!
//! Only the OGG tracks of `music_ogg/`, the WAV tracks of `music/`, and the
//! movies of `movies/` and `lang-en/movies/` are checked; other files with
//! these extensions are skipped.

use super::report::CheckOutcome;

use anyhow::Result;
use lifestream_formats::media::{MovieInfo, OggVorbisInfo, WavInfo};
use lifestream_vfs::{VFSPath, VFS};

/// Recognizes the media extensions.
pub(super) fn matches_extension(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "ogg" | "wav" | "avi"
    )
}

/// Reads and validates a music track or movie.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let name = path.as_str();
    let result = (|| -> Result<bool> {
        if name.starts_with("ff7/data/music_ogg/") {
            let info = OggVorbisInfo::from_bytes(&vfs.get(path)?)?;
            info.track_loop()?;
        } else if name.starts_with("ff7/data/music/") {
            WavInfo::from_bytes(&vfs.get(path)?)?.validate()?;
        } else if name.starts_with("ff7/data/movies/")
            || name.starts_with("ff7/data/lang-en/movies/")
        {
            MovieInfo::from_bytes(&vfs.get(path)?)?.validate()?;
        } else {
            return Ok(false);
        }
        Ok(true)
    })();
    match result {
        Ok(true) => CheckOutcome::Passed,
        Ok(false) => CheckOutcome::Skipped,
        Err(error) => CheckOutcome::Failed(error),
    }
}
