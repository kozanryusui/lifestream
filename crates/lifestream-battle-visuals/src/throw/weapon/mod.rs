//! Defines the weapon models that the Throw command flies at its recipient.
//!
//! Each selector names a model family, a model and a motion. A script loads its
//! model twice: an opaque first half for the flight and an additive second half
//! for the fade. The behavior computes every draw of every model at age 0 from
//! the source point, the recipient point, the source's facing and the
//! recipient's size ([`path`]), then starts a mesh clip for each run of draws on
//! the same half, the sounds, the result reveal and, for spear motion 2, two
//! spiral trails ([`trail`]).
//!
//! # Families
//!
//! | Selectors | Family | Models | Motions |
//! | --- | --- | --- | --- |
//! | `0x00..=0x1f`, `0x30..=0x3d` | Sword | `h_sword01..15` | 0 |
//! | `0x20..=0x2f` | Gun-arm | `brhand01..15` | 0 or 1 by selector |
//! | `0x3e..=0x48` | Staff | `rod01..11` | 0 or 1 at random |
//! | `0x49..=0x56` | Spear | `weapon01..14` | 0, 1 or 2 by selector |
//! | `0x57..=0x64` | Shuriken | `shuriken01..14` | 0, 1 or 2 by selector |
//! | `0x65..=0x71` | Megaphone | `mega01..13` | 0 |
//! | `0x72..=0x7e` | Gun | `vin_gun01..13` | 0 |
//!
//! Selectors `0x10..=0x1f` reuse sword model 14, `0x30..=0x3d` sword model 0 and
//! `0x22` gun-arm model 0.
//! Selector `0x7f` has no effect.
//!
//! # Motions
//!
//! Speeds divide the source-to-recipient distance `d`; frames are battle frames.
//! "Half" is the frame from which the model draws its additive half with the
//! fade `(frame - half) * rate` (Q12, the RGB scales by
//! `max(255 - (fade >> 4), 0) / 255`).
//!
//! | Motion | Speed per frame | Moves after draws | Facing | Local Z | Half, rate | Result, sound |
//! | --- | --- | --- | --- | --- | --- | --- |
//! | Sword | `d / 4` | 0..=3 | flight | `0x17c` | 22, `0x200` | 4, `0x12` |
//! | Gun-arm 0 | `d / 12` | all | drawn path | `0x50` | none; first half fades from 24 by `0x2aa` | 13, `0x1e4` |
//! | Gun-arm 1 | `d / 18` | all | tumbling | `0x50` | 24, `0x2aa` | 18, `0x1e4` |
//! | Staff 0 | `d / 6` | 0..=5 | flight | `0x17c` | 22, `0x200` | 6, `0x32` |
//! | Staff 1 | `2d / 10` | all | flight, yaw `800` per frame | 0 | 6, `0xaa` | 5, `0x32` |
//! | Spear 0 | `d / 10` | 0..=9 | drawn path | `0x1a4` | 22, `0x200` | 11, `0x156` |
//! | Spear 1 | `d / 5` | 0..=4 | flight | `0x1a4` | 22, `0x200` | 5, `0x156` |
//! | Spear 2 | `3d / 7` | all | flight | `0x1a4` | 12, `0xe3` | 6, `0x156` |
//! | Shuriken 0 | `2d / 12` | all | flight, yaw `700` per frame, roll `-0x400` | 0 | 22, `0x200` | 7, `0x159` |
//! | Shuriken 1 | `3d / 12` | out 0..=11, back 12..=23 | as shuriken 0 | 0 | none | 20, `0x159`; also `0x159` on frame 6 |
//! | Shuriken 2 | 300 | all, draws 0..=4 | flight, X turn `700` per frame | 0 | 2, `0x200` | 26, `0x155` |
//! | Megaphone | `d / 20` | all | tumbling | 0 | 26, `0x400` | 21, `0xe1` |
//! | Gun | `d / 16` | all | tumbling | 0 | 22, `0x200` | 17, `0x112` |
//!
//! Every model draws frames 0..=30 except shuriken motion 1 (0..=24) and the
//! shuriken motion 2 lead (0..=4). Arcs, the staff's climb, the tumbling angles
//! and the shuriken motion 2 copies follow the rules in [`path`]. Sounds play at
//! the recipient point.
//!
//! # Differences
//!
//! - Random X and Z angle steps, the gun-arm's return step and the shuriken
//!   copies' jitter, speed and X angles come from the effect's visual random
//!   stream (randomness details).
//! - The spiral trails' X and Y Euler words come from scratch memory that the
//!   trail never writes; Lifestream uses zero (uninitialized values).
//! - Fixed-point rotation matrices and their rounding are replaced by float
//!   rotations, which can move a model or trail corner by about one native unit.

