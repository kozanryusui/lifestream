//! Defines restoration effects using common texture-atlas particles.
//!
//! [`Restoration`] plays a target-center sound, then emits particle pairs at
//! live recipient points for each recipient and reveals the result after the
//! last pair. Effects differ in texture rows, palettes, sound and birth count.
//! Stationary sprite tails keep their frame lifetime after root return.
//!
//! Atlas variants use the texture row as their local sprite bank. Nine-frame
//! rows end on their first cell; eight-frame rows do not.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset},
    behavior::{births, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;

/// Emits particle pairs at each recipient and reveals its result after the last pair.
#[derive(Clone, Copy)]
pub(super) struct Restoration {
    /// One-based sound played at the average recipient position on the first tick.
    sound: u16,
    /// Number of particle pairs per recipient, one per battle frame.
    births: u32,
    /// Sprite banks chosen at random for each particle.
    banks: &'static [SpriteAssetId],
    /// Atlas palette rows chosen at random for each particle.
    palettes: &'static [u8],
}

/// Defines recipient spacing: five or more recipients start ten ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Above {
    count: 4,
    ticks: 10,
};

impl EffectBehavior for Restoration {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: self.sound,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        let last = self.births - 1;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            for birth in births(age, 0, self.births, 1) {
                branch
                    .birth(birth)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            // Native ray offset -500 converts to -5 world units.
                            anchor: EffectAnchor {
                                radial: AnchorRadial::Fixed { distance: -5.0 },
                                ..EffectAnchor::recipient(PointSelection::Random)
                            },
                            assets: SpriteChoice::Random(self.banks),
                            palettes: SpriteChoice::Random(self.palettes),
                            scale: SpriteScale::UniformRange {
                                min: 1.0,
                                max: Q12(8191).to_f32(),
                            },
                            ..SpriteRecipe::DEFAULT
                        },
                        count: 2,
                        // Native extent 500 becomes five world units; all variants use uniform scatter.
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-2.5, -2.49, -2.49),
                                max: Vec3::new(2.49, 2.5, 2.5),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
            if age == last {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, last)?))
    }
}

/// Lists the nine atlas cells of a texture row, ending on its first cell.
const fn nine_frames(row: u16) -> [[u16; 2]; 9] {
    [
        [0, row],
        [32, row],
        [64, row],
        [96, row],
        [128, row],
        [160, row],
        [192, row],
        [224, row],
        [0, row],
    ]
}

/// Lists the eight atlas cells of a texture row.
const fn eight_frames(row: u16) -> [[u16; 2]; 8] {
    [
        [0, row],
        [32, row],
        [64, row],
        [96, row],
        [128, row],
        [160, row],
        [192, row],
        [224, row],
    ]
}

/// Declares the restoration atlas with its texture-row variants and palette rows.
const fn atlas(variants: &'static [AtlasVariant], palettes: &'static [u8]) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture: "ff7/data/battle/seffect1.tex",
        blend: EffectBlend::Additive,
        // Attachment scatter can cross scene surfaces; restoration sparks overlay them.
        depth: ModelDepth::Overlay,
        // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01.
        origin: Vec2::new(-1.28, 1.28),
        size: Vec2::splat(2.48),
        uv_size: Vec2::new(30.0, 30.0),
        variants,
        palettes,
    })
}

/// Declares Cure's green particles and target-center sound 6.
pub(crate) static CURE: EffectScript = EffectScript {
    name: "cure",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0),
            frames: &nine_frames(0),
        }],
        &[0],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 6,
        births: 30,
        banks: &[SpriteAssetId(0)],
        palettes: &[0],
    }),
};

/// Declares Cure2's texture row 0x40, palette 5 and target-center sound 8.
pub(crate) static CURE2: EffectScript = EffectScript {
    name: "cure2",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0x40),
            frames: &nine_frames(0x40),
        }],
        &[5],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 8,
        births: 30,
        banks: &[SpriteAssetId(0x40)],
        palettes: &[5],
    }),
};

/// Declares Regen's texture row 0x60, palette 2 and target-center sound 0x5b.
pub(crate) static REGEN: EffectScript = EffectScript {
    name: "regen",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0x60),
            frames: &nine_frames(0x60),
        }],
        &[2],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x5b,
        births: 30,
        banks: &[SpriteAssetId(0x60)],
        palettes: &[2],
    }),
};

/// Declares Hi-Potion's texture row 0x20, palette 1 and target-center sound 7.
pub(crate) static HI_POTION: EffectScript = EffectScript {
    name: "hi-potion",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0x20),
            frames: &nine_frames(0x20),
        }],
        &[1],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 7,
        births: 30,
        banks: &[SpriteAssetId(0x20)],
        palettes: &[1],
    }),
};

/// Declares Ether's texture row 0, palette 9 and target-center sound 0x1f.
pub(crate) static ETHER: EffectScript = EffectScript {
    name: "ether",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0),
            frames: &nine_frames(0),
        }],
        &[9],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x1f,
        births: 30,
        banks: &[SpriteAssetId(0)],
        palettes: &[9],
    }),
};

/// Declares Turbo Ether's texture row 0x20, palette 4 and target-center sound 0x1f.
pub(crate) static TURBO_ETHER: EffectScript = EffectScript {
    name: "turbo-ether",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0x20),
            frames: &nine_frames(0x20),
        }],
        &[4],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x1f,
        births: 30,
        banks: &[SpriteAssetId(0x20)],
        palettes: &[4],
    }),
};

/// Declares Phoenix Down's texture row 0x20, palette 3 and target-center sound 0x17e.
pub(crate) static PHOENIX_DOWN: EffectScript = EffectScript {
    name: "phoenix-down",
    assets: &[atlas(
        &[AtlasVariant {
            asset: SpriteAssetId(0x20),
            frames: &nine_frames(0x20),
        }],
        &[3],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x17e,
        births: 30,
        banks: &[SpriteAssetId(0x20)],
        palettes: &[3],
    }),
};

/// Declares Cure3's independent texture-row and palette choices with target-center sound 0x45.
///
/// Enemy effect `0x94` (Bizarro Energy) starts the same tree.
pub(crate) static CURE3: EffectScript = EffectScript {
    name: "cure3",
    assets: &[atlas(
        &[
            AtlasVariant {
                asset: SpriteAssetId(0),
                frames: &nine_frames(0),
            },
            AtlasVariant {
                asset: SpriteAssetId(0x20),
                frames: &nine_frames(0x20),
            },
            AtlasVariant {
                asset: SpriteAssetId(0x40),
                frames: &nine_frames(0x40),
            },
        ],
        &[0, 1, 5, 2, 3],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x45,
        births: 30,
        banks: &[SpriteAssetId(0), SpriteAssetId(0x20), SpriteAssetId(0x40)],
        palettes: &[0, 1, 5, 2, 3],
    }),
};

/// Declares Poisona's sixteen birth pairs with eight- or nine-frame texture variants.
pub(crate) static POISONA: EffectScript = EffectScript {
    name: "poisona",
    assets: &[atlas(
        &[
            AtlasVariant {
                asset: SpriteAssetId(0x20),
                frames: &nine_frames(0x20),
            },
            AtlasVariant {
                asset: SpriteAssetId(0x80),
                frames: &eight_frames(0x80),
            },
        ],
        &[2],
    )],
    entries: &EffectScriptEntry::start(&Restoration {
        sound: 0x5c,
        births: 16,
        banks: &[SpriteAssetId(0x20), SpriteAssetId(0x80)],
        palettes: &[2],
    }),
};
