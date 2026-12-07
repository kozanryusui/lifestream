//! Defines L4 Suicide (`blue/lv4jibak`), a winding ground tube from the acting actor to each recipient.
//!
//! [`LevelFourSuicide`] starts a branch per recipient, one frame apart. Each
//! branch builds a path on the ground from the acting actor toward its
//! recipient, draws it as a thin tube that the effect consumes from the
//! acting actor's end, then bursts sprites at the recipient.
//!
//! # Branch timeline
//!
//! `N` is the number of path segments and `T = 11 + N`.
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=7 | Draws the tube with raw gray `age * 6`. |
//! | 8..=11 | Draws the tube with raw gray `0x30`. |
//! | 11..=T - 1 | Draws the tube from point `age - 11` (point 0 on age 11) and 40 triangles around that point. |
//! | T | Plays sound `0xfa` at the recipient. |
//! | T + 1..=T + 4 | Starts two `LV4JIBA` sprites around the recipient. |
//! | T + 10 | Reveals the recipient's result. |
//! | T + 17 | Ends the branch. |
//!
//! Sound `0x116` plays at the recipients on age 0. The root returns after the
//! last branch and its sprites end.
//!
//! # Path
//!
//! Points lie at native Y 0. The path starts at the acting actor's first
//! attachment X/Z, which the first branch captures for every branch. With the
//! horizontal unit vector `d` toward the recipient's first attachment, the
//! perpendicular `p` is `(d.z, 0, -d.x)` or `(-d.z, 0, d.x)`. A random draw
//! `u` selects the side (`u & 1`), the step `s = 200 + u % 140`, the amplitude
//! `a = r / 3 + u % (r / 3)` and the phase step `q = 0x1000 / (16 + u % 12)`,
//! where `r = min(extent + 224, 1266)` native units.
//! `N = min(trunc(distance / s) + 1, 32)`. Point `k` lies at
//! `base_k + p * (sin(k * q) * a >> 12) >> 12`, with `base_k = start + k * (d * s >> 12)`.
//!
//! # Tube and triangles
//!
//! Section `k` is a square of native radius 26 around point `k`, turned by the
//! shortest arc from native `(0, 0, -1)` to the direction from point `k - 1`
//! to point `k`; section 0 takes section 1's turn. Flat additive quads join
//! consecutive sections; a quad draws when the summed view depth of its two
//! sections is in front of the camera. Each triangle has the corners
//! `P + v * l >> 12`, `P + w * (l >> 3) >> 12` and `P` with raw colors
//! `(10, 3, 2)`, the bits `(v.x & 0x3f, v.x >> 8 & 0x1f, v.x >> 16 & 0x1f)` of
//! the Q12 vector and `(36, 14, 14)`. `v` is a random upward unit vector,
//! `w` is the unit vector of `(-v.z - v.y, v.x - v.z, v.x + v.y)` before
//! normalization, and `l` is `400..=579`. The triangles draw Gouraud and additive.
//!
//! # Sprites
//!
//! A sprite starts within native `[-r, r - 1]` of the recipient's first
//! attachment per axis. Its Q12 scale is `(r * 0x1000 / 300) * ((random & 0xfff) + 0x800) >> 12`;
//! it draws groups 0..=11 and moves native `scale >> 3` units toward the camera.
//! Sines are the Q12 sine of an angle with `0x1000` units per turn, truncated toward zero.

use super::tube::ring;
use crate::native::{native, word, world_float, wrap};
use crate::random::rand15;

use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, QuadTrailBuilder, QuadTrailFrame,
        QuadTrailRecipe, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpritePlayback,
        SpriteRecipe, SpriteScale, TrailQuad, TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the burst sprite bank and the dispatch entry.
pub(crate) static LEVEL_FOUR_SUICIDE: EffectScript = EffectScript {
    name: "level-four-suicide",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/lv4jiba.s",
        SpriteTextures::Single("ff7/data/battle/lv4ji_1.tex"),
        SpriteFrames::Range {
            start: 0,
            end: SPRITE_TICKS,
        },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&LevelFourSuicide {
        start: None,
        ends: [None; 10],
    }),
};

/// Plays a path branch for each recipient, one frame apart.
///
/// Action bindings must supply the acting actor's first attachment and each
/// recipient's first attachment.
#[derive(Clone)]
struct LevelFourSuicide {
    /// Path start in native units at Y 0, captured by the first branch.
    start: Option<IVec3>,
    /// Branch age `T` of each recipient branch, set on its age 0.
    ends: [Option<u32>; 10],
}

/// Defines the recipient branch spacing in battle frames.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Identifies the placement frame: world axes at the invocation position on the ground.
const FRAME: usize = 0;

