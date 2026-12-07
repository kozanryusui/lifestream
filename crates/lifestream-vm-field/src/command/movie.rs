//! Movie-domain commands.

use lifestream_types::MovieId;

/// A movie command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MovieCommand {
    /// Play the selected movie and report completion through the movie signal.
    PlayMovie {
        /// Movie that the latest `PMVIE` selected.
        movie: MovieId,
        /// Whether the movie camera packets drive the field camera.
        camera: bool,
    },
    /// Stop the active movie, looped or one-shot, and report completion
    /// through the movie signal.
    ///
    /// The host reports completion also when no movie plays, so a script that
    /// waits for the movie signal always resumes.
    StopMovie,
    /// Enable or disable the script-level movie-skip flag.
    ///
    /// `MvLck` and `RsGlb` emit this command so a movie backend can gate movie
    /// playback and frame reads.
    SetMovieSkip { enabled: bool },
}
