//! Provides the scene scaffolding that the minigame crates share.
//!
//! Each minigame runs its simulation in a scene schedule of its own. The
//! [`MinigamePlugin`] registers that schedule with the ordered
//! [`MinigameSystems`] sets, gates it on the game's scene states, switches the
//! fixed clock to the game's tick rate while the scene is active and removes
//! the [`MinigameRun`] when the scene ends.
//!
//! The games keep their own systems: asset loading on scene entry, the
//! simulation tick, the result write, the presentation and the exit cleanup
//! of their assets, entities and sound channels. Those parts differ in their
//! inputs, results and audio timing.
//!
//! # Usage in lifestream
//!
//! A minigame crate adds `MinigamePlugin::<Sim, Schedule>` and registers its
//! systems in the schedule's sets. Its scene entry inserts a
//! [`MinigameRun`]; its finish system calls [`MinigameRun::complete`] once per
//! tick and writes the result when it returns `true`.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

use lifestream_app::scene::{run_scene_schedule, Scene};

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use lifestream_types::FRAME;
use std::{marker::PhantomData, time::Duration};

/// Ordered fixed-tick sets of a minigame schedule.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MinigameSystems {
    /// Runs the simulation tick.
    Simulate,
    /// Writes the result and requests the return field after the game ends.
    Finish,
    /// Copies the simulation state into the scene entities and audio messages.
    Present,
}

/// Simulation state of a minigame.
pub trait Simulation: Send + Sync + 'static {
    /// Returns whether the game has ended and its result is final.
    fn finished(&self) -> bool;
}

/// Holds the running simulation of a minigame scene.
///
/// The game's scene entry inserts it. The [`MinigamePlugin`] removes it when
/// the scene ends.
#[derive(Resource)]
pub struct MinigameRun<S: Simulation> {
    /// Simulation state, owned by the scene's systems.
    pub sim: S,
    /// Whether the result is written and the return field requested. Tick
    /// systems stop advancing the simulation once it is set.
    pub returned: bool,
}

impl<S: Simulation> MinigameRun<S> {
    /// Starts a run of `sim`.
    pub fn new(sim: S) -> Self {
        Self {
            sim,
            returned: false,
        }
    }

    /// Returns `true` once, on the first call after the simulation finished.
    ///
    /// The call sets [`MinigameRun::returned`], so the finish system writes
    /// the result and requests the return field exactly once.
    pub fn complete(&mut self) -> bool {
        if self.returned || !self.sim.finished() {
            return false;
        }
        self.returned = true;
        true
    }
}

/// Registers the scene schedule of a minigame with simulation `S`.
///
/// At startup the plugin creates `schedule`, chains the [`MinigameSystems`]
/// sets in it and adds a [`FixedUpdate`] gate that runs the schedule while the
/// current [`Scene`] is one of `scenes`. Entering one of the scenes sets the
/// fixed timestep to `tick`; leaving it restores [`FRAME`] and removes the
/// [`MinigameRun`] of `S`.
pub struct MinigamePlugin<S, L> {
    /// Scene schedule that holds the game's fixed-tick systems.
    pub schedule: L,
    /// Scene states that run the game.
    pub scenes: Vec<Scene>,
    /// Fixed timestep while the game runs.
    pub tick: Duration,
    /// Simulation type of the game's run.
    pub simulation: PhantomData<fn() -> S>,
}

impl<S: Simulation, L: ScheduleLabel + Clone> Plugin for MinigamePlugin<S, L> {
    fn build(&self, app: &mut App) {
        let scenes = self.scenes.clone();
        app.init_schedule(self.schedule.clone())
            .configure_sets(
                self.schedule.clone(),
                (
                    MinigameSystems::Simulate,
                    MinigameSystems::Finish,
                    MinigameSystems::Present,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                run_scene_schedule(self.schedule.clone()).run_if(
                    move |scene: Option<Res<State<Scene>>>| {
                        scene.is_some_and(|scene| scenes.contains(scene.get()))
                    },
                ),
            );
        let tick = self.tick;
        for scene in &self.scenes {
            app.add_systems(
                OnEnter(scene.clone()),
                move |mut time: ResMut<Time<Fixed>>| time.set_timestep(tick),
            )
            .add_systems(OnExit(scene.clone()), leave::<S>);
        }
    }
}

/// Restores the 30 Hz fixed clock and drops the run when a minigame scene ends.
fn leave<S: Simulation>(mut commands: Commands, mut time: ResMut<Time<Fixed>>) {
    time.set_timestep(FRAME);
    commands.remove_resource::<MinigameRun<S>>();
}