/// Defines the sprite display duration in battle frames: groups 0..=11.
const SPRITE_TICKS: usize = 12;

/// Defines the triangles drawn on each frame.
const TRIANGLES: usize = 40;

/// Defines the section radius in Bevy world units: native 26.
const RADIUS: f32 = 26.0 * BATTLE_SCALE;

/// Defines the maximum path segments.
const MAX_SEGMENTS: i32 = 32;

/// Draws a branch's tube and triangles from birth-computed points.
#[derive(Debug)]
struct Tube {
    /// Path point offsets from the frame origin in Bevy world units, `N + 1` entries.
    points: Vec<Vec3>,
    /// Section directions in Bevy axes, one per point; section 0 takes section 1's direction.
    directions: Vec<Vec3>,
    /// Triangle corners and raw colors per drawn frame from branch age 11.
    triangles: Vec<Vec<([Vec3; 3], [[u8; 3]; 3])>>,
}

impl QuadTrailBuilder for Tube {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age);
        let segments = self.points.len().saturating_sub(1);
        let cursor = age.saturating_sub(11);
        if cursor >= segments {
            return Ok(false);
        }
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let gray = if age <= 7 { (age * 6) as u8 } else { 0x30 };
        // View depth along the camera's forward axis; absent views keep every quad.
        let depth = |point: Vec3| {
            frame.view.as_ref().map_or(1.0, |view| {
                (point - view.translation).dot(view.rotation * Vec3::NEG_Z)
            })
        };
        let section = |index: usize| -> Option<(f32, [TrailVertex; 4])> {
            let point = origin.position + *self.points.get(index)?;
            let direction = *self.directions.get(index)?;
            Some((depth(point), ring(point, direction, RADIUS, [gray; 3])))
        };
        let Some(mut previous) = section(cursor) else {
            return Ok(false);
        };
        for index in cursor + 1..=segments {
            let Some(current) = section(index) else {
                break;
            };
            if previous.0 + current.0 >= 0.0 {
                TrailQuad::strip(&previous.1, &current.1, true, quads);
            }
            previous = current;
        }
        if age >= 11 {
            for (corners, colors) in self.triangles.get(age - 11).into_iter().flatten() {
                let [a, b, c] = corners.map(|corner| origin.position + corner);
                let [first, second, third] = *colors;
                // The third corner repeats so the second strip triangle is empty.
                quads.push(TrailQuad([
                    TrailVertex::raw(a, first),
                    TrailVertex::raw(b, second),
                    TrailVertex::raw(c, third),
                    TrailVertex::raw(c, third),
                ]));
            }
        }
        Ok(true)
    }
}

impl LevelFourSuicide {
    /// Builds the tube operation and returns it with `T` for recipient `recipient`.
    fn tube(
        &self,
        context: &mut EffectContext,
        recipient: usize,
    ) -> Result<(EffectOperation, u32)> {
        let start = self
            .start
            .context("level four suicide requires the path start")?;
        let point = context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .context("level four suicide requires each recipient's attachment")?;
        let radius = ((point.extent / BATTLE_SCALE) as i32 + 224).min(1266);
        let target = native(point.position);
        let difference = IVec3::new(target.x - start.x, 0, target.z - start.z);
        let u = rand15(&mut context.random);
        let side = if u & 1 == 0 {
            IVec3::new(difference.z, 0, -difference.x)
        } else {
            IVec3::new(-difference.z, 0, difference.x)
        };
        let (direction, squared) = normalize_exact(difference);
        let (side, _) = normalize_exact(side);
        let distance = (squared as f32).sqrt() as i32;
        let step = u % 0x8c + 200;
        let third = (radius / 3).max(1);
        let amplitude = radius / 3 + u % third;
        let phase_step = 0x1000 / (u % 12 + 16);
        let velocity = Q12Vec3(direction).scale(step);
        let segments = (distance / step + 1).min(MAX_SEGMENTS);
        let mut base = start;
        let mut phase = phase_step;
        let mut natives = vec![start];
        for _ in 0..segments {
            base = wrap(base + velocity);
            let swing = Trig::DegreesTruncShifted.sin(Angle(phase)).mul(amplitude);
            let offset = Q12Vec3(side).scale(swing);
            natives.push(IVec3::new(
                word(base.x + offset.x),
                0,
                word(base.z + offset.z),
            ));
            phase += phase_step;
        }
        let center = native(context.origin).with_y(0);
        let points: Vec<Vec3> = natives
            .iter()
            .map(|point| world_float(*point) - world_float(center))
            .collect();
        let mut directions: Vec<Vec3> = natives
            .windows(2)
            .map(|pair| match pair {
                [older, newer] => world_float(normalize_exact(*newer - *older).0),
                _ => Vec3::ZERO,
            })
            .collect();
        let first = directions.first().cloned().unwrap_or(Vec3::Z);
        directions.insert(0, first);
        let mut triangles = Vec::with_capacity(segments as usize);
        for cursor in 0..segments as usize {
            let point = natives.get(cursor).cloned().unwrap_or(start);
            let mut frame = Vec::with_capacity(TRIANGLES);
            for _ in 0..TRIANGLES {
                let raw = IVec3::new(
                    context.random.random_range(0..0x1000) - 0x800,
                    -context.random.random_range(0..0x800),
                    context.random.random_range(0..0x1000) - 0x800,
                );
                let cross = IVec3::new(-raw.z - raw.y, raw.x - raw.z, raw.x + raw.y);
                let (outer, _) = normalize_exact(raw);
                let (inner, _) = normalize_exact(cross);
                let length = context.random.random_range(0..0xb4) + 400;
                let a = point + Q12Vec3(outer).scale(length);
                let b = point + Q12Vec3(inner).scale(length >> 3);
                let bits = outer.x as u32;
                let middle = [
                    (bits & 0x3f) as u8,
                    ((bits >> 8) & 0x1f) as u8,
                    ((bits >> 16) & 0x1f) as u8,
                ];
                frame.push((
                    [a, b, point].map(|corner| world_float(corner) - world_float(center)),
                    [[10, 3, 2], middle, [36, 14, 14]],
                ));
            }
            triangles.push(frame);
        }
        // The tube draws through branch age 10 + N; the trail ends on age 11 + N.
        let frames = (segments as u16 + 12).clamp(1, 4096);
        let operation = EffectOperation::QuadTrail(QuadTrailRecipe::new(
            vec![EffectAnchor::frame(FRAME, Vec3::ZERO)],
            1,
            frames,
            Arc::new(Tube {
                points,
                directions,
                triangles,
            }),
        ));
        Ok((operation, 11 + segments as u32))
    }

