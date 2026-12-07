//! Defines Barrier, MBarrier, Reflect and Wall.
//!
//! Each effect runs a branch per result recipient. A branch captures a frame
//! at the recipient's first attachment, moved forward along the recipient's
//! facing by its extent, and starts untextured shell meshes in that frame. The
//! shells grow or shrink and dim their vertex colors toward black before they
//! end. The result reveals while later shells can still draw.
//!
//! | Effect | Shells | Recipient spacing | Reveal | Sound |
//! | --- | --- | ---: | ---: | --- |
//! | Barrier | `BARI_A1` on ages 0, 2, 4, 6 and `BARI_A2` on ages 1, 3, 5, 7 | 4 | 17 | `0x5e` at the recipients |
//! | MBarrier | `BARI_M` on ages 0, 4, 8 | 0 | 16 | `0x43` at the center |
//! | Reflect | `RIFREK` on ages 0, 8, 16 | 0 | 24 | `0x48` at the center |
//! | Wall | Long `WOLL` on age 0; short `WOLL` on ages 4, 8 | 0 | 16 | `0x44` at the center |
//!
//! # Barrier phases
//!
//! A Barrier shell keeps its opaque descriptor while its birth age plus its
//! own age stays below 17. From branch age 17 every shell switches to the
//! additive descriptor for eight ticks, grows and dims. Successive shells of a
//! family mirror their local X, Y or both axes in the order none, X, X and Y,
//! Y.
//!
//! # Differences from the original
//!
//! - The opaque descriptor clears the blend of its materials, so they do not set the
//!   blend state, so the original keeps the blend state of the preceding draw,
//!   which depends on every earlier draw of the frame. Lifestream draws these
//!   shells opaque.
//!
//! # Color control
//!
//! The game multiplies vertex RGB by `control / 255`. Lifestream mixes the
//! vertex color toward black with weight `1 - control / 255`.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{births, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameReach, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, PointSelection, SoundPlacement,
        SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;