mod path;
mod trail;

use self::path::{Inputs, Motion, Plan};
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12Vec3;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, Timeline},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Defines the last frame of every motion owner.
const LAST_FRAME: u32 = 30;

/// Defines the trails' starting phases in `0x1000` units per turn.
const TRAIL_PHASES: [i32; 2] = [0, 0x800];

/// Flies a thrown model at the first recipient with one of its motions.
#[derive(Clone)]
struct Throw {
    /// Candidate motions; the staff chooses between two at random, other models have one.
    motions: &'static [Motion],
    /// Operations computed at age 0 that start on later frames.
    pending: Timeline,
}

impl Throw {
    /// Reads the age-0 native inputs from the source and the first recipient.
    fn inputs(context: &EffectContext) -> Result<Inputs> {
        let source = context
            .source
            .as_ref()
            .context("throw requires the source attachment")?;
        let recipient = context
            .recipient_points
            .first()
            .cloned()
            .flatten()
            .context("throw requires the recipient attachment")?;
        // Native (0, 0, -0x1000) is Bevy +Z; the source's facing turns it.
        let facing = source.rotation * Vec3::Z;
        Ok(Inputs {
            source: native(source.position),
            target: native(recipient.position),
            reference: Q12Vec3::from_vec3_trunc(Vec3::new(facing.x, -facing.y, -facing.z)).0,
            size: (recipient.extent / BATTLE_SCALE).round() as i32,
        })
    }

    /// Converts a plan to operations keyed by their start frame.
    fn schedule(&mut self, plan: Plan, source: IVec3) {
        for track in &plan.tracks {
            let mut start = 0;
            while let Some(first) = track.draws.get(start) {
                let run = track
                    .draws
                    .iter()
                    .skip(start)
                    .take_while(|draw| draw.second == first.second)
                    .count();
                let samples = track
                    .draws
                    .iter()
                    .skip(start)
                    .take(run)
                    .map(|draw| {
                        // The local offset turns with the model: native (0, 0, z) is Bevy (0, 0, -z).
                        let offset = draw.rotation * world(IVec3::new(0, 0, draw.offset));
                        MeshSample {
                            transform: Transform {
                                translation: world(draw.position - source) + offset,
                                rotation: draw.rotation,
                                scale: Vec3::ONE,
                            },
                            display_mix: color::keep(color::inverse_level(draw.fade)),
                            ..MeshSample::IDENTITY
                        }
                    })
                    .collect::<Vec<_>>();
                self.pending.at(
                    track.birth + start as u32,
                    Some(0),
                    EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::saved(0),
                        mesh: MeshAssetId(usize::from(first.second)),
                        animation: MeshAnimation::Samples(samples.into()),
                        ..MeshRecipe::DEFAULT
                    }),
                );
                start += run;
            }
        }
        for cue in &plan.cues {
            self.pending.at(
                cue.age,
                Some(0),
                EffectOperation::sound(SoundRecipe::at(cue.sound, EffectAnchor::saved(1))),
            );
            if cue.reveal {
                self.pending
                    .at(cue.age, Some(0), EffectOperation::RevealRecipient);
            }
        }
        if let Some(path) = &plan.trail {
            for phase in TRAIL_PHASES {
                self.pending.at(
                    0,
                    Some(0),
                    trail::spiral(path, source, phase).start(EffectAnchor::saved(0)),
                );
            }
        }
    }
}