    /// Builds a burst sprite around the recipient's first attachment.
    fn sprite(&self, context: &mut EffectContext, recipient: usize) -> Result<EffectOperation> {
        let point = context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .context("level four suicide requires each recipient's attachment")?;
        let radius = ((point.extent / BATTLE_SCALE) as i32 + 224).min(1266);
        let center = native(context.origin).with_y(0);
        let target = native(point.position);
        let offset = IVec3::new(
            context.random.random_range(0..2 * radius) - radius,
            context.random.random_range(0..2 * radius) - radius,
            context.random.random_range(0..2 * radius) - radius,
        );
        let scale = Q12::ratio(radius, 300).mul(context.random.random_range(0..0x1000) + 0x800);
        let position = world_float(wrap(target + offset)) - world_float(center);
        Ok(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                playback: SpritePlayback::Bank,
                anchor: EffectAnchor {
                    // The sprite moves native `scale >> 3` units toward the camera along its view ray.
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::frame(FRAME, Vec3::ZERO)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: position },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(vec![position; SPRITE_TICKS].into()),
            ..ParticleRecipe::DEFAULT
        }))
    }
}

impl EffectBehavior for LevelFourSuicide {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let source = context
                .source
                .as_ref()
                .context("level four suicide requires the acting actor")?;
            // The first branch captures the start X/Z and forces native Y to zero.
            self.start = Some(native(source.position).with_y(0));
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe {
                sound: 0x116,
                placement: SoundPlacement::Recipients,
            }))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                // A frame that faces world +Z keeps world axes.
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let slot = self
                .ends
                .get(recipient)
                .cloned()
                .context("level four suicide supports at most ten recipients")?;
            if age == 0 {
                let (operation, end) = self.tube(context, recipient)?;
                if let Some(slot) = self.ends.get_mut(recipient) {
                    *slot = Some(end);
                }
                context.branch(None, 0).start(operation)?;
                continue;
            }
            let Some(end) = slot else {
                continue;
            };
            if age == end {
                let point = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("level four suicide requires each recipient's attachment")?;
                let center = native(context.origin).with_y(0);
                let offset = world_float(native(point.position)) - world_float(center);
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0xfa,
                        EffectAnchor::frame(FRAME, offset),
                    )))?;
            }
            if (end + 1..=end + 4).contains(&age) {
                for _ in 0..2 {
                    let operation = self.sprite(context, recipient)?;
                    context.branch(None, 0).start(operation)?;
                }
            }
            if age == end + 10 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        // The last sprites start on T + 4 and draw through T + 15; branches end on T + 17.
        let longest = self.ends.iter().flatten().max().cloned().unwrap_or(0);
        let done = context.recipients_done(&SPACING, longest + 17)?
            && self
                .ends
                .iter()
                .take(context.recipients)
                .all(Option::is_some);
        Ok(Flow::until(done))
    }
}
