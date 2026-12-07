//! Groups the effects of Vincent's transformed forms.
//!
//! The four forms present their physical attacks through their own actor
//! streams. Beast Flare, Livewire, Nightmare and Satan Slam each request an
//! effect tree. These trees simulate the original's integer particle records
//! in native units and convert each drawn pose to Bevy axes.

use bevy::prelude::*;
use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_fixed::Q12;

mod beast_flare;
mod livewire;
mod nightmare;
mod satan_slam;

pub(crate) use beast_flare::BEAST_FLARE;
pub(crate) use livewire::LIVEWIRE;
pub(crate) use nightmare::NIGHTMARE;
pub(crate) use satan_slam::{SATAN_SLAM, SATAN_SLAM_FINISH};

/// Mixes the raw RGB bytes `from` toward `to` by the Q12 weight `weight`.
///
/// Each lane takes `from + ((to - from) * min(weight, 0x1000) >> 12)`.
fn mix_raw(from: IVec3, to: IVec3, weight: i32) -> IVec3 {
    from + Q12(weight.clamp(0, 0x1000)).mul_ivec3(to - from)
}

/// Returns the Bevy rotation of the native turn `Rx(tilt.x) * Rz(tilt.y) * Ry(yaw)`.
///
/// The turn spins a mesh about its native Y axis, then tilts it. Angles use
/// `0x1000` per turn.
fn tilted(tilt: IVec2, yaw: i32) -> Quat {
    euler_xyz(IVec3::new(tilt.x, 0, tilt.y)) * euler_xyz(IVec3::new(0, yaw, 0))
}

/// Returns the Bevy rotation that turns native `-Z` onto `direction` without roll.
///
/// The original first turns about native Y onto the horizontal direction and
/// then tilts onto the full direction, so the local X axis stays horizontal.
/// A vertical or zero direction keeps the identity.
fn along(direction: IVec3) -> Quat {
    let forward = direction.as_vec3();
    let Some(forward) = forward.try_normalize() else {
        return Quat::IDENTITY;
    };
    let Some(side) = Vec3::new(-forward.z, 0.0, forward.x).try_normalize() else {
        return Quat::IDENTITY;
    };
    let back = -forward;
    from_native_matrix(&Mat3::from_cols(side, back.cross(side), back))
}