impl EffectBehavior for Throw {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.recipients == 0 {
            return Ok(Flow::Return);
        }
        let age = context.age;
        if age == 0 {
            let Some(motion) = (!self.motions.is_empty())
                .then(|| {
                    self.motions
                        .get(context.random.random_range(0..self.motions.len()))
                })
                .flatten()
                .cloned()
            else {
                return Ok(Flow::Return);
            };
            let inputs = Self::inputs(context)?;
            let plan = motion.plan(&inputs, &mut context.random);
            self.schedule(plan, inputs.source);
            // The game flies the model at the lowest-lane recipient only.
            let mut branch = context.branch(Some(0), 0);
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(0),
                anchor: EffectAnchor::source(PointSelection::Attachment(0)),
            })?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(1),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            })?;
        }
        self.pending.start_due(context, age)?;
        Ok(Flow::until(age >= LAST_FRAME && self.pending.is_empty()))
    }
}

/// Declares a thrown model's opaque and additive copies with its motions.
macro_rules! weapon {
    ($name:ident, $path:literal, $($motion:ident),+) => {
        /// Declares a Throw model script; both starts play the same flight.
        static $name: EffectScript = EffectScript {
            name: $path,
            assets: &[
                EffectAsset::Mesh(MeshSource {
                    scale: 25.0,
                    ..MeshSource::new(0, $path, MeshBlend::Source)
                }),
                EffectAsset::Mesh(MeshSource {
                    scale: 25.0,
                    ..MeshSource::new(1, $path, MeshBlend::Fixed(EffectBlend::Additive))
                }),
            ],
            entries: &{
                /// Defines the behavior that the start entry clones.
                static START: Throw = Throw {
                    motions: &[$(Motion::$motion),+],
                    pending: Timeline::new(),
                };
                EffectScriptEntry::start(&START)
            },
        };
    };
}

