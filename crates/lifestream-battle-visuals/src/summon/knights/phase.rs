//! Simulates the thirteen knights' native phase states: position, facing, scale and fade.
//!
//! Each phase update writes a state record; the knight's draw on the next
//! local age uses the record of the preceding update. All values are native:
//! positions in view-space units of the knight's [`super::View`] (X right, Y
//! down, Z forward), angles in `0x1000` per turn, scale and fade in Q12.
//!
//! # Facing
//!
//! | Mode | Primary rotation |
//! | --- | --- |
//! | [`Facing::Euler`] | The `Ry * Rx * Rz` builder of the record's angles. |
//! | [`Facing::Away`] | A basis whose Z axis points from a center to the knight; the center follows the record. |
//! | [`Facing::Along`] | A basis whose Z axis points along a vector captured when the mode starts. |
//!
//! The secondary angles turn the knight twice: once through the `Ry * Rx * Rz`
//! builder composed after the primary rotation, and once more through the
//! model's root, which turns Y first, then X, then Z.

use super::super::bahamut::ease;
use crate::direction_basis;
use lifestream_fixed::{Angle, Q12};

use bevy::prelude::*;
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};

/// Selects a knight's primary rotation.
#[derive(Clone)]
pub(super) enum Facing {
    /// Uses native Euler angles.
    Euler(
        /// Native X, Y and Z angles.
        IVec3,
    ),
    /// Points local Z from the native center to the knight.
    Away(
        /// Native view-space center.
        IVec3,
    ),
    /// Points local Z along a native vector.
    Along(
        /// Native view-space direction.
        IVec3,
    ),
}

/// Holds a knight's native state after a phase update.
#[derive(Clone)]
pub(super) struct PhaseState {
    /// Primary rotation source.
    pub facing: Facing,
    /// Native view-space position.
    pub position: IVec3,
    /// Native secondary angles.
    pub secondary: IVec3,
    /// Q12 uniform model scale.
    pub scale: i32,
    /// Q12 fade toward white; `0x1000` draws the knight white.
    pub fade: i32,
}

/// Returns the eased Q12 progress of a Q12 input with a signed easing parameter.
pub(super) fn eased(progress: i32, parameter: i16) -> i32 {
    Q12::from_f32_trunc(ease(Q12(progress).to_f32(), parameter)).0
}

/// Returns a truncated Q12 cosine and sine of a native angle.
fn circle(angle: i32) -> (i32, i32) {
    let radians = Angle(angle).radians();
    (
        Q12::from_f32_trunc(radians.cos()).0,
        Q12::from_f32_trunc(radians.sin()).0,
    )
}

/// Returns the native point at `angle` and `radius` on the XY plane of the Euler
/// builder `angles`, with Q12 local scale `stretch` on Y before the rotation.
fn orbit(angles: IVec3, stretch: i32, angle: i32, radius: i32) -> IVec3 {
    let (cos, sin) = circle(angle);
    planar(
        angles,
        stretch,
        IVec3::new(Q12(cos).mul(radius), Q12(sin).mul(radius), 0),
    )
}

/// Rotates a native vector, scaled by `stretch / 0x1000` on local Y, through the Euler builder `angles`.
///
/// Native rotations convert to Bevy by flipping Y and Z; the flip applies to
/// the vector before and after the Bevy rotation.
fn planar(angles: IVec3, stretch: i32, vector: IVec3) -> IVec3 {
    let local = Vec3::new(
        vector.x as f32,
        vector.y as f32 * Q12(stretch).to_f32(),
        vector.z as f32,
    );
    let flip = Vec3::new(1.0, -1.0, -1.0);
    let turned = euler_yxz(angles) * (local * flip) * flip;
    turned.as_ivec3()
}

/// Returns the state records of knight `index` after each update `0..life`.
pub(super) fn states(index: usize, life: u32) -> Vec<PhaseState> {
    let mut state = PhaseState {
        facing: Facing::Euler(IVec3::ZERO),
        position: IVec3::ZERO,
        secondary: IVec3::ZERO,
        scale: 0x1000,
        fade: 0,
    };
    (0..life as i32)
        .map(|update| {
            step(index, update, &mut state);
            state.clone()
        })
        .collect()
}

