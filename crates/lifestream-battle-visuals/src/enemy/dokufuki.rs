//! Defines the DOKUFUKI and DOKUEKI poison sprays from the acting enemy to each recipient.
//!
//! [`Dokufuki`] runs a branch for each result recipient, starting four ticks
//! apart. The scripts differ in the attacker point, the textures, the colors,
//! the recipient sprites and the sounds:
//!
//! | Script | Effect | Attacks | Attacker selector | Puff gray | Arc sprite | Box sprite | Sounds |
//! | --- | --- | --- | --- | --- | --- | --- | --- |
//! | [`DOKUFUKI`](crate::enemy::dokufuki::DOKUFUKI) | `0x09` | Poison Storm, Piazzo Shower | 6 | 32 | `HIT1` at Q12 `0x3000` | `BAKU1` at Q12 `0x2000` | `0x6b` at the acting enemy and `0xb2` at the center on age 0; `0x95` on channel 2 at the recipient |
//! | [`DOKUFUKI2`](crate::enemy::dokufuki::DOKUFUKI2) | `0x7a` | Poison Blow, Poison Breath, Bio Gas | 8 | 32 | as `0x09` | as `0x09` | as `0x09` |
//! | [`DOKUEKI`](crate::enemy::dokufuki::DOKUEKI) | `0x3c` | Liquid poison, Acid Rain, Toxic Barf, Gas | 8 | 96 | `JO_C03` from `seffect3` at Q12 `0x2000` | `BAKU1` at Q12 `0x2000` | `0xb2` on channel 1 at the center on age 0; `0x95` on channel 2 at the center |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the attacker point. |
//! | 0..=31 | Sprays a poison puff from the attacker point toward the recipient each tick. |
//! | 41..=47 | Spawns an arc sprite on an upright arc and a box sprite near the recipient each tick. |
//! | 50 | Reveals the recipient's result and plays the impact sound. |
//! | 60 | Ends the branch; the root returns after the last branch ends. |
//!
//! The recipient sprites draw at gray 96 and play their table groups once.
//! The arc sprite sits at native angle `(age - 40) * 0x200 - 0x400` on a
//! radius-800 circle in the native XY plane around the recipient's first
//! attachment; the box sprite sits at independent native offsets in
//! `[-300, 299]` per axis.
//!
//! # Spray motion
//!
//! Each puff holds the poison frame `age >> 1` for its 16-tick life and moves
//! with a fixed velocity. The native forward speed is
//! `floor(horizontal distance / 24)` per tick, so a puff covers two thirds of
//! the horizontal distance. A Y rotation of `-sin(age * 0x88) / 16`
//! angle units and a fixed Z rotation of `0x200` turn the forward step, so the
//! stream sways diagonally. The distance and heading run from the attacker
//! point to the recipient's first attachment, both sampled at branch age 0.
//! The step turns by the native `Ry(heading) * Rz(0x200) * Ry(sway)`. The
//! definition does not reject puffs behind the camera.

use crate::native::velocity_vec;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;

const SPRAY_SOUND: u16 = 0xb2;
const IMPACT_SOUND: u16 = 0x95;
const ACTING_SOUND: u16 = 0x6b;

/// Declares the spray that leaves from the attacker's attachment selector 6.
pub(crate) static DOKUFUKI: EffectScript = EffectScript {
    name: "dokufuki",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&DOKUFUKI_START),
};

/// Supplies the state cloned at each invocation for attacker selector 6.
static DOKUFUKI_START: Dokufuki = Dokufuki {
    spray: &Spray {
        attacker: 6,
        ..DOKUFUKI_SPRAY
    },
    lines: Vec::new(),
};

/// Declares the spray that leaves from the attacker's attachment selector 8.
pub(crate) static DOKUFUKI2: EffectScript = EffectScript {
    name: "dokufuki2",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&DOKUFUKI2_START),
};

/// Supplies the state cloned at each invocation for attacker selector 8.
static DOKUFUKI2_START: Dokufuki = Dokufuki {
    spray: &DOKUFUKI_SPRAY,
    lines: Vec::new(),
};

/// Declares the DOKUEKI spray.
pub(crate) static DOKUEKI: EffectScript = EffectScript {
    name: "dokueki",
    assets: &DOKUEKI_ASSETS,
    entries: &EffectScriptEntry::start(&DOKUEKI_START),
};