weapon!(SWORD_01, "ff7/data/battle/h_sword01.rsd", Sword);
weapon!(SWORD_02, "ff7/data/battle/h_sword02.rsd", Sword);
weapon!(SWORD_03, "ff7/data/battle/h_sword03.rsd", Sword);
weapon!(SWORD_04, "ff7/data/battle/h_sword04.rsd", Sword);
weapon!(SWORD_05, "ff7/data/battle/h_sword05.rsd", Sword);
weapon!(SWORD_06, "ff7/data/battle/h_sword06.rsd", Sword);
weapon!(SWORD_07, "ff7/data/battle/h_sword07.rsd", Sword);
weapon!(SWORD_08, "ff7/data/battle/h_sword08.rsd", Sword);
weapon!(SWORD_09, "ff7/data/battle/h_sword09.rsd", Sword);
weapon!(SWORD_10, "ff7/data/battle/h_sword10.rsd", Sword);
weapon!(SWORD_11, "ff7/data/battle/h_sword11.rsd", Sword);
weapon!(SWORD_12, "ff7/data/battle/h_sword12.rsd", Sword);
weapon!(SWORD_13, "ff7/data/battle/h_sword13.rsd", Sword);
weapon!(SWORD_14, "ff7/data/battle/h_sword14.rsd", Sword);
weapon!(SWORD_15, "ff7/data/battle/h_sword15.rsd", Sword);
weapon!(GUN_ARM_01, "ff7/data/battle/brhand01.rsd", GunArmArc);
weapon!(GUN_ARM_02, "ff7/data/battle/brhand02.rsd", GunArmTumble);
weapon!(GUN_ARM_03, "ff7/data/battle/brhand03.rsd", GunArmArc);
weapon!(GUN_ARM_04, "ff7/data/battle/brhand04.rsd", GunArmTumble);
weapon!(GUN_ARM_05, "ff7/data/battle/brhand05.rsd", GunArmArc);
weapon!(GUN_ARM_06, "ff7/data/battle/brhand06.rsd", GunArmTumble);
weapon!(GUN_ARM_07, "ff7/data/battle/brhand07.rsd", GunArmTumble);
weapon!(GUN_ARM_08, "ff7/data/battle/brhand08.rsd", GunArmTumble);
weapon!(GUN_ARM_09, "ff7/data/battle/brhand09.rsd", GunArmArc);
weapon!(GUN_ARM_10, "ff7/data/battle/brhand10.rsd", GunArmTumble);
weapon!(GUN_ARM_11, "ff7/data/battle/brhand11.rsd", GunArmArc);
weapon!(GUN_ARM_12, "ff7/data/battle/brhand12.rsd", GunArmTumble);
weapon!(GUN_ARM_13, "ff7/data/battle/brhand13.rsd", GunArmArc);
weapon!(GUN_ARM_14, "ff7/data/battle/brhand14.rsd", GunArmTumble);
weapon!(GUN_ARM_15, "ff7/data/battle/brhand15.rsd", GunArmTumble);
weapon!(
    STAFF_01,
    "ff7/data/battle/rod01.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_02,
    "ff7/data/battle/rod02.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_03,
    "ff7/data/battle/rod03.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_04,
    "ff7/data/battle/rod04.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_05,
    "ff7/data/battle/rod05.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_06,
    "ff7/data/battle/rod06.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_07,
    "ff7/data/battle/rod07.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_08,
    "ff7/data/battle/rod08.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_09,
    "ff7/data/battle/rod09.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_10,
    "ff7/data/battle/rod10.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(
    STAFF_11,
    "ff7/data/battle/rod11.rsd",
    StaffStraight,
    StaffSpin
);
weapon!(SPEAR_01, "ff7/data/battle/weapon01.rsd", SpearArc);
weapon!(SPEAR_02, "ff7/data/battle/weapon02.rsd", SpearArc);
weapon!(SPEAR_03, "ff7/data/battle/weapon03.rsd", SpearArc);
weapon!(SPEAR_04, "ff7/data/battle/weapon04.rsd", SpearStraight);
weapon!(SPEAR_05, "ff7/data/battle/weapon05.rsd", SpearArc);
weapon!(SPEAR_06, "ff7/data/battle/weapon06.rsd", SpearStraight);
weapon!(SPEAR_07, "ff7/data/battle/weapon07.rsd", SpearArc);
weapon!(SPEAR_08, "ff7/data/battle/weapon08.rsd", SpearArc);
weapon!(SPEAR_09, "ff7/data/battle/weapon09.rsd", SpearArc);
weapon!(SPEAR_10, "ff7/data/battle/weapon10.rsd", SpearArc);
weapon!(SPEAR_11, "ff7/data/battle/weapon11.rsd", SpearStraight);
weapon!(SPEAR_12, "ff7/data/battle/weapon12.rsd", SpearArc);
weapon!(SPEAR_13, "ff7/data/battle/weapon13.rsd", SpearThrough);
weapon!(SPEAR_14, "ff7/data/battle/weapon14.rsd", SpearArc);
weapon!(
    SHURIKEN_01,
    "ff7/data/battle/shuriken01.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_02,
    "ff7/data/battle/shuriken02.rsd",
    ShurikenReturn
);
weapon!(
    SHURIKEN_03,
    "ff7/data/battle/shuriken03.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_04,
    "ff7/data/battle/shuriken04.rsd",
    ShurikenReturn
);
weapon!(
    SHURIKEN_05,
    "ff7/data/battle/shuriken05.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_06,
    "ff7/data/battle/shuriken06.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_07,
    "ff7/data/battle/shuriken07.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_08,
    "ff7/data/battle/shuriken08.rsd",
    ShurikenStraight
);
weapon!(SHURIKEN_09, "ff7/data/battle/shuriken09.rsd", ShurikenBurst);
weapon!(
    SHURIKEN_10,
    "ff7/data/battle/shuriken10.rsd",
    ShurikenReturn
);
weapon!(SHURIKEN_11, "ff7/data/battle/shuriken11.rsd", ShurikenBurst);
weapon!(
    SHURIKEN_12,
    "ff7/data/battle/shuriken12.rsd",
    ShurikenReturn
);
weapon!(
    SHURIKEN_13,
    "ff7/data/battle/shuriken13.rsd",
    ShurikenStraight
);
weapon!(
    SHURIKEN_14,
    "ff7/data/battle/shuriken14.rsd",
    ShurikenStraight
);
weapon!(MEGAPHONE_01, "ff7/data/battle/mega01.rsd", Megaphone);
weapon!(MEGAPHONE_02, "ff7/data/battle/mega02.rsd", Megaphone);
weapon!(MEGAPHONE_03, "ff7/data/battle/mega03.rsd", Megaphone);
weapon!(MEGAPHONE_04, "ff7/data/battle/mega04.rsd", Megaphone);
weapon!(MEGAPHONE_05, "ff7/data/battle/mega05.rsd", Megaphone);
weapon!(MEGAPHONE_06, "ff7/data/battle/mega06.rsd", Megaphone);
weapon!(MEGAPHONE_07, "ff7/data/battle/mega07.rsd", Megaphone);
weapon!(MEGAPHONE_08, "ff7/data/battle/mega08.rsd", Megaphone);
weapon!(MEGAPHONE_09, "ff7/data/battle/mega09.rsd", Megaphone);
weapon!(MEGAPHONE_10, "ff7/data/battle/mega10.rsd", Megaphone);
weapon!(MEGAPHONE_11, "ff7/data/battle/mega11.rsd", Megaphone);
weapon!(MEGAPHONE_12, "ff7/data/battle/mega12.rsd", Megaphone);
weapon!(MEGAPHONE_13, "ff7/data/battle/mega13.rsd", Megaphone);
weapon!(GUN_01, "ff7/data/battle/vin_gun01.rsd", Gun);
weapon!(GUN_02, "ff7/data/battle/vin_gun02.rsd", Gun);
weapon!(GUN_03, "ff7/data/battle/vin_gun03.rsd", Gun);
weapon!(GUN_04, "ff7/data/battle/vin_gun04.rsd", Gun);
weapon!(GUN_05, "ff7/data/battle/vin_gun05.rsd", Gun);
weapon!(GUN_06, "ff7/data/battle/vin_gun06.rsd", Gun);
weapon!(GUN_07, "ff7/data/battle/vin_gun07.rsd", Gun);
weapon!(GUN_08, "ff7/data/battle/vin_gun08.rsd", Gun);
weapon!(GUN_09, "ff7/data/battle/vin_gun09.rsd", Gun);
weapon!(GUN_10, "ff7/data/battle/vin_gun10.rsd", Gun);
weapon!(GUN_11, "ff7/data/battle/vin_gun11.rsd", Gun);
weapon!(GUN_12, "ff7/data/battle/vin_gun12.rsd", Gun);
weapon!(GUN_13, "ff7/data/battle/vin_gun13.rsd", Gun);

