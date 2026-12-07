//! Defines KIENGIRI, a spinning blade from the acting enemy to each recipient with a muzzle flash and hit sparks.
//!
//! Silver Wheel plays [`KIENGIRI`](crate::enemy::kiengiri::KIENGIRI) (enemy effect `0x0e`).
//! [`Kiengiri`] starts a recipient branch every four ticks. Each branch saves the acting enemy's
//! attachment selector 8 point and the recipient's attachment selector 0 point on its age 0; later
//! recipient motion does not move them.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//! Invocation age 0 plays sound `0x67` at the acting enemy.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the `HASSYA` flash 200 native units from the source point toward the recipient. |
//! | 2 | Starts the `KIEN` blade at the source point. |
//! | 11..=15 | Starts two hit sparks at the recipient's current attachment selector 0 point. |
//! | 16 | Plays common impact row 9 at the recipient and reveals its result. |
//! | 40 | Ends the branch. |
//!
//! The heading `h` turns native +Z toward the recipient: `atan2(dx, dz)` in
//! `0x1000` units per turn.
//!
//! # Children
//!
//! - Flash: `HASSYA` groups `0..=7` in order, one per tick, at Q12 scale
//!   `0x1600` and gray 96 (192 of 255). The quad is a world sheet turned by
//!   native Euler `(0, h, 0)`.
//! - Blade: draws `KIEN` 18 times, then moves by
//!   `trunc((recipient - source) / 12)`. With `n = min(age, 12)`, it turns by
//!   native Euler `(trunc(n * 0x400 / 12) + 0x400, h + 0x400, -0x200 * age)`
//!   (Z, then X, then Y) at Q12 scale `trunc((n * 256 + 0x800) * s / 600)`,
//!   where `s` is the acting enemy's live native extent. Its fade control is
//!   `600 * w` for the cast's counter `w`, which starts at zero and rises by
//!   1 after each blade draw of ages 13..=17. A control `f` keeps
//!   `(255 - (f >> 4)) & 255` of 255 when `f >> 4 < 256` and none otherwise.
//! - Hit spark: a random table of `HIT11`, `HIT12`, `HIT21`, `HIT22`, `HIT31`
//!   and `HIT32`, groups `0..=5` in order at Q12 scale `0x3000`.
//!
//! Every sprite draws additively.
//!
//! # Differences
//!
//! - The original builds the flash matrix in a buffer that keeps the
//!   off-diagonal terms of the previous draw, so every draw after the first
//!   of a game session distorts the flash. Lifestream builds every draw from
//!   the scale and the turn (shared-buffer side effect).
//! - The flash's native Euler Z angle comes from an unwritten callback word;
//!   Lifestream uses zero (uninitialized values).
//! - The blades of the cast update in creation order. The original updates
//!   them in callback slot order, which can differ when a slot is reused
//!   (slot order).

use super::frames::continued;
use crate::native::{native, world_float};
use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorVisual, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the blade mesh, the flash and hit banks and the dispatch entry of Silver Wheel.
///
/// The blade descriptor has flags `0x00b1` (additive) and multiplier 25.
/// Sprite descriptors have flags `0x2a39` (additive). Packed palette `0x7808`
/// selects row 0 of the hit tables and `0x7848` row 1 of `HASSYA`. `HIT32`
/// and the blade mesh and textures load from the battle directory.
pub(crate) static KIENGIRI: EffectScript = EffectScript {
    name: "kiengiri",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                BLADE.0,
                "ff7/data/battle/kien.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: 1,
            ..SpriteSource::new(
                FLASH.0,
                "ff7/data/battle/special/kiengiri/hassya.s",
                SpriteTextures::Single(KIEN01),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        hit(
            HITS[0].0,
            "ff7/data/battle/special/kiengiri/hit11.s",
            KIEN00,
        ),
        hit(
            HITS[1].0,
            "ff7/data/battle/special/kiengiri/hit12.s",
            KIEN00,
        ),
        hit(
            HITS[2].0,
            "ff7/data/battle/special/kiengiri/hit21.s",
            KIEN00,
        ),
        hit(
            HITS[3].0,
            "ff7/data/battle/special/kiengiri/hit22.s",
            KIEN00,
        ),
        hit(
            HITS[4].0,
            "ff7/data/battle/special/kiengiri/hit31.s",
            KIEN01,
        ),
        hit(HITS[5].0, "ff7/data/battle/hit32.s", KIEN01),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `KIEN00` texture page.
const KIEN00: &str = "ff7/data/battle/kien00.tex";
/// Defines the `KIEN01` texture page.
const KIEN01: &str = "ff7/data/battle/kien01.tex";

/// Declares a six-group hit spark bank.
const fn hit(asset: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range { start: 0, end: 6 },
        EffectBlend::Additive,
    ))
}

/// Identifies the `KIEN` blade mesh.
const BLADE: MeshAssetId = MeshAssetId(0);
/// Identifies the `HASSYA` flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(0);
/// Identifies the six hit spark banks.
const HITS: [SpriteAssetId; 6] = [
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
    SpriteAssetId(4),
    SpriteAssetId(5),
    SpriteAssetId(6),
];

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 40;
/// Defines the draws of a blade.
const BLADE_TICKS: i32 = 18;

