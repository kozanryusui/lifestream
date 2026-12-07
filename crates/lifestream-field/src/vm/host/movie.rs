//! Applies the movie commands of field scripts.
//!
//! The movie identifier resolves through the movie catalog; playback,
//! composition and completion stay with the field movie runtime. An identifier
//! without a catalog entry completes the waiting script at once. Stop requests
//! go to the movie runtime, which reports completion after the stop.

use crate::movie::{FieldMoviePlayMessage, FieldMovieStopMessage};
use crate::simulation::FieldSimulation;

use bevy::ecs::message::MessageWriter;
use lifestream_types::movie_entry;
use lifestream_vm_field::{MovieCommand, VmSignal};
use log::{trace, warn};

/// Applies a movie command of a field script.
pub(super) fn apply(
    command: &MovieCommand,
    simulation: &mut FieldSimulation,
    plays: &mut MessageWriter<FieldMoviePlayMessage>,
    stops: &mut MessageWriter<FieldMovieStopMessage>,
) {
    match command {
        MovieCommand::PlayMovie { movie, camera } => {
            let Some(entry) = movie_entry(movie) else {
                // The waiting script resumes as after a movie that cannot open.
                warn!("Movie {movie:?} has no catalog entry; completing immediately");
                simulation.signal(VmSignal::MovieComplete);
                return;
            };
            plays.write(FieldMoviePlayMessage {
                movie_name: String::from(entry.file),
                camera_name: entry.camera.filter(|_| *camera).map(String::from),
                playback: entry.playback,
            });
        }
        MovieCommand::StopMovie => {
            stops.write(FieldMovieStopMessage);
        }
        MovieCommand::SetMovieSkip { .. } => {
            trace!("Movie-skip command has no engine-side state yet: {command:?}");
        }
    }
}