/// Sword scripts by model index.
static SWORDS: [&EffectScript; 15] = [
    &SWORD_01, &SWORD_02, &SWORD_03, &SWORD_04, &SWORD_05, &SWORD_06, &SWORD_07, &SWORD_08,
    &SWORD_09, &SWORD_10, &SWORD_11, &SWORD_12, &SWORD_13, &SWORD_14, &SWORD_15,
];

/// Gun-arm scripts by model index.
static GUN_ARMS: [&EffectScript; 15] = [
    &GUN_ARM_01,
    &GUN_ARM_02,
    &GUN_ARM_03,
    &GUN_ARM_04,
    &GUN_ARM_05,
    &GUN_ARM_06,
    &GUN_ARM_07,
    &GUN_ARM_08,
    &GUN_ARM_09,
    &GUN_ARM_10,
    &GUN_ARM_11,
    &GUN_ARM_12,
    &GUN_ARM_13,
    &GUN_ARM_14,
    &GUN_ARM_15,
];

/// Staff scripts by model index.
static STAFFS: [&EffectScript; 11] = [
    &STAFF_01, &STAFF_02, &STAFF_03, &STAFF_04, &STAFF_05, &STAFF_06, &STAFF_07, &STAFF_08,
    &STAFF_09, &STAFF_10, &STAFF_11,
];

