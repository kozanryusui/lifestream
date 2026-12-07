//! Builds Bahamut ZERO's sky flashes and the impact wave, streaks and explosions at frame 0.
//!
//! | Main ages | Element | Placement |
//! | --- | --- | --- |
//! | 595..=604 | `KIRA_1` flash | Camera-local native `(0, -592, 4096)`, rolling. |
//! | 610..=654 | `TERA_1` sky flash | Camera-local native `(0, -592, 4096)`. |
//! | 666..=680 | `TERA_1` impact flash | Camera-facing at frame 0. |
//! | 666..=754 | `EXP2` ground wave | Frame 0, a ring surface whose rings rise and fall. |
//! | 666..=709 | 188 `LINE_1` streaks | Frame 0, each on a random direction, moving outward. |
//! | 665..=709 | 188 bomb sprites | Camera-facing on frame 0's ground plane, on growing circles. |
//!
//! Camera-local native `(x, y, z)` converts to Bevy camera-local
//! `(x, -y, -z)` at 0.01. Each element draws on its birth tick with age zero.
//!
//! # Ground wave
//!
//! The wave has 33 rings of 16 vertices. Ring `r` has native radius `256 * r`,
//! and ring 32 has radius `0x1fc0`; vertex `j` sits at angle `j / 16` turn,
//! native `(R * sin, y, -R * cos)`. Each ring keeps a height `h` and a velocity
//! `v` in native units times `0x400`. The first update sets
//! `v = -c * 160000 >> 12` with `c = sin(r * 32 + 0x400)`, the Q12 cosine of the
//! ring's angle `r * 32`. Every update then adds `v` to `h`, clamps `h` to at
//! most zero, sets native `y = h >> 10` and adds
//! `1500 + (ease(c, -0x3c0) * 5000 >> 12)` to `v`.
//!
//! Rings within 500 native units of the ground mix their gray `0x80` color
//! toward the current packed tint, which is black, by `1 + y / 500`; higher
//! rings keep the gray. The additive texture therefore shows only where the
//! rings rise. Quad `(r, j)` maps U from `j * 255 >> 3` to `(j + 1) * 255 >> 3`,
//! folded back over the second half turn, and V from `8 * r` to
//! `2 * min(4 * r + 4, 127)`. The surface scales from Q12 `0x1000` toward
//! `0x3000` by `(age * 0x1000 / 89) << 1`.

use super::{ease_q12, FRAME};
use crate::native::world;
use crate::random::rand15;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{FrameMesh, FrameQuad, FrameVertices},
    recipe::{
        EffectAnchor, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId,
    },
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Identifies the rolling sky flash.
pub(super) const KIRA_1: MeshAssetId = MeshAssetId(19);
/// Identifies the impact streak.
pub(super) const LINE_1: MeshAssetId = MeshAssetId(20);
/// Identifies the generated ground wave.
pub(super) const EXP2: MeshAssetId = MeshAssetId(21);
/// Identifies the ground wave image.
pub(super) const EXP2_IMAGE: TextureAssetId = TextureAssetId(4);
/// Identifies the bomb sprite bank.
pub(super) const BOMB: SpriteAssetId = SpriteAssetId(4);

/// Defines the sky flash point: native camera-local `(0, -592, 4096)` as Bevy camera-local units.
const SKY_POINT: Vec3 = Vec3::new(0.0, 5.92, -40.96);

/// Defines the first main age of the drawn `KIRA_1` flash; it starts at 585 and waits ten ticks.
pub(super) const KIRA_AGE: u32 = 595;

/// Defines the main age of the sky `TERA_1` flash.
pub(super) const SKY_FLASH_AGE: u32 = 610;

/// Defines the first main age of the bomb sprites.
pub(super) const BOMB_AGE: u32 = 665;

/// Defines the first main age of the streaks, the ground wave and the impact flash.
pub(super) const WAVE_AGE: u32 = 666;

/// Defines the number of ground wave updates.
const WAVE_TICKS: i32 = 89;

/// Defines the number of ticks that start streaks or bomb sprites.
const EMIT_TICKS: u32 = 30;