/// Supplies the state cloned at each invocation of DOKUEKI.
static DOKUEKI_START: Dokufuki = Dokufuki {
    spray: &Spray {
        attacker: 8,
        puff_gray: 96,
        arc: (HIT, JO_C03_PALETTE, 2.0),
        burst: (BURST, 0, 2.0),
        acting_sound: false,
        impact_at_recipient: false,
    },
    lines: Vec::new(),
};

/// Defines the DOKUFUKI spray from the attacker's attachment selector 8.
const DOKUFUKI_SPRAY: Spray = Spray {
    attacker: 8,
    puff_gray: 32,
    arc: (HIT, HIT_PALETTE, 3.0),
    burst: (BURST, BURST_PALETTE, 2.0),
    acting_sound: true,
    impact_at_recipient: true,
};

/// Lists the poison, burst and hit banks; packed palette rows 480, 481 and 482
/// minus the palette origin 480 give rows 0, 1 and 2.
static ASSETS: [EffectAsset; 3] = [
    EffectAsset::Sprite(SpriteSource::new(
        POISON.0,
        "ff7/data/battle/special/dokufuki/doku1.s",
        SpriteTextures::Single("ff7/data/battle/special/dokufuki/doku00.tex"),
        SpriteFrames::Range { start: 0, end: 16 },
        EffectBlend::Half,
    )),
    EffectAsset::Sprite(SpriteSource {
        palette: BURST_PALETTE,
        ..SpriteSource::new(
            BURST.0,
            "ff7/data/battle/special/dokufuki/baku1.s",
            SpriteTextures::Single("ff7/data/battle/special/dokufuki/doku01.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Half,
        )
    }),
    EffectAsset::Sprite(SpriteSource {
        palette: HIT_PALETTE,
        ..SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/dokufuki/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/dokufuki/doku02.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )
    }),
];

