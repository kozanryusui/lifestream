//! Checks that the sound effect atlas writes `audio.fmt` and `audio.dat` back byte for byte.

use super::report::CheckOutcome;

use anyhow::{ensure, Result};
use lifestream_formats::{Parsable, SoundAtlas};
use lifestream_vfs::{VFSPath, VFS};

/// Path of the audio data that belongs to `audio.fmt`.
const AUDIO_DAT: &str = "ff7/data/sound/audio.dat";

/// Recognizes `audio.fmt`.
pub(super) fn matches_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("audio.fmt")
}

/// Parses `audio.fmt`, rebuilds both files from the parsed sounds, and compares them with the stock files.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    let result = (|| -> Result<()> {
        let fmt = vfs.get(path)?;
        let dat = vfs.get(VFSPath::from(AUDIO_DAT))?;
        let atlas = SoundAtlas::from_bytes(&fmt)?;
        let (rebuilt_fmt, rebuilt_dat) = SoundAtlas::write(&atlas.sources(&dat)?)?;
        ensure!(
            rebuilt_fmt == fmt,
            "audio.fmt does not write back byte for byte"
        );
        ensure!(
            rebuilt_dat == dat,
            "audio.dat does not write back byte for byte"
        );
        Ok(())
    })();
    match result {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}
