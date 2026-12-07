//! Places the camera and sets the engine sound pan and volume.
//!
//! The camera looks at Cloud. In the chase mode the eye stays behind and
//! above Cloud and follows half of his lateral offset. Path modes add a path
//! point to the chase eye; fly-by modes keep the eye at a fixed course
//! position. Close actors lift the eye.

use super::{
    actor::{Actor, Actors, Slot},
    math::Mat3,
    path::PathFollow,
    road::Road,
    sound::Sounds,
};
use lifestream_fixed::{vector, Angle};

use bevy::math::IVec3;
use lifestream_formats::minigame::bike::BikePath;
use lifestream_types::SoundChannel;

/// Eye height above the road in the chase and path modes.
const EYE_HEIGHT: i32 = 0x55;
/// Look-at height above the road.
const LOOK_HEIGHT: i32 = 0x78;
/// Eye height above the road in the fly-by mode.
const FLY_BY_HEIGHT: i32 = 0xb4;
/// Lateral eye offset in the fly-by mode.
const FLY_BY_LATERAL: i32 = 0x5a;
/// Distance below which actors lift the eye.
const LIFT_DISTANCE: i32 = 800;
/// Cloud distance above which the camera tilts down.
const FAR_DISTANCE: i32 = 350_000;

/// Names the camera mode.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CameraMode {
    /// Mode 1: chase camera behind Cloud.
    Chase,
    /// Mode 4: chase eye offset by a path; returns to the chase mode at the path end.
    Path(PathFollow),
    /// Mode 5: eye at a fixed course distance in 1/256 slices.
    FlyBy(i32),
}

/// Holds the camera state.
#[derive(Debug, Clone)]
pub(crate) struct Camera {
    /// Mode that places the eye: chase, path or fly-by.
    pub mode: CameraMode,
    /// Eye position in world units.
    pub eye: IVec3,
    /// Look-at position in world units.
    pub target: IVec3,
    /// Up direction of the eye in PSX axes, Q12.
    pub up: IVec3,
    /// Camera yaw of the previous frame; sets the sound pan.
    yaw: i32,
}

impl Default for Camera {
    /// Starts the chase camera.
    fn default() -> Self {
        Self {
            mode: CameraMode::Chase,
            eye: IVec3::new(0, 0, -2000),
            target: IVec3::ZERO,
            up: IVec3::new(0, -0x1000, 0),
            yaw: 0,
        }
    }
}

impl Camera {
    /// Starts a path mode.
    pub(crate) fn follow(&mut self, paths: &[BikePath], path: usize, speed: i32) {
        self.mode = CameraMode::Path(PathFollow::new(paths, path, speed));
    }

    /// Places the camera for a frame and sets the engine sound pan and volume.
    ///
    /// `course` is the course reference distance in 1/256 slices.
    pub(crate) fn update(
        &mut self,
        actors: &Actors,
        road: &Road,
        course: i32,
        sounds: &mut Sounds,
    ) -> i32 {
        let cloud = &actors.cloud.actor;
        let (cloud_volume, nearest) = self.engine_sounds(actors, sounds);
        let mut lift = 0;
        if nearest < LIFT_DISTANCE {
            lift = (LIFT_DISTANCE - nearest) / 4;
        }
        let far = ((cloud.body.z - FAR_DISTANCE) / 2048).max(0);
        lift = lift.max(far);
        let x = cloud.body.x;
        let z = cloud.body.z;
        let chase_lateral = ((x >> 9) * -4) / 3;
        let target = road.placement(course + (z >> 8), x >> 8).position;
        let (eye_placement, eye_height) = match &mut self.mode {
            CameraMode::Chase => (road.placement(course + (z >> 9), chase_lateral), EYE_HEIGHT),
            CameraMode::Path(follow) => {
                let point = follow.tick();
                let placement =
                    road.placement(course + (z >> 9) + point.z, chase_lateral + point.x);
                (placement, EYE_HEIGHT + point.y)
            }
            CameraMode::FlyBy(distance) => {
                (road.placement(*distance, FLY_BY_LATERAL), FLY_BY_HEIGHT)
            }
        };
        if let CameraMode::Path(follow) = &self.mode {
            if follow.finished() {
                self.mode = CameraMode::Chase;
            }
        }
        let mut target = target;
        if !matches!(self.mode, CameraMode::FlyBy(_)) {
            target.y -= LOOK_HEIGHT - far * 2;
        }
        let mut eye = eye_placement.position;
        eye.y -= eye_height + lift;
        target.y -= lift / 2;
        let slice =
            Mat3::rot_y(eye_placement.angles.yaw).mul(&Mat3::rot_z(eye_placement.angles.roll));
        self.up = slice.apply(IVec3::new(0, -0x1000, 0));
        self.eye = eye;
        self.target = target;
        let view = target - eye;
        self.yaw = Angle::atan2(view.z, view.x).0 - 0x400;
        cloud_volume
    }

    /// Sets the pan and volume of the engine channels and returns Cloud's
    /// sound volume and the nearest actor distance.
    ///
    /// Channels 1, 2 and 4 follow Cloud; channel 3 follows the nearest enemy.
    fn engine_sounds(&self, actors: &Actors, sounds: &mut Sounds) -> (i32, i32) {
        let measure = |actor: &Actor| {
            let delta = actor.look.placement.position - self.eye;
            let distance = vector::length(delta);
            let pan = ((self.yaw - (Angle::atan2(delta.z, delta.x).0 - 0x400) + 0x800)
                .rem_euclid(0x1000)
                - 0x800)
                / 4
                + 0x40;
            (
                distance,
                pan.clamp(0, 0x7f),
                0x7f - (distance >> 5).clamp(0, 0x5a),
            )
        };
        let (cloud_distance, cloud_pan, cloud_volume) = measure(&actors.cloud.actor);
        sounds.pan(SoundChannel::Channel2, cloud_pan);
        sounds.pan(SoundChannel::Channel4, cloud_pan);
        sounds.volume(SoundChannel::Channel1, cloud_volume);
        sounds.volume(SoundChannel::Channel4, cloud_volume);
        let mut nearest = cloud_distance;
        let mut nearest_enemy: Option<(i32, i32, i32)> = None;
        for (slot, actor) in actors.iter().skip(1) {
            let measured = measure(actor);
            nearest = nearest.min(measured.0);
            if slot != Slot::Truck
                && nearest_enemy
                    .as_ref()
                    .is_none_or(|best| measured.0 < best.0)
            {
                nearest_enemy = Some(measured);
            }
        }
        match nearest_enemy {
            None => sounds.volume(SoundChannel::Channel3, 0),
            Some((_, pan, volume)) => {
                sounds.pan(SoundChannel::Channel3, pan);
                sounds.volume(SoundChannel::Channel3, volume);
            }
        }
        (cloud_volume, nearest)
    }
}