/// Declares Barrier's opaque and additive shell descriptors.
pub(crate) static BARRIER: EffectScript = EffectScript {
    name: "baria",
    assets: &[
        barrier_mesh(
            0,
            "ff7/data/battle/bari_a1.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        barrier_mesh(
            1,
            "ff7/data/battle/bari_a2.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        barrier_mesh(
            2,
            "ff7/data/battle/bari_a1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        barrier_mesh(
            3,
            "ff7/data/battle/bari_a2.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
    ],
    entries: &EffectScriptEntry::start(&Barrier),
};

/// Declares MBarrier's additive shell.
pub(crate) static MBARRIER: EffectScript = EffectScript {
    name: "mbaria",
    assets: &[shell_mesh("ff7/data/battle/bari_m.rsd")],
    entries: &EffectScriptEntry::start(&Shell::MBarrier),
};

/// Declares Reflect's additive shell.
pub(crate) static REFLECT: EffectScript = EffectScript {
    name: "rifrek",
    assets: &[shell_mesh("ff7/data/battle/rifrek.rsd")],
    entries: &EffectScriptEntry::start(&Shell::Reflect),
};

/// Declares Wall's additive shell.
pub(crate) static WALL: EffectScript = EffectScript {
    name: "wall",
    assets: &[shell_mesh("ff7/data/battle/woll.rsd")],
    entries: &EffectScriptEntry::start(&Shell::Wall),
};

/// Declares a Barrier descriptor with native geometry multiplier 50.
///
/// Descriptor flags `0x00b4` draw the mesh opaque;
/// flags `0x00b1` select additive blending.
const fn barrier_mesh(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Declares an additive shell descriptor with native geometry multiplier 25.
const fn shell_mesh(descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Identifies the recipient frame that places every shell.
const FRAME: usize = 0;

/// Defines the frame at the recipient's first attachment, moved forward by its extent.
///
/// The game subtracts `(sin(yaw), 0, cos(yaw)) * size` in native axes, which is
/// the recipient's facing direction in Bevy axes. The size has no cap; the
/// limit is the largest native size `0x7fff`.
const RECIPIENT_FRAME: FrameRecipe = FrameRecipe {
    slot: FrameSlot(FRAME),
    origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
    axes: Vec3::ONE,
    heading: FrameHeading::Facing,
    offset: Vec3::ZERO,
    reach: Some(FrameReach {
        padding: 0.0,
        limit: 32767.0 * BATTLE_SCALE,
    }),
    floor: false,
};

/// Builds a shell sample at a frame-local Bevy offset with per-axis scale and kept color factor.
fn sample(translation: Vec3, scale: Vec3, kept: f32) -> MeshSample {
    MeshSample {
        transform: Transform::from_translation(translation).with_scale(scale),
        display_mix: color::keep(kept),
        ..MeshSample::IDENTITY
    }
}

/// Builds a shell clip in the recipient frame from per-tick samples.
fn clip(mesh: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Plays Barrier's two shell families and reveals each recipient at branch age 17.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Barrier;

/// Starts Barrier branches four ticks apart.
const BARRIER_SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the branch age at which every Barrier shell switches to its late phase.
const BARRIER_LATE: u32 = 17;

/// Defines the number of late-phase Barrier draws.
const BARRIER_LATE_TICKS: i32 = 8;

/// Defines the opaque-phase Barrier scale `0x2400` in Q12.
const BARRIER_SCALE: i32 = 0x2400;

/// Lists the mirror variants of successive shells in a family: bit 1 mirrors X, bit 2 mirrors Y.
const MIRRORS: [u8; 4] = [0, 1, 3, 2];

/// Returns the per-axis signs of a mirror variant.
fn mirror(variant: u8) -> Vec3 {
    Vec3::new(
        if variant & 1 != 0 { -1.0 } else { 1.0 },
        if variant & 2 != 0 { -1.0 } else { 1.0 },
        1.0,
    )
}

/// Returns the frame-local center offset of a Barrier shell at a Q12 scale.
///
/// The game adds the native local vector `(0, 0, -500)` after scaling. Native
/// local `-Z` is the recipient's facing, frame-local `+Z` in Bevy axes, so the
/// vector converts to `(0, 0, 5)` world units before the scale.
fn barrier_center(scale: i32) -> Vec3 {
    Vec3::new(0.0, 0.0, 500.0 * BATTLE_SCALE * Q12(scale).to_f32())
}

impl Barrier {
    /// Builds the opaque phase of a shell born at branch age `birth`.
    ///
    /// Family A (`BARI_A1`) draws at scale `0x2400`. Family B (`BARI_A2`) grows
    /// as `3 * floor(0xc00 * age / 6)` over its first six ages while its center
    /// offset keeps scale `0x2400`.
    fn early(birth: u32, variant: u8) -> EffectOperation {
        let family = birth % 2;
        let signs = mirror(variant);
        let samples = (0..(BARRIER_LATE - birth) as i32)
            .map(|age| {
                let scale = if family == 1 && age < 6 {
                    3 * (0xc00 * age / 6)
                } else {
                    BARRIER_SCALE
                };
                sample(
                    barrier_center(BARRIER_SCALE),
                    signs * Q12(scale).to_f32(),
                    color::inverse_level(0),
                )
            })
            .collect();
        clip(family as usize, samples)
    }

    /// Builds the additive late phase of a shell born at branch age `birth`.
    ///
    /// Late age `r` draws at scale `0x2400 + 0x480 * r` with control word `0x200 * r`.
    fn late(birth: u32, variant: u8) -> EffectOperation {
        let signs = mirror(variant);
        let samples = (0..BARRIER_LATE_TICKS)
            .map(|late| {
                let scale = BARRIER_SCALE + 0x480 * late;
                sample(
                    barrier_center(scale),
                    signs * Q12(scale).to_f32(),
                    color::inverse_level(0x200 * late),
                )
            })
            .collect();
        clip(2 + (birth % 2) as usize, samples)
    }
}

impl EffectBehavior for Barrier {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x5e,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&BARRIER_SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(RECIPIENT_FRAME))?;
            }
            // Births alternate between the families on ages 0..=7.
            for birth in births(age, 0, 8, 1) {
                let variant = MIRRORS[(birth / 2) as usize % MIRRORS.len()];
                branch.birth(birth).start(Barrier::early(birth, variant))?;
            }
            if age == BARRIER_LATE {
                branch.start(EffectOperation::RevealRecipient)?;
                for birth in 0..8 {
                    let variant = MIRRORS[(birth / 2) as usize % MIRRORS.len()];
                    branch.birth(birth).start(Barrier::late(birth, variant))?;
                }
            }
        }
        let duration = BARRIER_LATE + BARRIER_LATE_TICKS as u32;
        Ok(Flow::until(
            context.recipients_done(&BARRIER_SPACING, duration)?,
        ))
    }
}