/// Applies update `u` of knight `index` to its state.
fn step(index: usize, u: i32, state: &mut PhaseState) {
    // A center-relative capture for modes that point away from a fixed center.
    let along = |state: &PhaseState, center: IVec3| Facing::Along(state.position - center);
    match index {
        0 => {
            let center = IVec3::new(0, -500, 10000);
            let (angle, radius, stretch) = if u < 30 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                }
                let e = eased(Q12::ratio(u, 30).0, -0x3d0);
                state.scale = e;
                state.fade = 0x1000 - e;
                let roll = Q12(-0x400).mul(e) + 0x400;
                state.secondary = IVec3::new(roll, 0, roll);
                (Q12(0x800).mul(e), 3000, 0x1000)
            } else if u < 56 {
                if u == 30 {
                    state.scale = 0x1000;
                    state.fade = 0;
                    state.secondary = IVec3::ZERO;
                }
                (0x800, 3000, 0x1000)
            } else {
                let k = u - 56;
                if k == 0 {
                    state.facing = along(state, center);
                }
                let e = eased(Q12::ratio(k, 30).0, -0x1e0);
                state.scale = Q12(-0x1000).mul(e) + 0x1000;
                state.fade = e;
                (Q12(0x800).mul(e) + 0x800, Q12(e).mul(7000) + 3000, 0x400)
            };
            state.position =
                orbit(IVec3::new(-0x300, -0x280, -0x100), stretch, angle, radius) + center;
        }
        1 => {
            let lift = if u < 56 {
                if u == 0 {
                    state.facing = Facing::Euler(IVec3::new(0x480, 0x800, 0x800));
                }
                state.fade = if u < 40 {
                    0x1000 - eased(Q12::ratio(u, 40).0, -0x3d0)
                } else {
                    0
                };
                let x = Q12::ratio(u, 56).0;
                state.scale = Q12(eased(x, -0x3d0)).mul(0xf00) + 0x100;
                Q12(eased(x, -0x3d0)).mul(-12000) + 5000
            } else {
                let x = Q12::ratio(u - 56, 16).0;
                state.fade = eased(x, 0x1ff);
                state.scale = Q12(eased(x, 0x1ff)).mul(-0x1000) + 0x1000;
                Q12(eased(x, 0x1ff)).mul(-8000) - 7000
            };
            state.position = planar(
                IVec3::new(0x380, 0x800, 0x800),
                0x1000,
                IVec3::new(0, lift, 0),
            ) + IVec3::new(0, -500, 10000);
        }
        2 => {
            let center = IVec3::new(0, -500, 15000);
            let (angle, radius) = if u < 15 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                    state.secondary.y = -0x300;
                }
                let e = eased(Q12::ratio(u, 15).0, 0x1ff);
                state.scale = e;
                state.fade = 0x1000 - e;
                (Q12(0x80).mul(e) + 0x300, Q12(e).mul(-2000) + 8000)
            } else if u < 43 {
                if u == 15 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                (0x380, 6000)
            } else {
                let k = u - 43;
                if k == 0 {
                    state.facing = along(state, center);
                }
                let x = Q12::ratio(k, 25).0;
                let e = eased(x, -0x3c0);
                state.secondary.y = Q12(0x400).mul(e) - 0x400;
                let out = eased(x, -0x4ff);
                state.scale = Q12(-0x1000).mul(out) + 0x1000;
                state.fade = out;
                (Q12(e).mul(0x280) + 0x380, Q12(e).mul(4000) + 6000)
            };
            state.position =
                orbit(IVec3::new(-0x380, 0x400, -0x400), 0x1000, angle, radius) + center;
        }
        3 => {
            let center = IVec3::new(0, -1000, 10000);
            let (angle, radius) = if u < 24 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                }
                let e = eased(Q12::ratio(u, 24).0, -0x3d0);
                state.scale = e;
                state.fade = 0x1000 - e;
                (Q12(-0x800).mul(e), 3000)
            } else if u < 30 {
                if u == 24 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                (-0x800, 3000)
            } else {
                let k = u - 30;
                if k == 0 {
                    state.facing = along(state, center);
                }
                (
                    -0x800,
                    Q12(eased(Q12::ratio(k, 54).0, -0x3d0)).mul(-15000) + 3000,
                )
            };
            state.position = orbit(IVec3::new(0, -0x480, 0), 0x1000, angle, radius) + center;
        }
        4 => {
            if u < 15 {
                if u == 0 {
                    state.facing = Facing::Euler(IVec3::new(0, 0x800, 0));
                }
                let x = Q12::ratio(u, 15).0;
                state.scale = eased(x, -0x1ff);
                state.fade = 0x1000 - x;
                state.position = IVec3::new(2000, Q12(eased(x, 0x1ff)).mul(-5000) + 5000, 8000);
            } else {
                let k = u - 15;
                let e = eased(Q12::ratio(k, 41).0, -0x1ff);
                state.position = IVec3::new(
                    Q12(e).mul(-3000) + 2000,
                    Q12(e).mul(-2000),
                    Q12(e).mul(12000) + 8000,
                );
                if k < 26 {
                    if k == 0 {
                        state.scale = 0x1000;
                        state.fade = 0;
                    }
                } else {
                    let out = eased(Q12::ratio(u - 41, 15).0, -0x1ff);
                    state.scale = Q12(-0x1000).mul(out) + 0x1000;
                    state.fade = out;
                }
            }
        }
        5 => {
            if u < 7 {
                if u == 0 {
                    state.facing = Facing::Euler(IVec3::new(0, 0x900, 0));
                }
            } else if u < 34 {
                if u == 7 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
            } else {
                let out = eased(Q12::ratio(u - 34, 14).0, -0x1ff);
                state.scale = Q12(-0xff0).mul(out) + 0x1000;
                state.fade = out;
            }
            let z = Q12(eased(Q12::ratio(u, 48).0, 0x1c0)).mul(14000) - 2000;
            state.position = planar(IVec3::new(0x100, 0x100, 0), 0x1000, IVec3::new(0, 0, z))
                + IVec3::new(-1500, 0, 10000);
        }
        6 => {
            let center = IVec3::new(0, 0, 15000);
            let (angle, radius) = if u < 15 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                }
                let x = Q12::ratio(u, 15).0;
                let e = eased(x, -0x1ff);
                state.secondary.z = Q12(0x400).mul(x) - 0x400;
                state.scale = Q12(e).mul(0xff8) + 8;
                state.fade = 0x1000 - e;
                (Q12(e).mul(0x600), 5000)
            } else if u < 46 {
                if u == 15 {
                    state.scale = 0x1000;
                    state.fade = 0;
                    state.secondary.z = 0;
                }
                if u >= 31 {
                    let y = Q12::ratio(u - 30, 16).0;
                    state.secondary.y = Q12(0x800).mul(y);
                    state.secondary.x = Q12(y).mul(0x300);
                }
                (0x600, 5000)
            } else {
                let x = Q12::ratio(u - 46, 25).0;
                let out = eased(x, -0x1ff);
                state.scale = Q12(-0xff8).mul(out) + 0x1000;
                state.fade = out;
                (0x600, Q12(eased(x, 0x2ff)).mul(5000) + 5000)
            };
            state.position = orbit(IVec3::new(0x500, -0x400, -0x80), 0x800, angle, radius) + center;
        }
        7 => {
            let z = if u < 37 {
                if u < 12 {
                    if u == 0 {
                        state.facing = Facing::Euler(IVec3::new(0x200, 0, 0));
                    }
                    let e = eased(Q12::ratio(u, 12).0, -0x1ff);
                    state.scale = e;
                    state.fade = 0x1000 - e;
                } else if u == 12 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                Q12(eased(Q12::ratio(u, 37).0, -0x3d0)).mul(-15000) + 10000
            } else {
                let x = Q12::ratio(u - 37, 14).0;
                let out = eased(x, -0x1ff);
                state.scale = Q12(-0x1000).mul(out) + 0x1000;
                state.fade = out;
                Q12(eased(x, 0x3ff)).mul(-10000) - 5000
            };
            state.position = IVec3::new(0, -500, z + 10000);
        }
        8 => {
            let center = IVec3::new(0, 0, 20000);
            let (angle, radius) = if u < 40 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                }
                let x = Q12::ratio(u, 40).0;
                let e = eased(x, -0x3d0);
                let fade = eased(x, -0x1ff);
                state.scale = Q12(fade).mul(0xff8) + 8;
                state.fade = 0x1000 - fade;
                (Q12(e).mul(0x380) + 0x300, Q12(e).mul(7000) + 5000)
            } else if u < 80 {
                if u == 40 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                (0x680, 12000)
            } else {
                (
                    0x680,
                    Q12(eased(Q12::ratio(u - 80, 15).0, 0x2ff)).mul(8000) + 12000,
                )
            };
            state.position = orbit(IVec3::new(0, -0x400, 0), 0x800, angle, radius) + center;
            // Beyond the center's depth the knight rolls upside down.
            state.secondary.z = if state.position.z < 20001 { 0 } else { 0x800 };
        }
        9 => {
            let (angle, radius) = if u < 25 {
                if u == 0 {
                    state.facing = Facing::Euler(IVec3::new(-0x400, 0, 0x800));
                }
                let x = Q12::ratio(u, 25).0;
                let e = eased(x, 0x2f0);
                let fade = eased(x, -0x1ff);
                state.scale = Q12(fade).mul(0xff8) + 8;
                state.fade = 0x1000 - fade;
                (Q12(e).mul(0x600) + 0x200, Q12(e).mul(-1000) + 5000)
            } else if u < 35 {
                let k = u - 25;
                if k == 0 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                let pitch = Q12(eased(Q12::ratio(k, 10).0, 0x2ff)).mul(-0x400) - 0x400;
                state.facing = Facing::Euler(IVec3::new(pitch, 0, 0x800));
                (0x800, 4000)
            } else {
                let k = u - 35;
                if k == 0 {
                    state.facing = Facing::Euler(IVec3::new(-0x800, 0, 0x800));
                }
                if k > 26 {
                    let out = eased(Q12::ratio(u - 61, 15).0, -0x1ff);
                    state.scale = Q12(-0xff8).mul(out) + 0x1000;
                    state.fade = out;
                }
                (
                    0x800,
                    Q12(eased(Q12::ratio(k, 41).0, -0x2f0)).mul(-14000) + 4000,
                )
            };
            state.position = orbit(IVec3::new(0, -0x400, -0x40), 0x1000, angle, radius)
                + IVec3::new(0, 0, 10000);
        }
        10 => {
            let lift = if u < 18 {
                let x = Q12::ratio(u, 18).0;
                let fade = eased(x, 0x3d0);
                state.scale = Q12(fade).mul(0xff8) + 8;
                state.fade = 0x1000 - fade;
                Q12(eased(x, 0x3d0)).mul(-6000) + 5000
            } else if u < 56 {
                if u == 18 {
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                -1000
            } else {
                let x = Q12::ratio(u - 56, 16).0;
                let out = eased(x, -0x3d0);
                state.scale = Q12(-0xff8).mul(out) + 0x1000;
                state.fade = out;
                Q12(eased(x, -0x3d0)).mul(-9000) - 1000
            };
            state.position = IVec3::new(0, lift, 13000);
        }
        11 => {
            let center = IVec3::new(0, 0, 15000);
            let (angle, radius) = if u < 30 {
                if u == 0 {
                    state.facing = Facing::Away(center);
                }
                let x = Q12::ratio(u, 30).0;
                let e = eased(x, -0x2f0);
                let roll = Q12(-0x400).mul(e) + 0x400;
                state.secondary = IVec3::new(roll, state.secondary.y, roll);
                let fade = eased(x, -0x2f0);
                state.scale = Q12(fade).mul(0xff8) + 8;
                state.fade = 0x1000 - fade;
                (Q12(0x800).mul(e), 5000)
            } else if u < 41 {
                if u == 30 {
                    state.facing = along(state, center);
                    state.secondary = IVec3::new(0, state.secondary.y, 0);
                    state.scale = 0x1000;
                    state.fade = 0;
                }
                (0x800, 5000)
            } else {
                (
                    0x800,
                    Q12(eased(Q12::ratio(u - 41, 30).0, -0x3f0)).mul(-15000) + 5000,
                )
            };
            state.position = orbit(IVec3::new(-0x200, 0x300, 0x700), 0x800, angle, radius) + center;
        }
        _ => {
            if u < 48 {
                if u == 0 {
                    state.facing = Facing::Euler(IVec3::new(0, 0x800, 0));
                }
                let e = eased(Q12::ratio(u, 48).0, 0x180);
                state.position = IVec3::new(0, Q12(e).mul(-12000) + 10000, -5000);
                state.fade = 0x1000 - e;
                state.scale = e;
            } else if u == 48 {
                state.position.y = -2000;
                state.fade = 0;
                state.scale = 0x1000;
            }
        }
    }
}

