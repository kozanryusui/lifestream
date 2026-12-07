//! Defines Fire, Fira, Blizzard and Bolt.
//!
//! Each effect runs a branch per result recipient that reveals the recipient's
//! result and plays recipient-placed sprites or meshes. The branch interval and
//! visuals differ per spell; result reveals happen when each branch starts.
//!
//! Fira draws one of eight `FAIRA` flame meshes per recipient and tick. The
//! game advances a mesh index shared by every recipient after each draw, so
//! simultaneous recipients interleave the sequence. On ages 8..=15 the game
//! selects the meshes' alternate material. That material binds the same
//! single-palette `FAIRA00` or `FAIRA01` texture as the ordinary material and
//! changes only the shading mode, which has no effect on the meshes' uniform
//! white vertex colors, so the ordinary material draws the same image.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{births, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, MeshSizing, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use std::{f32::consts::FRAC_1_SQRT_2, sync::Arc};

const FIRA_CAST_SOUND: u16 = 0x0a;
const BLIZZARD_CAST_SOUND: u16 = 0x18;

/// Declares Fire's simultaneous recipient sprites and target-center sound.
pub(crate) static FIRE: EffectScript = EffectScript {
    name: "fire",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/fi_a01.s",
        SpriteTextures::Pages(&[
            (44, "ff7/data/battle/fire00.tex"),
            (45, "ff7/data/battle/fire01.tex"),
        ]),
        SpriteFrames::Range { start: 0, end: 14 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Fire),
};

/// Declares Fira's eight flame meshes with native geometry multiplier 25.
pub(crate) static FIRA: EffectScript = EffectScript {
    name: "faira",
    assets: &[
        flame(0, "ff7/data/battle/magic/faira/1.rsd"),
        flame(1, "ff7/data/battle/magic/faira/2.rsd"),
        flame(2, "ff7/data/battle/magic/faira/3.rsd"),
        flame(3, "ff7/data/battle/magic/faira/4.rsd"),
        flame(4, "ff7/data/battle/magic/faira/5.rsd"),
        flame(5, "ff7/data/battle/magic/faira/6.rsd"),
        flame(6, "ff7/data/battle/magic/faira/7.rsd"),
        flame(7, "ff7/data/battle/magic/faira/8.rsd"),
    ],
    entries: &EffectScriptEntry::start(&Fira),
};

/// Declares a Fira flame mesh whose `FAIRA00` or `FAIRA01` texture lies in the battle directory.
const fn flame(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle"),
        cull: false,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares Blizzard's four-tick recipient spacing and actor-sized mesh births.
pub(crate) static BLIZZARD: EffectScript = EffectScript {
    name: "blizzard",
    assets: &[EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 0x0019 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/brizad.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })],
    entries: &EffectScriptEntry::start(&Blizzard),
};

/// Declares Bolt's two-tick recipient spacing, captured cores and finite sparks.
pub(crate) static BOLT: EffectScript = EffectScript {
    name: "bolt",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/kami_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder/thunde00.tex"),
            SpriteFrames::Indices(&[0, 0, 1, 1, 2, 2, 3, 3, 4]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/magic/thunder/spark_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder/thunde01.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/thunder/thund_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Bolt),
};

/// Plays a sound at the average recipient position.
const fn recipients_sound(sound: u16) -> EffectOperation {
    EffectOperation::sound(SoundRecipe {
        sound,
        placement: SoundPlacement::Recipients,
    })
}

/// Reveals each recipient together and starts three fire sprites two ticks apart.
#[derive(Clone, Copy)]
struct Fire;

impl EffectBehavior for Fire {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let spacing = RecipientSpacing::Fixed(0);
        if context.age == 0 {
            context.branch(None, 0).start(recipients_sound(9))?;
        }
        for (recipient, age) in context.recipient_ages(&spacing)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            for birth in births(age, 0, 3, 2) {
                branch
                    .birth(birth)
                    .start(EffectOperation::Sprite(SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Random),
                        ..SpriteRecipe::DEFAULT
                    }))?;
            }
        }
        Ok(Flow::until(context.recipients_done(&spacing, 4)?))
    }
}

/// Defines the Fira flame display duration in battle frames.
const FIRA_TICKS: u32 = 24;

/// Reveals every recipient together and draws an actor-sized flame mesh at each recipient for 24 ticks.
#[derive(Clone, Copy)]
struct Fira;

