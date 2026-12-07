//! Runs startup attract artwork and movies, and the ending credits.
//!
//! [`AttractPlugin`] owns [`Scene::Attract`] on normal boot. Its credit cards,
//! logos and music repeat until input fades to [`Scene::Title`]. Card motion
//! and fades advance at 60 Hz and interpolate between animation ticks.
//!
//! The field requests the credits after the final battle; the application
//! replaces the field with [`Scene::Credits`]. The scene plays `ending2.avi`
//! full screen, scrolls the staff list of `cd/cr_us.lgp` with the music
//! `roll`, reveals the "Five hundred years later..." caption under a strip
//! wipe, fades to black and plays `ending3.avi`. Then it writes
//! [`CreditsFinished`] and ends as [`CreditsEnd`] selects; while
//! [`CreditsSkip`] allows it, Cancel asks to skip to that end.
//!
//! The sequence runs in [`Update`] on its own clock: 39 updates per second
//! while the lines scroll, 10 during the wipe and 60 during the fade, as the
//! original module paces them. Movies follow their audio clock.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `assets` | Credit lines and font, caption and glyph data of `cr_us.lgp` |
//! | `attract` | Startup credit cards, logo movies and interpolated presentation |
//! | `movie` | Full-screen movie player with audio |
//! | `sequence` | Phases, clock and scroll state |
//! | `skip` | Skip question |
//! | `view` | Frame camera, line glyphs, caption, wipe strips and fade |

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

mod assets;
mod attract;
mod movie;
mod sequence;
mod skip;
mod view;

pub use attract::{AttractPlugin, SkipIntro};
pub use skip::CreditsSkip;

use lifestream_app::scene::Scene;
use lifestream_media::audio::AudioUpdateSystems;

use bevy::{camera::CameraUpdateSystems, prelude::*};

/// Selects what follows the last ending movie.
///
/// The application inserts it at startup; without it the credits end at the
/// title.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CreditsEnd {
    /// Requests the title screen.
    #[default]
    Title,
    /// Closes the application, as the original does.
    Quit,
}

/// Reports that the ending credits ended, played through or skipped.
///
/// The sequence writes it in the update that requests what follows the
/// credits; plugins read it, for example to show statistics.
#[derive(Message, Debug, Clone, Copy)]
pub struct CreditsFinished;

/// Registers the credits scene.
///
/// The plugin loads the assets and starts the first movie on entry to
/// [`Scene::Credits`], advances the sequence in [`Update`] after the audio
/// clock updates, places the movie in [`PostUpdate`] after the camera
/// updates and removes every credits entity and resource on exit.
pub struct CreditsPlugin;

impl Plugin for CreditsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CreditsEnd>()
            .init_resource::<CreditsSkip>()
            .add_message::<CreditsFinished>()
            .add_systems(OnEnter(Scene::Credits), sequence::enter)
            .add_systems(OnExit(Scene::Credits), (sequence::exit, skip::clear))
            .add_systems(
                Update,
                (skip::ask, sequence::advance, view::present)
                    .chain()
                    .after(AudioUpdateSystems)
                    .run_if(in_state(Scene::Credits)),
            )
            .add_systems(
                PostUpdate,
                movie::place
                    .after(CameraUpdateSystems)
                    .run_if(in_state(Scene::Credits)),
            );
    }
}
