//! Composes the rider model, its shadow and the snow spray.
//!
//! The body matrix combines the body tilt, the heading and a quarter turn.
//! Each bone turns by `pre * Rz * Rx * Ry * post` of its pose angles and
//! inherits the rotation of its rotation parent; its offset of `length / 8`
//! along Z adds to its position parent's position. Model parts take the
//! rotation of one bone and the position of another.
//!
//! The matrix products follow the game: the body matrix is built for row
//! vectors, but the bone code applies it to column vectors. The products
//! below keep that order, so the rider looks as in the game.
//!
//! # Coordinate space
//!
//! Positions use world units relative to the course origin, Y pointing
//! down. Bone lengths use world units times 8; the root offset of a pose
//! uses world units times 16.

use super::{
    draw::{ModelDraw, ModelKind, Spray},
    SnowboardSim,
};
use crate::{data, tables::NO_SPRAY};
use lifestream_fixed::Q12;

use bevy::math::{Mat3, Vec3};

/// Root height correction of the root offset: `1031.0`.
const ROOT_DROP: f32 = 1031.0;
/// Story shadow TMD object.
const STORY_SHADOW: u16 = 0x110;
/// Gold Saucer shadow TMD object.
const GOLD_SHADOW: u16 = 0xad;
/// Spray sprite height above the board point in pixels.
const SPRAY_RISE: f32 = 36.0;
/// Spray sprite half size in pixels.
const SPRAY_HALF: f32 = 64.0;

/// Returns a matrix from row-major Q12 values.
fn q12_matrix(values: &[i16; 9]) -> Mat3 {
    Mat3::from_cols_array(&values.map(|value| Q12(i32::from(value)).to_f32())).transpose()
}

/// Returns the row-major Y rotation `[c 0 s; 0 1 0; -s 0 c]` of `angle`
/// radians.
fn rotation_y(angle: f32) -> Mat3 {
    let (s, c) = angle.sin_cos();
    Mat3::from_cols(Vec3::new(c, 0.0, -s), Vec3::Y, Vec3::new(s, 0.0, c))
}

/// Returns the tilt matrix of the body angles `x, lean, z`.
fn tilt_matrix(angles: [f32; 3]) -> Mat3 {
    let (s0, c0) = angles[0].sin_cos();
    let (s1, c1) = angles[1].sin_cos();
    let (s2, c2) = angles[2].sin_cos();
    Mat3::from_cols_array(&[
        s0 * s1 * s2 + c1 * c2,
        c2 * s0 * s1 - c1 * s2,
        c0 * s1,
        c0 * s2,
        c0 * c2,
        -s0,
        c1 * s0 * s2 - c2 * s1,
        c1 * c2 * s0 + s1 * s2,
        c0 * c1,
    ])
    .transpose()
}

impl SnowboardSim {
    /// Returns the body matrix: tilt, heading and the quarter turn of the
    /// rider model.
    fn body_matrix(&self) -> Mat3 {
        // The quarter turn rows: `[0 0 1; 0 1 0; -1 0 0]`.
        let quarter = Mat3::from_cols(Vec3::new(0.0, 0.0, -1.0), Vec3::Y, Vec3::X);
        tilt_matrix(self.body.tilt) * rotation_y(self.body.heading) * quarter
    }

