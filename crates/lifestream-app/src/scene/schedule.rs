//! Runs the per-frame and per-tick schedules that a scene owns.
//!
//! A scene registers its systems in its own schedules instead of the shared
//! [`FixedUpdate`], [`Update`] and [`PostUpdate`] schedules. A gate system from
//! [`run_scene_schedule`] sits in the shared schedule at the position of the
//! scene's systems and runs the scene schedule while its run condition holds.
//! An inactive scene then costs one skipped gate system instead of one
//! scheduler check per system and sync point.
//!
//! The gate takes over the ordering of the scene's systems against other
//! crates. A scene needs one schedule per position in a shared schedule where
//! its systems are ordered against systems outside the scene. Commands of a
//! scene schedule apply when it ends.

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};
use log::error;

/// Returns an exclusive system that runs the scene schedule `label`.
///
/// Callers register the schedule with [`App::init_schedule`] and add the gate
/// to the shared schedule with the scene's run condition. A missing schedule
/// logs an error and runs nothing.
pub fn run_scene_schedule(label: impl ScheduleLabel + Clone) -> impl FnMut(&mut World) {
    move |world: &mut World| {
        if let Err(missing) = world.try_run_schedule(label.clone()) {
            error!("Scene schedule {label:?} cannot run: {missing}");
        }
    }
}
