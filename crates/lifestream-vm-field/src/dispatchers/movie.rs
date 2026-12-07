//! Movie opcode handlers.
//!
//! - `PMVIE`: Select the FMV movie data for later playback and yield the frame.
//! - `MOVIE`: Start or advance FMV playback and wait until it has completed.
//! - `MVIEF`: Read the current FMV frame into FF7 memory.

use crate::command::MovieCommand;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::wait_condition::WaitCondition;

use lifestream_types::MovieId;

handlers!(
    self;
    /// Select the movie of the current disc for subsequent `MOVIE` calls.
    ///
    /// The selection yields the rest of the frame. Field `junon` depends on this:
    /// entity 1's main script replaces entity 0's instant black fade before entity 0
    /// takes it over, so the soldiers draw over `junon.avi`.
    PMvie {movie: u8}  {
        let disc = self.memory().get_disk();
        self.set_selected_movie(MovieId { disc, id: *movie });
        self.yield_now();
    },

    /// Start or advance FMV playback and block until the movie has completed.
    Movie {}  {
        if let Some(movie) = self.selected_movie().cloned() {
            let camera = self.movie_camera_enabled();
            self.signals_mut().movie_complete = false;
            self.send_movie(MovieCommand::PlayMovie { movie, camera });
            self.wait(WaitCondition::movie_complete());
        } else {
            warn_state!(
                self,
                "MOVIE skipped because no movie was selected via PMVIE"
            );
            self.continue_now();
        }
    },

    /// Read the current movie frame counter into a memory address.
    MVieF {bank: Bank, address: u8}  {
        let movie_frame = self.host().movie_frame();
        self.write_u16(bank.id(), *address, movie_frame);
    },
);
