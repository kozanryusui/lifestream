//! Runs the submarine minigame: the Junon story chase and the Gold Saucer
//! submarine missions.
//!
//! The field starts the run with [`Scene::Minigame`] and
//! [`Minigame::Submarine`] after it stores a [`MinigameReturn`] and the
//! mission in bank 4 byte 93. The scene runs the mission at 30 Hz, presents
//! it and, when the mission ends, writes the result to bank 4 byte 94 and
//! requests the return field.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `data` | Missions, models, tuning and HUD tables of the executable |
//! | `tables` | Types of the executable tables |
//! | `sim` | Engine-free run: map, player, camera, enemies, torpedoes, HUD, sounds |
//! | `assets` | HUD sheets of `sub.lgp` and the materials |
//! | `scene` | Scene start, run ticks, result and return |
//! | `view` | Cameras, world meshes, HUD quads and audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn

mod assets;
mod data;
mod scene;
mod sim;
mod tables;
mod view;

use crate::sim::SubmarineSim;
use lifestream_app::scene::{Minigame, Scene};

use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use lifestream_types::FRAME;
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SubmarineFixedUpdate;

/// Registers the submarine scene.
///
/// The plugin starts the scene on entry to [`Scene::Minigame`] with
/// [`Minigame::Submarine`]. Its [`MinigamePlugin`] runs
/// [`SubmarineFixedUpdate`] with the [`MinigameSystems`] sets while the scene
/// is active. The plugin drops the run, the view resources and the scene
/// entities on exit.
pub struct SubmarinePlugin;

impl Plugin for SubmarinePlugin {
    fn build(&self, app: &mut App) {
        let scene = Scene::Minigame(Minigame::Submarine);
        app.add_plugins(MinigamePlugin::<SubmarineSim, _> {
            schedule: SubmarineFixedUpdate,
            scenes: vec![scene.clone()],
            tick: FRAME,
            simulation: PhantomData,
        })
        .add_systems(OnEnter(scene.clone()), scene::enter)
        .add_systems(OnExit(scene), (scene::exit, view::release))
        .add_systems(
            SubmarineFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            SubmarineFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            SubmarineFixedUpdate,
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
