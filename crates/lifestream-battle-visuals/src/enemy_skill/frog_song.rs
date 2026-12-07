//! Defines Frog Song's frogs and circling notes around the recipient.
//!
//! [`FrogSong`] plays the effect on the first result recipient. Its radius
//! `r = min(extent + 224, 1266)` native units sets the frog area and both sprite
//! scales. Frogs stand still at random points in a box around the recipient and
//! play their twelve groups once. Notes circle the recipient's first attachment
//! point while their radius grows. The circle stands upright: its horizontal
//! axis is perpendicular to the direction from the point to the camera, and
//! camera pitch does not tilt it.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x9b` at the recipients' center and saves the recipient's first attachment point. |
//! | 1..=20 | Starts a note for 13 frames on each age. |
//! | 17 | Plays sound `0x134` at the saved point. |
//! | 18..=53 | Starts four frogs for 12 frames on each age. |
//! | 30 | Reveals every result. |
//! | 65 | Returns after the last frogs end on age 64. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, RadialSample, SoundPlacement, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

const CROAK_SOUND: u16 = 0x134;

/// Declares the frog and note sprite banks and the dispatch entry.
pub(crate) static FROG_SONG: EffectScript = EffectScript {
    name: "frog-song",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/kaeru.s",
            SpriteTextures::Single("ff7/data/battle/kaeru_1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/onpu1.s",
            SpriteTextures::Single("ff7/data/battle/blue/kaeru/onpu1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&FrogSong {
        radius: 0,
        height: 0.0,
    }),
};

/// Plays the frogs and notes around the first recipient, then reveals every result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct FrogSong {
    /// Effect radius `r` in native units, captured on age 0.
    radius: i32,
    /// Height of the saved point above the ground in Bevy world units, captured on age 0.
    height: f32,
}

/// Defines the recipient branch that owns the saved center.
const RECIPIENT: usize = 0;

/// Defines the slot of the recipient's first attachment point.
const CENTER: usize = 0;

/// Defines the first and last ages that start notes.
const NOTE_AGES: (u32, u32) = (1, 20);

/// Defines the note display duration in battle frames: notes draw ages 0..=12.
const NOTE_TICKS: usize = 13;

/// Defines the first and last ages that start four frogs.
const FROG_AGES: (u32, u32) = (18, 53);

/// Defines the frogs started on each frog age.
const FROGS: u16 = 4;

/// Defines the age of the second sound.
const CROAK_AGE: u32 = 17;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 30;

/// Defines the return age: the frogs started on age 53 draw through age 64.
const RETURN_AGE: u32 = 65;

/// Defines the note angle step in native units of `0x1000` per turn.
const NOTE_SPIN: i32 = 0x60;

/// Returns the note colors: native RGB 128 on ages 0..=8, then `128 - (age - 8) * 32`.
///
/// Sprite rendering doubles native channels below 128, so 96, 64 and 32 display as
/// 192, 128 and 64 of 255.
const fn note_colors() -> [Vec4; NOTE_TICKS] {
    let mut colors = [Vec4::ONE; NOTE_TICKS];
    let mut age = 9;
    while age < NOTE_TICKS {
        let intensity = color::modulation(128 - (age as i32 - 8) * 32);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the note colors in note age order.
static NOTE_COLORS: [Vec4; NOTE_TICKS] = note_colors();

impl FrogSong {
    /// Builds the four frogs started on a frog age.
    fn frogs(&self) -> EffectOperation {
        // The frog scale is trunc(r * 4096 / 450) in Q12; each frog multiplies it by
        // ((random & 0xfff) + 0x800) / 0x1000, which lies in 0.5..1.5.
        let scale = Q12::ratio(self.radius, 450).to_f32();
        // X and Z lie in center - r ..= center + r - 1. Native Y lies in
        // -(2 * |y| - 1) ..= 0 above the ground, which is -height..height around the
        // saved point.
        let height = self.height;
        let reach = self.radius as f32 * BATTLE_SCALE;
        let near = (self.radius - 1) as f32 * BATTLE_SCALE;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                anchor: EffectAnchor::saved(CENTER).unshifted(),
                scale: SpriteScale::UniformRange {
                    min: scale * 0.5,
                    max: scale * 1.5,
                },
                ..SpriteRecipe::DEFAULT
            },
            count: FROGS,
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::BoxRange {
                    min: Vec3::new(-reach, -height, -reach),
                    max: Vec3::new(near, height, near),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds the note started on `age`, with its circle path in the upright camera-facing plane.
    fn note(&self, age: u32) -> EffectOperation {
        // Each note starts at angle (7 - (age & 7)) * 0x200 and radius r >> 2. Both
        // grow after each draw: the angle by 0x60 and the radius by r >> 2.
        let start = (7 - (age & 7) as i32) * 0x200;
        let step = self.radius >> 2;
        let samples = (0..NOTE_TICKS as i32)
            .map(|note| {
                let angle = Angle(start + NOTE_SPIN * note).radians();
                let radius = (step * (note + 1)) as f32 * BATTLE_SCALE;
                // Native Z rotation turns (0, -radius, 0) to (radius sin, -radius cos, 0) in the
                // yaw-only basis; Bevy negates Y, so the path is (sin, cos) * radius in the upright plane.
                SpriteSample {
                    offset: Vec2::new(angle.sin(), angle.cos()) * radius,
                    scale: Vec2::ONE,
                    roll: 0.0,
                    radial: RadialSample::Offset { distance: 0.0 },
                }
            })
            .collect::<Vec<_>>();
        // The note scale is trunc(r * 4096 / 1500) in Q12.
        let scale = Q12::ratio(self.radius, 1500).to_f32();
        EffectOperation::Sprite(SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: NOTE_TICKS as u16,
            },
            color: SpriteColor::Steps(&NOTE_COLORS),
            anchor: EffectAnchor::saved(CENTER).unshifted(),
            scale: SpriteScale::uniform(scale),
            // The circle stands upright and turns only with the camera's position around the center.
            track: Some(Arc::new(SpriteTrack {
                plane: TrackPlane::Upright,
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            })),
            ..SpriteRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for FrogSong {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let recipient = context
                .recipient_points
                .get(RECIPIENT)
                .cloned()
                .flatten()
                .context("frog song requires the recipient's attachment")?;
            // Native radius min(size + 224, 1266); the extent converts back from Bevy units.
            self.radius = ((recipient.extent / BATTLE_SCALE) as i32 + 224).min(1266);
            self.height = recipient.position.y.max(0.0);
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x9b,
                    placement: SoundPlacement::Recipients,
                }))?;
            context
                .branch(Some(RECIPIENT), 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
        }
        let operations = [
            (age == CROAK_AGE).then(|| {
                EffectOperation::sound(SoundRecipe::at(CROAK_SOUND, EffectAnchor::saved(CENTER)))
            }),
            (NOTE_AGES.0..=NOTE_AGES.1)
                .contains(&age)
                .then(|| self.note(age)),
            (FROG_AGES.0..=FROG_AGES.1)
                .contains(&age)
                .then(|| self.frogs()),
        ];
        let mut branch = context.branch(Some(RECIPIENT), 0);
        branch.start_all(operations.into_iter().flatten())?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