/// Selects the shell schedule of MBarrier, Reflect or Wall.
///
/// Every recipient branch starts together. Action bindings must supply at least
/// one result recipient with an attachment.
#[derive(Clone, Copy)]
enum Shell {
    /// Starts three growing `BARI_M` shells four ticks apart.
    MBarrier,
    /// Starts three growing `RIFREK` shells eight ticks apart with rising growth rates.
    Reflect,
    /// Starts a long and two short shrinking `WOLL` shells.
    Wall,
}

/// Starts every shell branch together.
const SHELL_SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

impl Shell {
    /// Returns the sound, reveal age and branch duration in battle frames.
    fn schedule(&self) -> (u16, u32, u32) {
        match self {
            Self::MBarrier => (0x43, 16, 24),
            Self::Reflect => (0x48, 24, 32),
            Self::Wall => (0x44, 16, 32),
        }
    }

    /// Returns the shell that starts at branch age `age`, if any.
    fn shell(&self, age: u32) -> Option<EffectOperation> {
        let samples: Vec<MeshSample> = match (self, age) {
            // Scale 2 * (0x400 + floor(0x3bff * a / 16)); control 0x200 * (a - 8) after age 8.
            (Self::MBarrier, 0 | 4 | 8) => (0..16)
                .map(|age| {
                    let scale = 2 * (0x400 + 0x3bff * age / 16);
                    sample(
                        Vec3::ZERO,
                        Vec3::splat(Q12(scale).to_f32()),
                        late_level(age),
                    )
                })
                .collect(),
            // Scale 2 * (0x200 + d * a) with d = 0x160, 0x180, 0x1a0 for the three births.
            (Self::Reflect, 0 | 8 | 16) => {
                let increment = 0x160 + 0x20 * (age / 8) as i32;
                (0..16)
                    .map(|age| {
                        let scale = 2 * (0x200 + increment * age);
                        sample(
                            Vec3::ZERO,
                            Vec3::splat(Q12(scale).to_f32()),
                            late_level(age),
                        )
                    })
                    .collect()
            }
            (Self::Wall, 0) => (0..32).map(|age| wall(age, true)).collect(),
            (Self::Wall, 4 | 8) => (0..16).map(|age| wall(age, false)).collect(),
            _ => return None,
        };
        Some(clip(0, samples))
    }
}

/// Returns the MBarrier and Reflect kept color factor: control word `0x200 * (age - 8)` after age 8.
fn late_level(age: i32) -> f32 {
    color::inverse_level(0x200 * (age - 8).max(0))
}

/// Returns a Wall shell sample at its age.
///
/// Scale descends as `3 * (0x3000 - 0x200 * age) / 2` through age 15; the long
/// shell then holds `0x1800`. The control word is `0x800 + b / 2`, where `b`
/// descends as `0x1000 - 0x200 * age` over ages 0..=7 and rises by `0x200` per
/// age over the last eight ages.
fn wall(age: i32, long: bool) -> MeshSample {
    let scale = if age < 16 {
        3 * (0x3000 - 0x200 * age) / 2
    } else {
        0x1800
    };
    let last = if long { 24 } else { 8 };
    let blend = if age < 8 {
        0x1000 - 0x200 * age
    } else if age >= last {
        0x200 * (age - last)
    } else {
        0
    };
    sample(
        Vec3::ZERO,
        Vec3::splat(Q12(scale).to_f32()),
        color::inverse_level(0x800 + blend / 2),
    )
}

impl EffectBehavior for Shell {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let (sound, reveal, duration) = self.schedule();
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(sound)))?;
        }
        for (recipient, age) in context.recipient_ages(&SHELL_SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(RECIPIENT_FRAME))?;
            }
            if let Some(shell) = self.shell(age) {
                branch.start(shell)?;
            }
            if age == reveal {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SHELL_SPACING, duration)?,
        ))
    }
}
