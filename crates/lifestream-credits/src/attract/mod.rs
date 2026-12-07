//! Runs the startup credit sequence before the New Game and Continue choices.
//!
//! Normal boot requests [`Scene::Attract`]. This scene owns artwork, movies,
//! music and input until a press fades it out to [`Scene::Title`]. Motion
//! advances at 60 Hz and presentation interpolates between those ticks.

mod assets;
mod data;
mod motion;
mod sequence;
mod view;

use crate::movie;
use lifestream_app::scene::Scene;
use lifestream_media::audio::AudioUpdateSystems;

use bevy::{camera::CameraUpdateSystems, prelude::*};

/// Selects immediate title choices on normal boot.
///
/// The executable inserts it for `--skip-intro`; the startup adapter consumes
/// its presence while choosing the first scene. It stays present for the run.
#[derive(Resource)]
pub struct SkipIntro;

/// Registers startup attract loading, interpolated presentation and cleanup.
///
/// The plugin enters on [`Scene::Attract`], advances media after
/// [`AudioUpdateSystems`] in [`Update`], places movies after camera updates,
/// and removes the scene's entities and resources on exit.
pub struct AttractPlugin;

impl Plugin for AttractPlugin {
    /// Registers scene entry, media advancement, presentation and exit systems.
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Scene::Attract), sequence::enter)
            .add_systems(OnExit(Scene::Attract), sequence::exit)
            .add_systems(
                Update,
                (sequence::advance, view::present)
                    .chain()
                    .after(AudioUpdateSystems)
                    .run_if(in_state(Scene::Attract)),
            )
            .add_systems(
                PostUpdate,
                movie::place
                    .after(CameraUpdateSystems)
                    .run_if(in_state(Scene::Attract)),
            );
    }
}