/// Spear scripts by model index.
static SPEARS: [&EffectScript; 14] = [
    &SPEAR_01, &SPEAR_02, &SPEAR_03, &SPEAR_04, &SPEAR_05, &SPEAR_06, &SPEAR_07, &SPEAR_08,
    &SPEAR_09, &SPEAR_10, &SPEAR_11, &SPEAR_12, &SPEAR_13, &SPEAR_14,
];

/// Shuriken scripts by model index.
static SHURIKENS: [&EffectScript; 14] = [
    &SHURIKEN_01,
    &SHURIKEN_02,
    &SHURIKEN_03,
    &SHURIKEN_04,
    &SHURIKEN_05,
    &SHURIKEN_06,
    &SHURIKEN_07,
    &SHURIKEN_08,
    &SHURIKEN_09,
    &SHURIKEN_10,
    &SHURIKEN_11,
    &SHURIKEN_12,
    &SHURIKEN_13,
    &SHURIKEN_14,
];

/// Megaphone scripts by model index.
static MEGAPHONES: [&EffectScript; 13] = [
    &MEGAPHONE_01,
    &MEGAPHONE_02,
    &MEGAPHONE_03,
    &MEGAPHONE_04,
    &MEGAPHONE_05,
    &MEGAPHONE_06,
    &MEGAPHONE_07,
    &MEGAPHONE_08,
    &MEGAPHONE_09,
    &MEGAPHONE_10,
    &MEGAPHONE_11,
    &MEGAPHONE_12,
    &MEGAPHONE_13,
];

/// Gun scripts by model index.
static GUNS: [&EffectScript; 13] = [
    &GUN_01, &GUN_02, &GUN_03, &GUN_04, &GUN_05, &GUN_06, &GUN_07, &GUN_08, &GUN_09, &GUN_10,
    &GUN_11, &GUN_12, &GUN_13,
];

/// Resolves a Throw selector, the thrown weapon's index, to its model script.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    let index = usize::from(selector);
    match selector {
        // Selectors 0x00 and 0x01 share model zero; 0x10..=0x1f reuse model 14.
        0x00..=0x01 | 0x30..=0x3d => SWORDS.first().copied(),
        0x02..=0x0f => SWORDS.get(index - 1).copied(),
        0x10..=0x1f => SWORDS.get(14).copied(),
        // Selector 0x22 reuses model zero, so later selectors sit one model lower.
        0x20 | 0x22 => GUN_ARMS.first().copied(),
        0x21 => GUN_ARMS.get(1).copied(),
        0x23..=0x2f => GUN_ARMS.get(index - 0x21).copied(),
        0x3e..=0x48 => STAFFS.get(index - 0x3e).copied(),
        0x49..=0x56 => SPEARS.get(index - 0x49).copied(),
        0x57..=0x64 => SHURIKENS.get(index - 0x57).copied(),
        0x65..=0x71 => MEGAPHONES.get(index - 0x65).copied(),
        0x72..=0x7e => GUNS.get(index - 0x72).copied(),
        _ => None,
    }
}
