//! Selects camera inspection settings, overrides action camera identities and reports camera state.
//!
//! Preparation applies the saved camera mode. Fixed inspection can replace an
//! action's selected camera once, then runs production playback and failure
//! handling. Overrides retain a scope marker until action teardown. The report
//! reads scene rigs and action camera state after fixed execution and does not
//! drive camera playback.

use crate::camera::{
    modifier::CameraModifier,
    runtime::CameraRuntime,
    scene::{BattleCamera, CameraRig},
    words::WordCamera,
    CameraContinuation,
};

use bevy::prelude::*;
use clap::Args;

/// Selects camera publication and program identity for offscreen inspection.
#[derive(Args)]
pub(super) struct CameraOptions {
    /// Caller-selected ordinary camera identity applied once per action scope.
    #[arg(long, requires = "actors")]
    pub camera_id: Option<u16>,
    /// Caller-selected saved Fixed camera setting, authoritative throughout capture.
    #[arg(long)]
    pub camera_fixed: bool,
}

/// Retains an inspection override's application until the action scope retires.
#[derive(Component)]
struct CameraOverrideApplied;

/// Replaces selected action cameras before production fixed execution.
pub(super) fn apply(world: &mut World, options: &CameraOptions) {
    let Some(camera) = options.camera_id else {
        return;
    };
    let mut scopes =
        world.query_filtered::<(Entity, &mut CameraContinuation), Without<CameraOverrideApplied>>();
    let mut applied = Vec::new();
    for (scope, mut continuation) in scopes.iter_mut(world) {
        *continuation = CameraContinuation::Selected { camera };
        applied.push(scope);
    }
    for scope in applied {
        world.entity_mut(scope).insert(CameraOverrideApplied);
    }
}

/// Reports fixed and presented camera poses without changing execution state.
pub(super) fn report(world: &mut World) {
    let mut rigs = world.query::<(Entity, &CameraRig)>();
    for (entity, rig) in rigs.iter(world) {
        println!(
            "camera rig {entity}: eye={:?} focus={:?} formation={}",
            rig.pose.eye, rig.pose.focus, rig.formation
        );
        println!(
            "camera samples: previous={:?} current={:?}",
            rig.samples.previous, rig.samples.current
        );
    }
    let mut cameras = world.query_filtered::<(Entity, &Transform), With<BattleCamera>>();
    for (entity, transform) in cameras.iter(world) {
        println!("camera presentation {entity}: {transform:?}");
    }
    let mut programs = world.query::<(Entity, &CameraRuntime)>();
    let mut word_cameras = world.query::<&WordCamera>();
    println!(
        "camera word controllers: {}",
        word_cameras.iter(world).count()
    );
    for camera in word_cameras.iter(world) {
        println!(
            "camera word view: previous-eye={:?} previous-focus={:?} eye={:?} focus={:?}",
            camera.previous.eye, camera.previous.focus, camera.current.eye, camera.current.focus
        );
    }
    let mut modifiers = world.query::<&CameraModifier>();
    for modifier in modifiers.iter(world) {
        println!(
            "camera offset: age={} ticks={} samples={}",
            modifier.age,
            modifier.recipe.ticks,
            modifier.recipe.samples.len()
        );
    }
    for (scope, runtime) in programs.iter(world) {
        println!("camera scope {scope}: age={} eye-pc={} focus-pc={} eye-wait={} focus-wait={} eye-workers={} focus-workers={} eye-terminal={} focus-terminal={}", runtime.age, runtime.eye.pc, runtime.focus.pc, runtime.eye.wait, runtime.focus.wait, runtime.eye.motions.len(), runtime.focus.motions.len(), runtime.eye.terminal, runtime.focus.terminal);
    }
}
