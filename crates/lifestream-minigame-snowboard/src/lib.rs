//! Runs the snowboard minigame: the Icicle Inn descent and the Gold Saucer
//! snowboard game.
//!
//! The field starts the run with [`Scene::Minigame`] and
//! [`Minigame::SnowboardIcicle`] or [`Minigame::SnowboardGoldSaucer`] after
//! it stores a [`MinigameReturn`]. The scene runs the run at 60 Hz, presents
//! it and, when the run ends, writes the records to bank 3 bytes `112..=126`
//! (Gold Saucer) or the exit route to bank 2 byte 206 (Icicle Inn) and
//! requests the return field.
//!
//! # Crate layout
//!
//! | Module | Content |
//! | --- | --- |
//! | `data` | Course, rider, object and HUD tables of the executable |
//! | `tables` | Types of the executable tables |
//! | `sim` | Engine-free run: tracking, rider, animation, camera, objects, records, HUD, sounds |
//! | `assets` | Models and textures from `snowboard-us.lgp` |
//! | `scene` | Scene start, run ticks, results and return |
//! | `view` | Cameras, world meshes, sky, HUD and audio messages |
//!
//! [`MinigameReturn`]: lifestream_app::scene::MinigameReturn
//! [`Scene::Minigame`]: lifestream_app::scene::Scene::Minigame
//! [`Minigame::SnowboardIcicle`]: lifestream_app::scene::Minigame::SnowboardIcicle
//! [`Minigame::SnowboardGoldSaucer`]: lifestream_app::scene::Minigame::SnowboardGoldSaucer

mod assets;
mod data;
mod scene;
mod sim;
mod tables;
mod view;

use crate::{scene::RUN_TICK, sim::SnowboardSim};
use lifestream_minigame_kit::{MinigamePlugin, MinigameSystems};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use std::marker::PhantomData;

/// Runs the [`MinigameSystems`] sets each fixed tick while the scene is active.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SnowboardFixedUpdate;

/// Registers the snowboard scenes.
///
/// The plugin starts a scene on entry to
/// [`Scene::Minigame`](lifestream_app::scene::Scene::Minigame) with
/// [`Minigame::SnowboardIcicle`](lifestream_app::scene::Minigame::SnowboardIcicle) or
/// [`Minigame::SnowboardGoldSaucer`](lifestream_app::scene::Minigame::SnowboardGoldSaucer). Its
/// [`MinigamePlugin`] runs [`SnowboardFixedUpdate`] with the
/// [`MinigameSystems`] sets while either scene is active. The plugin drops the
/// run, the view resources and the scene entities on exit.
pub struct SnowboardPlugin;

impl Plugin for SnowboardPlugin {
    fn build(&self, app: &mut App) {
        let [story, gold] = scene::snowboard_scenes();
        app.add_plugins(MinigamePlugin::<SnowboardSim, _> {
            schedule: SnowboardFixedUpdate,
            scenes: vec![story.clone(), gold.clone()],
            tick: RUN_TICK,
            simulation: PhantomData,
        })
        .add_systems(
            SnowboardFixedUpdate,
            scene::tick.in_set(MinigameSystems::Simulate),
        )
        .add_systems(
            SnowboardFixedUpdate,
            scene::finish.in_set(MinigameSystems::Finish),
        )
        .add_systems(
            SnowboardFixedUpdate,
            (
                view::present_camera,
                view::present_world,
                view::present_hud,
                view::present_audio,
            )
                .chain()
                .in_set(MinigameSystems::Present),
        );
        for state in [story, gold] {
            app.add_systems(OnEnter(state.clone()), scene::enter)
                .add_systems(OnExit(state), (scene::exit, view::release));
        }
    }
}
