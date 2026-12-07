//! Runs the Speed Square minigame: the Gold Saucer shooting ride.
//!
//! The field starts the ride with [`Scene::Minigame`] and
//! [`Minigame::SpeedSquare`] after it stores a [`MinigameReturn`]. The scene
//! runs the ride at 60 Hz, presents it and, when the ride ends, writes the
//! score to bank 2 bytes `98..=99` and requests the return field.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `sim` | Engine-free ride: track, visibility, actors, hits, HUD state, sounds |
//! | `assets` | Ride data and textures from `coaster.lgp` |
//! | `scene` | Scene start, ride ticks, score and return |
//! | `view` | Camera, world meshes, HUD and audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn

mod assets;
mod scene;
mod sim;
mod view;

use crate::{scene::RIDE_TICK, sim::CoasterSim};
use lifestream_app::scene::{Minigame, Scene};
use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CoasterFixedUpdate;

/// Registers the Speed Square scene.
///
/// The plugin adds the [`MinigamePlugin`] of the ride, which runs
/// [`CoasterFixedUpdate`] at 60 Hz while [`Scene::Minigame`] with
/// [`Minigame::SpeedSquare`] is active. It starts the ride on scene entry and
/// drops the assets and the view resources on exit.
pub struct CoasterPlugin;

impl Plugin for CoasterPlugin {
    fn build(&self, app: &mut App) {
        let scene = Scene::Minigame(Minigame::SpeedSquare);
        app.add_plugins(MinigamePlugin::<CoasterSim, _> {
            schedule: CoasterFixedUpdate,
            scenes: vec![scene.clone()],
            tick: RIDE_TICK,
            simulation: PhantomData,
        })
        .add_systems(OnEnter(scene.clone()), scene::enter)
        .add_systems(OnExit(scene), (scene::exit, view::release))
        .add_systems(
            CoasterFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            CoasterFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            CoasterFixedUpdate,
            (
                view::present_camera,
                view::present_world,
                view::present_hud,
                view::present_audio,
            )
                .chain()
                .in_set(MinigameSystems::Present),
        );
    }
}