    /// Adds the rider parts to the draw list.
    pub(crate) fn draw_rider(&mut self) {
        let world = self.body_matrix();
        let translation = Vec3::from(self.render_position());
        let rider = self.skeleton.rider;
        let bones = rider.bones;
        let mut rotations = Vec::with_capacity(bones.len());
        let mut positions = vec![Vec3::ZERO; bones.len()];
        for (index, bone) in bones.iter().enumerate() {
            let [x, y, z] = self.skeleton.angles.get(index).copied().unwrap_or([0.0; 3]);
            let (sz, cz) = z.sin_cos();
            let (sx, cx) = x.sin_cos();
            let (sy, cy) = y.sin_cos();
            let rz = Mat3::from_cols(Vec3::new(cz, sz, 0.0), Vec3::new(-sz, cz, 0.0), Vec3::Z);
            let rx = Mat3::from_cols(Vec3::X, Vec3::new(0.0, cx, sx), Vec3::new(0.0, -sx, cx));
            let ry = Mat3::from_cols(Vec3::new(cy, 0.0, -sy), Vec3::Y, Vec3::new(sy, 0.0, cy));
            rotations.push(q12_matrix(&bone.pre) * (rz * rx * ry) * q12_matrix(&bone.post));
        }
        for (index, bone) in bones.iter().enumerate() {
            let parent = usize::try_from(bone.rotation_parent)
                .ok()
                .filter(|parent| *parent < index);
            if let Some(parent) = parent {
                rotations[index] = rotations[parent] * rotations[index];
            }
            if bone.no_offset == 0 {
                let frame = rotations[index] * q12_matrix(&bone.offset_frame);
                positions[index] = frame * Vec3::new(0.0, 0.0, f32::from(bone.length) * 0.125);
            }
        }
        for (index, bone) in bones.iter().enumerate() {
            let parent = usize::try_from(bone.position_parent)
                .ok()
                .filter(|parent| *parent < index);
            if let Some(parent) = parent {
                let offset = positions[parent];
                positions[index] += offset;
            }
        }
        let mut root = world * Vec3::from(self.skeleton.root);
        root.y -= ROOT_DROP;
        let base = root * 0.0625 + translation;
        let flip = world * Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));
        // `Rx(pi)` in single precision: `cos = -1`, `sin = -8.742278e-8`.
        let (s, c) = std::f32::consts::PI.sin_cos();
        let turn = Mat3::from_cols(Vec3::X, Vec3::new(0.0, c, s), Vec3::new(0.0, -s, c));
        for part in rider.parts {
            let position = usize::try_from(part.position_bone)
                .ok()
                .and_then(|bone| positions.get(bone))
                .map_or(base, |position| flip * *position + base);
            let rotation = usize::try_from(part.rotation_bone)
                .ok()
                .and_then(|bone| rotations.get(bone))
                .copied()
                .unwrap_or(Mat3::IDENTITY);
            let Ok(object) = u16::try_from(part.object) else {
                continue;
            };
            self.frame_draw.models.push(ModelDraw {
                object,
                kind: ModelKind::from_raw(part.kind as u32, 0),
                param: 0,
                rotation: world * turn * rotation * turn,
                translation: position,
            });
        }
    }

    /// Shows or hides the board shadow by the height above the ground and
    /// adds it to the draw list.
    ///
    /// The shadow shows above the state's shadow height and hides when the
    /// rider lands.
    pub(crate) fn draw_shadow(&mut self) {
        let height = Q12((self.body.ground - self.body.position[1]) as i32).floor();
        if !self.shadow {
            let threshold = data::SHADOW_HEIGHTS
                .get(self.body.state.index())
                .copied()
                .unwrap_or(0);
            if threshold != 0 && i32::from(threshold) < height {
                self.shadow = true;
            }
        } else if height < 1 {
            self.shadow = false;
        }
        if !self.shadow {
            return;
        }
        let position = self.render_position();
        // The row-vector matrix `tilt * rotY(-heading)` turned into the
        // column form.
        let rotation =
            (tilt_matrix(self.body.tilt_target) * rotation_y(-self.body.heading)).transpose();
        let object = if self.run.story {
            STORY_SHADOW
        } else {
            GOLD_SHADOW
        };
        self.frame_draw.models.push(ModelDraw {
            object,
            kind: ModelKind::Ghost(true),
            param: 2,
            rotation,
            translation: Vec3::new(
                position[0],
                self.body.ground * 0.000_244_140_63 - self.origin[1] as f32,
                position[2],
            ),
        });
    }

    /// Adds the snow spray at the board when the rider rides fast on the
    /// ground; `running` advances the spray frame.
    pub(crate) fn draw_spray(&mut self, running: bool) {
        if !self.frame_draw.scene || self.body.air >= 3 || self.body.speed <= 0x7f {
            return;
        }
        let hidden = if self.run.story {
            self.track.attribute & 4 != 0
        } else {
            self.run
                .step(self.track.course, self.track.step)
                .is_some_and(|step| step.flags & NO_SPRAY != 0)
        };
        if hidden {
            return;
        }
        if running {
            self.spray_frame = self.spray_frame.wrapping_add(1);
        }
        let view =
            self.camera.to_view(self.render_position()) + Vec3::new(0.0, self.camera.lift, 0.0);
        if view.z <= 0.0 {
            return;
        }
        let scale = (super::camera::FIELD_OF_VIEW.to_radians() * 0.5).tan();
        let center = [
            320.0 + view.x / (view.z * scale) * 240.0,
            240.0 + view.y / (view.z * scale) * 240.0 - SPRAY_RISE,
        ];
        self.frame_draw.spray = Some(Spray {
            center,
            half_size: [SPRAY_HALF, SPRAY_HALF],
            gray: 0xff,
            frame: ((self.spray_frame >> 1) & 3) as usize,
        });
    }
}
