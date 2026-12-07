//! Defines TOBOE2, sound wave rings from the acting enemy and a burst of notes at each recipient.
//!
//! War Cry plays [`TOBOE2`](crate::enemy::toboe2::TOBOE2) (enemy effect `0x3d`). [`Toboe2`] runs a
//! branch for each result recipient, starting four ticks apart. The behavior moves the rings and
//! notes in native units and draws them each tick. `S` is the attacker's attachment selector 8 and
//! `T` the recipient's first attachment, both saved on branch age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=9 | Starts an `ONPA_11` ring at `S`. |
//! | 20 | Starts the 15-tick `HIKARI` flash at `T`. |
//! | 20..=27 | Starts two `ONPA1` notes at `T`. |
//! | 39 | Reveals the recipient's result. |
//! | 40 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x60` at the acting enemy.
//!
//! # Rings
//!
//! A ring moves by `trunc((T - S) / 20)` per axis after each of its 20 draws.
//! Its rotation is the direction basis of that step times native `Rx(0x400)`
//! and its Q12 scale starts at `0x800` and rises by 400 after each draw. It
//! draws with its source colors (control 0).
//!
//! # Flash and notes
//!
//! The flash sits at `T` in camera axes, turned by native `Rx(-0x400)`, at
//! Q12 scale `0x800 + 600 * age`. Its control `age * 0x100` keeps
//! `255 - 16 * age` of 255 of its source colors.
//!
//! A note starts at `T` with the native velocity `(0, 0, 160)` turned by
//! native Euler `(x, y, 0)` at random angles. Its Q12 scale is `0x1000`,
//! `0x1400`, `0x1800` or `0x1c00`. It draws the `ONPA1` group at gray
//! `128 - 10 * age`, then moves, for 12 ticks.

use super::frames::continued;
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares TOBOE2's ring and flash meshes, the note bank and its dispatch entry.
///
/// `ONPA1` uses packed palette `0x7808`, row 480 minus the palette origin
/// 480; its texture `TOBOE00` lies in the battle directory.
pub(crate) static TOBOE2: EffectScript = EffectScript {
    name: "toboe2",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                RING.0,
                "ff7/data/battle/special/toboe2/onpa_11.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                FLASH.0,
                "ff7/data/battle/special/toboe2/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            NOTE.0,
            "ff7/data/battle/special/toboe2/onpa1.s",
            SpriteTextures::Single("ff7/data/battle/toboe00.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `ONPA_11` ring mesh.
const RING: MeshAssetId = MeshAssetId(0);
/// Selects the `HIKARI` flash mesh.
const FLASH: MeshAssetId = MeshAssetId(1);
/// Selects the `ONPA1` note bank.
const NOTE: SpriteAssetId = SpriteAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;
/// Defines the number of ring draws.
const RING_TICKS: i32 = 20;
/// Defines the number of note draws.
const NOTE_TICKS: i32 = 12;
/// Defines the number of flash draws.
const FLASH_TICKS: i32 = 15;

/// Holds a moving ring or note.
#[derive(Clone)]
struct Mover {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Number of draws.
    age: i32,
    /// Continuity key of the ring mesh or the note sprite.
    key: u16,
}

/// Plays the rings, flashes, notes and result reveals.
#[derive(Clone)]
struct Toboe2 {
    /// Saved `S` and `T` per recipient, set on branch age 0.
    lines: Vec<Option<(IVec3, IVec3)>>,
    /// Live rings in birth order.
    rings: Vec<Mover>,
    /// Live notes in birth order.
    notes: Vec<Mover>,
    /// Continuity key of the next started ring or note.
    keys: u16,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Toboe2 = Toboe2 {
    lines: Vec::new(),
    rings: Vec::new(),
    notes: Vec::new(),
    keys: 0,
};

/// Builds the 15-tick flash at a native world position in camera axes.
fn flash(target: IVec3) -> EffectOperation {
    let samples: Vec<MeshSample> = (0..FLASH_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                scale: Vec3::splat(Q12(0x800 + 600 * age).to_f32()),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::inverse_level(age * 0x100)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(target)),
        mesh: FLASH,
        animation: MeshAnimation::Samples(Arc::from(samples)),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Toboe2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.lines = vec![None; context.recipients];
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            root.push(EffectOperation::sound(SoundRecipe::at(
                0x60,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let mut reveals = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(slot) = self.lines.get_mut(recipient) {
                    *slot = source
                        .zip(target)
                        .map(|(source, target)| (native(source), native(target)));
                }
            }
            if age == 39 {
                reveals.push(recipient);
            }
            let Some((source, target)) = self.lines.get(recipient).cloned().flatten() else {
                continue;
            };
            if age < 10 {
                self.rings.push(Mover {
                    position: source,
                    // The original divides 16-bit words and truncates toward zero.
                    velocity: (target - source) / 20,
                    scale: 0x800,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
            if age == 20 {
                root.push(flash(target));
            }
            if (20..28).contains(&age) {
                for _ in 0..2 {
                    let angles = IVec3::new(
                        context.random.random_range(0..0x1000),
                        context.random.random_range(0..0x1000),
                        0,
                    );
                    // The native rotation acts on native axes; euler_yxz converts it to Bevy axes.
                    let turned = euler_yxz(angles) * Vec3::new(0.0, 0.0, -160.0);
                    let velocity = Vec3::new(turned.x, -turned.y, -turned.z).trunc().as_ivec3();
                    let size = context.random.random_range(0..4);
                    self.notes.push(Mover {
                        position: target,
                        velocity,
                        scale: 0x1000 + 0x400 * size,
                        age: 0,
                        key: self.keys,
                    });
                    self.keys = self.keys.wrapping_add(1);
                }
            }
        }
        for ring in &mut self.rings {
            // A zero step has no direction; the original's zero basis collapses the ring.
            let basis = direction_basis(ring.velocity.as_vec3()).unwrap_or(Mat3::ZERO);
            root.push(continued(
                EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::frame(WORLD, world(ring.position)),
                    mesh: RING,
                    animation: MeshAnimation::Samples(Arc::from([MeshSample {
                        transform: Transform {
                            rotation: from_native_matrix(&basis)
                                * euler_yxz(IVec3::new(0x400, 0, 0)),
                            scale: Vec3::splat(Q12(ring.scale).to_f32()),
                            ..Transform::IDENTITY
                        },
                        ..MeshSample::IDENTITY
                    }])),
                    ..MeshRecipe::DEFAULT
                }),
                ring.key,
            ));
            ring.position += ring.velocity;
            ring.scale += 400;
            ring.age += 1;
        }
        self.rings.retain(|ring| ring.age < RING_TICKS);
        for note in &mut self.notes {
            let value = color::modulation(128 - 10 * note.age);
            root.push(continued(
                EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::frame(WORLD, world(note.position)).unshifted(),
                        assets: SpriteChoice::Fixed(NOTE),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks: 1,
                        },
                        scale: SpriteScale::uniform(Q12(note.scale).to_f32()),
                        color: SpriteColor::gray(value),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: Vec3::ZERO },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }),
                note.key,
            ));
            note.position += note.velocity;
            note.age += 1;
        }
        self.notes.retain(|note| note.age < NOTE_TICKS);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for recipient in reveals {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?
                && self.rings.is_empty()
                && self.notes.is_empty(),
        ))
    }
}
