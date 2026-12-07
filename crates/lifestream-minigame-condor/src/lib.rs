//! Runs the Fort Condor minigame: the preparation and the battles of
//! `convil_2`.
//!
//! The field starts the minigame with [`Scene::Minigame`] and
//! [`Minigame::FortCondor`] after it stores a [`MinigameReturn`], the
//! battle in bank 1 byte 169 and the battle flags in bank 1 byte 179. The
//! scene runs the battle at 60 Hz, presents it and, when it ends, writes the
//! results to bank 1 bytes 170, 171, 172 and 175 and the gil, and requests
//! the return field.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `data` | Sprite, model frame and marker tables of the executable |
//! | `tables` | Types of the executable tables |
//! | `sim` | Engine-free battle: units, behaviours, combat, shop, UI modes, HUD, sounds |
//! | `assets` | Tables, textures and unit models of `condor.lgp` |
//! | `scene` | Scene start, battle ticks, results and return |
//! | `view` | Cameras, map backdrop, models, HUD quads and audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn

mod assets;
mod data;
mod scene;
mod sim;
mod tables;
mod view;

use crate::{scene::BATTLE_TICK, sim::CondorSim};
use lifestream_app::scene::{Minigame, Scene};

use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CondorFixedUpdate;

/// Registers the Fort Condor scene.
///
/// The plugin starts the scene on entry to [`Scene::Minigame`] with
/// [`Minigame::FortCondor`]. Its [`MinigamePlugin`] runs [`CondorFixedUpdate`]
/// with the [`MinigameSystems`] sets while the scene is active. The plugin drops
/// the battle, the view resources and the scene entities on exit.
pub struct CondorPlugin;

impl Plugin for CondorPlugin {
    fn build(&self, app: &mut App) {
        let scene = Scene::Minigame(Minigame::FortCondor);
        app.add_plugins(MinigamePlugin::<CondorSim, _> {
            schedule: CondorFixedUpdate,
            scenes: vec![scene.clone()],
            tick: BATTLE_TICK,
            simulation: PhantomData,
        })
        .add_systems(OnEnter(scene.clone()), scene::enter)
        .add_systems(OnExit(scene), (scene::exit, view::release))
        .add_systems(
            CondorFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            CondorFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            CondorFixedUpdate,
            (
                view::present_models,
                view::present_screen,
                view::present_audio,
            )
                .chain()
                .in_set(MinigameSystems::Present),
        );
    }
}