/// Lists the DOKUEKI poison, burst and `JO_C03` banks.
///
/// The effect directory has no `DOKU1` texture, so it loads from the battle
/// directory. `JO_C03` has no texture of its own and draws from the
/// `seffect3` page. The `DOKU1` and `BAKU1` textures hold the single palette
/// row that their packed palettes `0x7808` and `0x7848` address, so both use
/// row 0.
static DOKUEKI_ASSETS: [EffectAsset; 3] = [
    EffectAsset::Sprite(SpriteSource::new(
        POISON.0,
        "ff7/data/battle/special/dokueki/doku1.s",
        SpriteTextures::Single("ff7/data/battle/doku1.tex"),
        SpriteFrames::Range { start: 0, end: 16 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        BURST.0,
        "ff7/data/battle/special/dokueki/baku1.s",
        SpriteTextures::Single("ff7/data/battle/special/dokueki/baku1.tex"),
        SpriteFrames::Range { start: 0, end: 16 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource {
        palette: JO_C03_PALETTE,
        ..SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/dokueki/jo_c03.s",
            SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )
    }),
];

/// Describes the inputs that differ between the spray scripts.
struct Spray {
    /// Attacker attachment selector that the spray leaves from, in `0..16`.
    attacker: usize,
    /// Raw request gray of the poison puffs, where 128 is the unmodified texture color.
    puff_gray: i32,
    /// Bank, palette row and Q12 scale over `0x1000` of the arc sprite.
    arc: (SpriteAssetId, u8, f32),
    /// Bank, palette row and Q12 scale over `0x1000` of the box sprite.
    burst: (SpriteAssetId, u8, f32),
    /// Plays sound `0x6b` at the acting enemy on age 0.
    acting_sound: bool,
    /// Places the impact sound at the recipient instead of the screen center.
    impact_at_recipient: bool,
}

/// Plays recipient-spaced poison sprays, recipient hits and result reveals.
#[derive(Clone)]
struct Dokufuki {
    /// Script inputs.
    spray: &'static Spray,
    /// Invocation-owned spray endpoints per recipient, sampled at branch age 0 in Bevy world units.
    lines: Vec<Option<(Vec3, Vec3)>>,
}

/// Identifies the poison puff bank.
const POISON: SpriteAssetId = SpriteAssetId(0);

/// Identifies the recipient box sprite bank.
const BURST: SpriteAssetId = SpriteAssetId(1);

/// Identifies the recipient arc sprite bank.
const HIT: SpriteAssetId = SpriteAssetId(2);

/// Selects the DOKUFUKI burst palette row.
const BURST_PALETTE: u8 = 1;

/// Selects the DOKUFUKI hit palette row.
const HIT_PALETTE: u8 = 2;

/// Selects the `JO_C03` palette row.
const JO_C03_PALETTE: u8 = palette_row(0x7d87);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of poison puffs of a branch, one per tick from age zero.
const PUFFS: u32 = 32;

/// Defines a poison puff's display duration: the poison table's 16 groups.
const PUFF_TICKS: u16 = 16;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 60;

impl EffectBehavior for Dokufuki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let mut root = context.branch(None, 0);
            if self.spray.acting_sound {
                root.start(EffectOperation::sound(SoundRecipe::at(
                    ACTING_SOUND,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
            }
            root.start(EffectOperation::sound(SoundRecipe::center(SPRAY_SOUND)))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                // The spray line runs from the attacker point to the recipient's first attachment.
                let source = context.source.as_ref().and_then(|source| {
                    source
                        .attachments
                        .get(self.spray.attacker)
                        .cloned()
                        .flatten()
                });
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if self.lines.len() <= recipient {
                    self.lines.resize(recipient + 1, None);
                }
                if let Some(line) = self.lines.get_mut(recipient) {
                    *line = source.zip(target);
                }
            }
            let velocity = if age < PUFFS {
                self.lines
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .map(|(source, target)| puff(age, source, target))
            } else {
                None
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(self.spray.attacker)),
                })?;
            }
            if let Some(velocity) = velocity {
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(0).unshifted(),
                        assets: SpriteChoice::Fixed(POISON),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed((age >> 1) as usize),
                            ticks: PUFF_TICKS,
                        },
                        color: SpriteColor::gray(color::modulation(self.spray.puff_gray)),
                        // Native Q12 scale 0x1800 is 1.5.
                        scale: SpriteScale::uniform(1.5),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: Vec3::ZERO },
                        velocity: VectorSpread::Fixed { value: velocity },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
            if (41..48).contains(&age) {
                // Native angle (age - 40) * 0x200 - 0x400 at radius 800; Y negates in Bevy axes.
                let angle = ((age - 40) as f32 * 512.0 - 1024.0) * Angle::RADIANS_PER_UNIT;
                let ring = Vec3::new(angle.cos(), -angle.sin(), 0.0) * 800.0 * BATTLE_SCALE;
                let (arc, arc_palette, arc_scale) = self.spray.arc;
                let (burst, burst_palette, burst_scale) = self.spray.burst;
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                        assets: SpriteChoice::Fixed(arc),
                        palettes: SpriteChoice::Fixed(arc_palette),
                        color: SpriteColor::gray(color::modulation(96)),
                        scale: SpriteScale::uniform(arc_scale),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: ring },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                        assets: SpriteChoice::Fixed(burst),
                        palettes: SpriteChoice::Fixed(burst_palette),
                        color: SpriteColor::gray(color::modulation(96)),
                        scale: SpriteScale::uniform(burst_scale),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-300, 299] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-3.0, -2.99, -2.99),
                            max: Vec3::new(2.99, 3.0, 3.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
            if age == 50 {
                branch.start(EffectOperation::RevealRecipient)?;
                let recipe = if self.spray.impact_at_recipient {
                    SoundRecipe::at(
                        IMPACT_SOUND,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )
                } else {
                    SoundRecipe::center(IMPACT_SOUND)
                };
                branch.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe,
                })?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns the velocity of the puff born at branch `age` in Bevy world units per second.
///
/// `source` and `target` are Bevy world positions.
fn puff(age: u32, source: Vec3, target: Vec3) -> Vec3 {
    // Bevy world (x, y, z) converts to native (x, -y, -z) / 0.01.
    let difference = Vec3::new(target.x - source.x, 0.0, source.z - target.z) / BATTLE_SCALE;
    let speed = (difference.length() / 24.0).floor();
    let heading = difference.x.atan2(difference.z);
    let sway = (-(age as f32 * 136.0 * Angle::RADIANS_PER_UNIT).sin() * 4096.0 / 16.0).trunc()
        * Angle::RADIANS_PER_UNIT;
    // Native Y(heading) * Z(0x200) * Y(sway) turns the forward step (0, 0, speed).
    let step = Quat::from_rotation_y(heading)
        * Quat::from_rotation_z(512.0 * Angle::RADIANS_PER_UNIT)
        * Quat::from_rotation_y(sway)
        * Vec3::new(0.0, 0.0, speed);
    // Native step per tick converts to world units per second.
    velocity_vec(step)
}