/// Builds the rolling `KIRA_1` flash over its ten drawn ages, emitter ages 10..=19.
///
/// Q12 scale grows by `(age - 10) * 0x1000 / 5 * 0x400 >> 12` over 10..=14
/// and shrinks by `(0x1000 - (age - 15) * 0x1000 / 5) * 0x400 >> 12` over
/// 15..=19. The native roll is `(age * 0x1000 / 10) * 0x600 >> 12`.
pub(super) fn kira() -> MeshRecipe {
    let samples = (10..20)
        .map(|age: i32| {
            let scale = if age < 15 {
                Q12::ratio(age - 10, 5).mul(0x400)
            } else {
                Q12(0x1000 - Q12::ratio(age - 15, 5).0).mul(0x400)
            };
            MeshSample {
                transform: Transform {
                    translation: SKY_POINT,
                    rotation: euler_yxz(IVec3::new(0, 0, Q12::ratio(age, 10).mul(0x600))),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: KIRA_1,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Eye),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-local `TERA_1` sky flash over 45 ticks.
///
/// Q12 scale is `0x10 + (ease(age / 45, -0x2f0) * 0x3e0 >> 12)`.
pub(super) fn sky_flash(mesh: MeshAssetId) -> MeshRecipe {
    let samples = (0..45)
        .map(|age: i32| MeshSample {
            transform: Transform {
                translation: SKY_POINT,
                scale: Vec3::splat(
                    Q12(0x10 + Q12(ease_q12(Q12::ratio(age, 45).0, -0x2f0)).mul(0x3e0)).to_f32(),
                ),
                ..Transform::IDENTITY
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Eye),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing `TERA_1` impact flash at frame 0 over 15 ticks.
///
/// Q12 scale grows by `age * 0x1000 / 15`. The native fade is zero for five
/// ticks and rises by `(age - 5) / 10`, so the flash fades out.
pub(super) fn flash(mesh: MeshAssetId) -> MeshRecipe {
    let samples = (0..15)
        .map(|age: i32| MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12::ratio(age, 15).to_f32())),
            opacity: 1.0 - Q12::ratio((age - 5).max(0), 10).to_f32(),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the ground wave clip at frame 0 over its 89 updates.
///
/// The sample's shape weight selects the wave frame of the same age.
pub(super) fn wave() -> MeshRecipe {
    let samples = (0..WAVE_TICKS)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                Q12(Q12::ratio(age, WAVE_TICKS).mul(0x2000) + 0x1000).to_f32(),
            )),
            shape: age as f32,
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        texture: MeshTexture::Image(EXP2_IMAGE),
        mesh: EXP2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the ground wave's quads and its 89 frames of ring heights and colors.
pub(super) fn wave_frames() -> Result<FrameMesh> {
    const RINGS: usize = 33;
    const SECTORS: usize = 16;
    let q12 =
        |angle: i32, wave: fn(f32) -> f32| Q12::from_f32_trunc(wave(Angle(angle).radians())).0;
    let cosines: Vec<i32> = (0..RINGS as i32)
        .map(|ring| q12(ring * 32 + 0x400, f32::sin))
        .collect();
    let mut heights = [0_i32; RINGS];
    let mut velocities: Vec<i32> = cosines.iter().map(|c| -Q12(*c).mul(160000)).collect();
    let mut frames = Vec::with_capacity(WAVE_TICKS as usize);
    for _ in 0..WAVE_TICKS {
        let mut positions = Vec::with_capacity(RINGS * SECTORS);
        let mut colors = Vec::with_capacity(RINGS * SECTORS);
        for (ring, ((height, velocity), cosine)) in heights
            .iter_mut()
            .zip(velocities.iter_mut())
            .zip(&cosines)
            .enumerate()
        {
            *height = (*height + *velocity).min(0);
            let y = *height >> 10;
            *velocity += 1500 + Q12(ease_q12(*cosine, -0x3c0)).mul(5000);
            // Rings near the ground mix toward black; raw gray 0x80 keeps full color.
            let weight = if -y < 500 {
                Q12::ratio(y, 500).0 + 0x1000
            } else {
                0
            };
            let gray = Q12(weight).complement().mul(0x80);
            let color = Vec4::new(1.0, 1.0, 1.0, 0.0) * color::modulation(gray) + Vec4::W;
            let radius = if ring < 32 { ring as i32 * 256 } else { 0x1fc0 };
            for sector in 0..SECTORS as i32 {
                let angle = Q12::ratio(sector, 16).0;
                let (x, z) = (
                    Q12(q12(angle, f32::sin)).mul(radius),
                    Q12(q12(angle, f32::cos)).mul(-radius),
                );
                positions.push(world(IVec3::new(x, y, z)));
                colors.push(color);
            }
        }
        frames.push(FrameVertices {
            positions,
            colors,
            uvs: None,
        });
    }
    let mut quads = Vec::with_capacity((RINGS - 1) * SECTORS);
    for ring in 0..RINGS - 1 {
        let top = ring as f32 * 8.0;
        let bottom = (ring * 4 + 4).min(127) as f32 * 2.0;
        for sector in 0..SECTORS {
            let (left, right) = if sector < 8 {
                ((sector * 255) >> 3, ((sector + 1) * 255) >> 3)
            } else {
                (((16 - sector) * 255) >> 3, ((15 - sector) * 255) >> 3)
            };
            let next = (sector + 1) % SECTORS;
            // Texel centers of a 256-pixel image.
            let uv = |u: usize, v: f32| Vec2::new((u as f32 + 0.5) / 256.0, (v + 0.5) / 256.0);
            quads.push(FrameQuad {
                vertices: [
                    ring * SECTORS + sector,
                    ring * SECTORS + next,
                    (ring + 1) * SECTORS + sector,
                    (ring + 1) * SECTORS + next,
                ],
                uvs: [
                    uv(left, top),
                    uv(right, top),
                    uv(left, bottom),
                    uv(right, bottom),
                ],
            });
        }
    }
    Ok(FrameMesh { quads, frames })
}

/// Returns the birth count of an emitter age for the streak and bomb emitters.
///
/// The Q8 rate is `0xa00 + ((e * 0x1000 / 30) * -0x800 >> 12)`; the emitter
/// starts `(((rate * e) & 0xff) + rate) >> 8` births, 188 over 30 ages.
fn births(emitter: u32) -> u32 {
    let emitter = emitter as i32;
    let rate = 0xa00 + Q12::ratio(emitter, 30).mul(-0x800);
    ((((rate * emitter) & 0xff) + rate) >> 8) as u32
}

/// Returns the streaks born at a main age over 666..=695.
///
/// Each streak takes native Euler angles `((-rand) & 0x3ff, rand & 0xfff, 0)`
/// and a speed of `800..1000` native units per tick. Over its 15 ages it sits
/// at native local Z `2000 + speed * age` along its turned axis with Z scale
/// `age * 0x1000 / 15`. The native fade is zero for ten ticks and rises by
/// `(age - 10) / 5`, so the streak fades out.
pub(super) fn streaks(age: u32, random: &mut SmallRng) -> Vec<MeshRecipe> {
    let Some(emitter) = age
        .checked_sub(WAVE_AGE)
        .filter(|emitter| *emitter < EMIT_TICKS)
    else {
        return Vec::new();
    };
    (0..births(emitter))
        .map(|_| {
            let pitch = (-rand15(random)) & 0x3ff;
            let yaw = random.random_range(0..0x1000);
            let speed = random.random_range(0..200) + 800;
            let rotation = euler_yxz(IVec3::new(pitch, yaw, 0));
            let samples = (0..15)
                .map(|age: i32| MeshSample {
                    // Native local Z converts to Bevy local -Z at 0.01 before the turn.
                    transform: Transform {
                        translation: rotation
                            * Vec3::new(0.0, 0.0, -((2000 + speed * age) as f32) * BATTLE_SCALE),
                        rotation,
                        scale: Vec3::new(1.0, 1.0, Q12::ratio(age, 15).to_f32()),
                    },
                    opacity: 1.0 - Q12::ratio((age - 10).max(0), 5).to_f32(),
                    ..MeshSample::IDENTITY
                })
                .collect::<Vec<_>>();
            MeshRecipe {
                mesh: LINE_1,
                anchor: FRAME,
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }
        })
        .collect()
}

/// Returns the bomb sprites born at a main age over 665..=694.
///
/// Each bomb sits on frame 0's ground plane at native `(R * sin(a), 0, R * cos(a))`
/// with a random angle `a` and `R = (e * 0x1000 / 30) * 10000 >> 12` for
/// emitter age `e`. It draws the 16 groups in order, one per tick, at Q12
/// scale `0x1000..0x1600`. The bomb renderer places quad corners at 32 native
/// units per table unit, four times an ordinary sprite table, so the sprite
/// scale gains a factor of four. Raw gray `0x80` doubles to full color.
pub(super) fn bombs(age: u32, random: &mut SmallRng) -> Vec<SpriteRecipe> {
    let Some(emitter) = age
        .checked_sub(BOMB_AGE)
        .filter(|emitter| *emitter < EMIT_TICKS)
    else {
        return Vec::new();
    };
    let radius = Q12::ratio(emitter as i32, 30).mul(10000);
    (0..births(emitter))
        .map(|_| {
            let angle = random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            let scale = random.random_range(0..0x600) + 0x1000;
            let (x, z) = (
                Q12::from_f32_trunc(angle.sin()).mul(radius),
                Q12::from_f32_trunc(angle.cos()).mul(radius),
            );
            SpriteRecipe {
                assets: SpriteChoice::Fixed(BOMB),
                playback: SpritePlayback::Bank,
                // Native (x, 0, z) converts to Bevy (x, 0, -z) at 0.01.
                anchor: EffectAnchor::frame(0, world(IVec3::new(x, 0, z))),
                scale: SpriteScale::uniform(4.0 * Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            }
        })
        .collect()
}