impl PhaseState {
    /// Returns the knight's view-space rotation in Bevy view axes.
    ///
    /// Native rotations convert to Bevy by conjugating with the Y and Z flip:
    /// angles about Y and Z change sign, and direction bases flip Y and Z.
    pub(super) fn rotation(&self) -> Quat {
        let primary = match &self.facing {
            Facing::Euler(angles) => euler_yxz(*angles),
            Facing::Away(center) => basis(self.position - *center),
            Facing::Along(direction) => basis(*direction),
        };
        let secondary = euler_yxz(self.secondary);
        let radians = self.secondary.as_vec3() * Angle::RADIANS_PER_UNIT;
        // The model root turns Y first, then X, then Z: Rz * Rx * Ry for column vectors.
        let root = Quat::from_rotation_z(-radians.z)
            * Quat::from_rotation_x(radians.x)
            * Quat::from_rotation_y(-radians.y);
        primary * secondary * root
    }
}

/// Returns the Bevy rotation of the native basis whose Z axis follows `direction`.
///
/// The X axis is `normalize(d.z, 0, -d.x)` and Y is `Z x X`; a degenerate
/// direction keeps the identity.
fn basis(direction: IVec3) -> Quat {
    direction_basis(direction.as_vec3())
        .map(|native| from_native_matrix(&native))
        .unwrap_or(Quat::IDENTITY)
}
