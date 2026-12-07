//! Runs the bike minigame: the Midgar highway chase and the Gold Saucer G-Bike.
//!
//! The field starts the minigame with [`Scene::Minigame`] and
//! [`Minigame::Bike`] after it stores a [`MinigameReturn`]. Bank 2 byte 115
//! selects the course: `0` story, other values G-Bike. The scene runs the
//! simulation at the 30 Hz fixed rate, presents it and, when the run ends,
//! writes the results to game memory and requests the return field with a
//! [`FieldEntry`](lifestream_app::scene::FieldEntry):
//!
//! - Story course: the HP ratios that `MENU 0x15` applies before the Motorball
//!   battle, in bank 2 bytes 116..=125.
//! - G-Bike course: the score and the best score in bank 3 bytes 107..=110.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `sim` | Engine-free simulation: road, scenery, actors, camera, HUD state and sound requests |
//! | `assets` | Course tables, models, animations and textures from `high-us.lgp` |
//! | `tables` | Archive member names by model, skeleton and texture index |
//! | `scene` | Scene start, fixed-frame simulation, results and return |
//! | `view` | Cameras, road meshes, models, backdrop, HUD and audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn

mod assets;
mod scene;
mod sim;
mod tables;
mod view;

use crate::sim::BikeSim;
use lifestream_app::scene::{Minigame, Scene};

use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use lifestream_types::FRAME;
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BikeFixedUpdate;

/// Registers the bike scene.
///
/// The plugin starts the scene on entry to [`Scene::Minigame`] with
/// [`Minigame::Bike`]. Its [`MinigamePlugin`] runs [`BikeFixedUpdate`] with the
/// [`MinigameSystems`] sets while the scene is active. The plugin drops the run and
/// the view resources on exit.
pub struct BikePlugin;

impl Plugin for BikePlugin {
    fn build(&self, app: &mut App) {
        let scene = Scene::Minigame(Minigame::Bike);
        app.add_plugins(MinigamePlugin::<BikeSim, _> {
            schedule: BikeFixedUpdate,
            scenes: vec![scene.clone()],
            tick: FRAME,
            simulation: PhantomData,
        })
        .add_systems(OnEnter(scene.clone()), scene::enter)
        .add_systems(OnExit(scene), (scene::exit, view::release))
        .add_systems(
            BikeFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            BikeFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            BikeFixedUpdate,
            (
                view::present_road,
                view::present_models,
                view::present_camera,
                view::present_hud,
                view::present_audio,
            )
                .chain()
                .in_set(MinigameSystems::Present),
        );
    }
}