/// Plays the recipient branches, the shared blade counter and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Kiengiri {
    /// Saved native source and recipient points of each branch.
    branches: Vec<Option<(IVec3, IVec3)>>,
    /// Live blades in creation order.
    blades: Vec<Blade>,
    /// Shared blade counter `w`.
    counter: i32,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kiengiri = Kiengiri {
    branches: Vec::new(),
    blades: Vec::new(),
    counter: 0,
};

/// Stores a blade.
#[derive(Clone)]
struct Blade {
    /// Recipient branch that owns the blade.
    recipient: usize,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Native heading `h`.
    heading: i32,
    /// Blade age.
    age: i32,
}

/// Builds a sprite of `bank` that plays its groups in order at native `point`.
fn burst(
    bank: SpriteAssetId,
    point: IVec3,
    scale: f32,
    gray: f32,
    orientation: SpriteOrientation,
) -> EffectOperation {
    let palette = if bank == FLASH { 1 } else { 0 };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(gray),
            orientation,
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Kiengiri {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.branches = vec![None; context.recipients];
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
                0x67,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let mut branches = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten())
                    .context("kiengiri requires the acting actor's attachment selector 8")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("kiengiri requires the recipient's attachment selector 0")?;
                if let Some(slot) = self.branches.get_mut(recipient) {
                    *slot = Some((native(source), native(target)));
                }
            }
            let Some((source, target)) = self.branches.get(recipient).cloned().flatten() else {
                continue;
            };
            let difference = target - source;
            let heading =
                Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32)).round()
                    as i32;
            if age == 0 {
                // Native Euler Y turns local (0, 0, 200) to (200 * sin h, 0, 200 * cos h).
                let radians = Angle(heading).radians();
                let offset = IVec3::new(
                    (radians.sin() * 200.0) as i32,
                    0,
                    (radians.cos() * 200.0) as i32,
                );
                operations.push(burst(
                    FLASH,
                    source + offset,
                    // Native Q12 scale 0x1600 is 1.375.
                    1.375,
                    color::modulation(96),
                    SpriteOrientation::Euler {
                        basis: SpriteBasis::Frame(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed {
                            value: sprite_euler(Vec3::new(0.0, heading as f32, 0.0)),
                        },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                ));
            }
            if age == 2 {
                // The original divides 16-bit words and truncates toward zero.
                self.blades.push(Blade {
                    recipient,
                    position: source,
                    velocity: difference / 12,
                    heading,
                    age: 0,
                });
            }
            if (11..16).contains(&age) {
                for _ in 0..2 {
                    let point = context
                        .recipient_points
                        .get(recipient)
                        .and_then(|point| point.as_ref())
                        .and_then(|point| point.attachments.first().cloned().flatten())
                        .map(native)
                        .unwrap_or(target);
                    let bank = context.random.random_range(0..HITS.len());
                    if let Some(bank) = HITS.get(bank).cloned() {
                        // Native Q12 scale 0x3000 is 3.0; gray 128 keeps the colors.
                        operations.push(burst(bank, point, 3.0, 1.0, SpriteOrientation::Camera));
                    }
                }
            }
            if age == 16 {
                operations.push(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    9, 0x1000,
                )));
                operations.push(EffectOperation::RevealRecipient);
            }
            branches.push((recipient, operations));
        }
        // Blades draw with the counter of their draw, then move.
        let extent = context
            .source
            .as_ref()
            .map(|source| (source.extent / BATTLE_SCALE) as i32)
            .unwrap_or(0);
        for blade in &mut self.blades {
            let n = blade.age.min(12);
            let rotation = euler_yxz(IVec3::new(
                n * 0x400 / 12 + 0x400,
                blade.heading + 0x400,
                -0x200 * blade.age,
            ));
            let scale = (n * 256 + 0x800) * extent / 600;
            let sample = MeshSample {
                transform: Transform {
                    rotation,
                    scale: Vec3::splat(Q12(scale).to_f32()),
                    ..Transform::IDENTITY
                },
                display_mix: color::control_mix(600 * self.counter),
                ..MeshSample::IDENTITY
            };
            // Each recipient has one blade, so its index keys the blade's continued draws.
            let operation = continued(
                EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::frame(WORLD, world_float(blade.position)).unshifted(),
                    mesh: BLADE,
                    animation: MeshAnimation::Samples(Arc::new([sample])),
                    ..MeshRecipe::DEFAULT
                }),
                blade.recipient as u16,
            );
            match branches
                .iter_mut()
                .find(|(owner, _)| *owner == blade.recipient)
            {
                Some((_, operations)) => operations.push(operation),
                None => root.push(operation),
            }
            blade.position += blade.velocity;
            if blade.age > 12 {
                self.counter += 1;
            }
            blade.age += 1;
        }
        self.blades.retain(|blade| blade.age < BLADE_TICKS);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operations) in branches {
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.blades.is_empty(),
        ))
    }
}