impl EffectBehavior for Fira {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let spacing = RecipientSpacing::Fixed(0);
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(recipients_sound(FIRA_CAST_SOUND))?;
        }
        let count = context.recipients;
        for (recipient, age) in context.recipient_ages(&spacing)? {
            if age >= FIRA_TICKS {
                continue;
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            // Mesh control 14 * (age + 1) rises, holds 128 and falls as 128 - 14 * (age - 15).
            let control = match age {
                0..=7 => 14 * (age + 1),
                8..=15 => 128,
                _ => 128 - 14 * (age - 15),
            };
            let rotation = euler_yxz(IVec3::splat(0x400));
            branch.start(EffectOperation::Mesh(MeshRecipe {
                // Recipients draw in order and advance the shared index after each draw.
                mesh: MeshAssetId((age as usize * count + recipient) % 8),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                sizing: MeshSizing::ActorExtent {
                    limit: Q12(32767).to_f32(),
                },
                // Native Q12 size is extent / 0.01 * 16 * actor_scale / 4096.
                animation: MeshAnimation::Samples(Arc::from([MeshSample {
                    transform: Transform::from_rotation(rotation)
                        .with_scale(Vec3::splat(16.0 / (4096.0 * BATTLE_SCALE))),
                    display_mix: color::keep(color::modulation(control as i32)),
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        Ok(Flow::until(context.recipients_done(&spacing, FIRA_TICKS)?))
    }
}

/// Starts an actor-sized ice mesh at each recipient, four ticks apart.
#[derive(Clone, Copy)]
struct Blizzard;

impl EffectBehavior for Blizzard {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let spacing = RecipientSpacing::Fixed(4);
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(recipients_sound(BLIZZARD_CAST_SOUND))?;
        }
        for (recipient, age) in context.recipient_ages(&spacing)? {
            if age != 0 {
                continue;
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start(EffectOperation::RevealRecipient)?;
            branch.start(EffectOperation::Mesh(MeshRecipe {
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                sizing: MeshSizing::ActorExtent {
                    limit: Q12(32767).to_f32(),
                },
                animation: MeshAnimation::Tween {
                    ticks: 15,
                    from: MeshSample::scaled(0.0),
                    // Native size is age * 0x36d * (extent / 0.01 * 16 * actor_scale) / 4096².
                    to: MeshSample {
                        display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0),
                        ..MeshSample::scaled(14.0 * 877.0 * 16.0 / (4096.0 * 4096.0 * BATTLE_SCALE))
                    },
                    color_delay: 0,
                },
                ..MeshRecipe::DEFAULT
            }))?;
        }
        Ok(Flow::until(context.recipients_done(&spacing, 0)?))
    }
}

/// Strikes each recipient two ticks apart with a core sprite, a growing bolt mesh and sparks.
#[derive(Clone, Copy)]
struct Bolt;

impl EffectBehavior for Bolt {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let spacing = RecipientSpacing::Fixed(2);
        let strike = EffectAnchor::saved(0).ground();
        for (recipient, age) in context.recipient_ages(&spacing)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x0b,
                    EffectAnchor::saved(0),
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: strike.clone(),
                    scale: SpriteScale::uniform(2.0),
                    ..SpriteRecipe::DEFAULT
                }))?;
                // Native axes convert as (x, -y, -z), preserving the positive X quarter turn.
                let rotation = Quat::from_xyzw(FRAC_1_SQRT_2, 0.0, 0.0, FRAC_1_SQRT_2);
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    anchor: strike.clone(),
                    animation: MeshAnimation::Tween {
                        ticks: 16,
                        from: MeshSample {
                            transform: Transform::from_rotation(rotation),
                            ..MeshSample::IDENTITY
                        },
                        // Native Q12 scale (0x1000 + 15 * 0x200) / 4096 = 2.875.
                        to: MeshSample {
                            transform: Transform::from_rotation(rotation)
                                .with_scale(Vec3::splat(2.875)),
                            display_mix: Vec4::new(0.0, 0.0, 0.0, 223.0 / 255.0),
                            ..MeshSample::IDENTITY
                        },
                        color_delay: 8,
                    },
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            // Sparks start two ticks after the strike, one burst per tick.
            for birth in births(age, 2, 14, 1) {
                branch
                    .birth(birth)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                            anchor: EffectAnchor::saved(0),
                            scale: SpriteScale::RandomReflection {
                                scale: Vec2::splat(2.0),
                            },
                            ..SpriteRecipe::DEFAULT
                        },
                        // Native [-500, 499] converts to world axes (x, -y, -z) at scale 0.01.
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-5.0, -4.99, -4.99),
                                max: Vec3::new(4.99, 5.0, 5.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        Ok(Flow::until(context.recipients_done(&spacing, 15)?))
    }
}
