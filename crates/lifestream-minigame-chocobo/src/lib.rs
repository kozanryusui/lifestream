//! Runs the chocobo race minigame: the Gold Saucer races and the Corel
//! Prison escape race.
//!
//! The field starts the race with [`Scene::Minigame`] and
//! [`Minigame::ChocoboRace`] after it stores a [`MinigameReturn`] and the
//! race setup in bank 3 bytes `0..=27`. The scene runs the race at 30 Hz,
//! presents it and, when the race ends, writes the player rank to bank 3
//! byte 25, the prize item to bank 3 byte 28 and the party gil after ticket
//! payment, then requests the return field.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `sim` | Engine-free race: runners, camera, objects, tickets, sounds |
//! | `assets` | Course, models, animations and textures from `chocobo.lgp` |
//! | `data` | Tables that only the executable holds, written by `tools gen chocobo-tables` |
//! | `tables` | Record types of the executable tables |
//! | `scene` | Scene start, fixed-frame race, results and return |
//! | `view` | Camera, course, billboards, models, HUD, ticket and result screens, audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn

mod assets;
mod data;
mod scene;
mod sim;
mod tables;
mod view;

use crate::sim::ChocoboSim;
use lifestream_app::scene::{Minigame, Scene};

use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use lifestream_types::FRAME;
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ChocoboFixedUpdate;

/// Registers the chocobo race scene.
///
/// The plugin starts the scene on entry to [`Scene::Minigame`] with
/// [`Minigame::ChocoboRace`]. Its [`MinigamePlugin`] runs
/// [`ChocoboFixedUpdate`] with the [`MinigameSystems`] sets while the scene is
/// active. The plugin drops the run and the view resources on exit.
pub struct ChocoboPlugin;

impl Plugin for ChocoboPlugin {
    fn build(&self, app: &mut App) {
        let scene = Scene::Minigame(Minigame::ChocoboRace);
        app.add_plugins(MinigamePlugin::<ChocoboSim, _> {
            schedule: ChocoboFixedUpdate,
            scenes: vec![scene.clone()],
            tick: FRAME,
            simulation: PhantomData,
        })
        .add_systems(OnEnter(scene.clone()), scene::enter)
        .add_systems(OnExit(scene), (scene::exit, view::release))
        .add_systems(
            ChocoboFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            ChocoboFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            ChocoboFixedUpdate,
            (
                view::present_camera,
                view::present_course,
                view::present_models,
                view::present_screen,
                view::present_audio,
            )
                .chain()
                .in_set(MinigameSystems::Present),
        );
    }
}
