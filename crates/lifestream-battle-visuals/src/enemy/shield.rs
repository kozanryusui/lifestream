//! Defines SHIELD and PUNCH, thrown shields or rocket fists that fly from the acting enemy to each recipient.
//!
//! Shield Throw and W-Shield Throw play [`SHIELD`](crate::enemy::shield::SHIELD) and
//! [`W_SHIELD`](crate::enemy::shield::W_SHIELD) (enemy effects `0x7f` and `0x80`); Rocket Punch and
//! W Rocket Punch play [`PUNCH`](crate::enemy::shield::PUNCH) and
//! [`W_PUNCH`](crate::enemy::shield::W_PUNCH) (enemy effects `0x81` and `0x82`). [`Shield`] runs a
//! branch for each result recipient, starting four ticks apart, and simulates every child of the
//! cast. A [`Family`] holds the values in which the families differ:
//!
//! | Value | SHIELD | PUNCH |
//! | --- | --- | --- |
//! | Meshes | `MAG_A`, `MAG_B` | `GARDL`, `GARDR` |
//! | Extra rotation `E` | native Euler `(-0x400, 0, 0)` | native Euler `(0, 0x800, 0)` |
//! | Start sound | `0x142` | `0x163` |
//! | Recipient impact | common impact `0x46` | common impact `0x3a` |
//! | Overlay channels | green and blue | red |
//!
//! # Recipient branch timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | Invocation 0 | Plays the start sound at the acting enemy. |
//! | 0 | Starts projectile 0 at the acting enemy's attachment selector 6 point and, for `W_SHIELD` and `W_PUNCH`, projectile 1 at its attachment selector 7 point. Starts common impact `0x27` at each projectile start point. |
//! | 6 | Starts the overlay; starts the recipient impact at the recipient at Q12 scale `0x1000`; reveals the recipient's result and plays sound `0x14` at the recipient. |
//! | 7..=10 | Moves the camera focus by native Y `+80`, `-60`, `+40` and `-20`. |
//! | 30 | Ends the branch. |
//!
//! # Children
//!
//! - A projectile has the step `v = trunc((target - start) / 6)` per axis
//!   toward the recipient's attachment selector 0 point. On each of its six
//!   ticks it moves by `v`, then starts a mesh at its new point.
//! - Mesh `m` of projectile `p` draws four ticks at its birth point, turned
//!   by the direction basis of `v` after `E`, at Q12 scale `0x1000`. Age 0
//!   draws unblended mesh `p` at fade control 0; ages 1..=3 draw additive
//!   mesh `p` at fade control `0x300 * a` (see [`fade`]).
//! - The overlay draws four ticks with channel value `16 * i`, where `i`
//!   starts at 8 and falls by 2 after each draw: 128, 96, 64 and 32.
//!
//! # Differences
//!
//! - The original keeps the overlay value `i` in a value that recipient
//!   branches share. SHIELD's starts never reset it, so earlier casts change
//!   later ones. Each branch starts its own value at 8 (shared state between
//!   recipient branches; shared-buffer side effects between casts).
//! - `W_SHIELD` sets a value that makes later `SHIELD` casts throw two
//!   projectiles as well; `SHIELD` always throws one (shared-buffer side
//!   effects between casts).
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::re_do::{capture_world, clip, overlay, overlay_quad, WORLD};
use crate::direction_basis;
use crate::native::{native, world};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    color,
    recipe::{
        ActorVisual, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, MeshAssetId,
        PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares a projectile mesh `asset` with the descriptor multiplier 25 and blend `blend`.
///
/// Descriptor flags `0x00b1` select the additive blend; `0x00b4` keep the
/// loaded material, which has no blending.
const fn mesh(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Declares SHIELD's projectile meshes and the overlay quad.
static SHIELD_ASSETS: [EffectAsset; 5] = [
    mesh(
        0,
        "ff7/data/battle/mag_a.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    mesh(
        1,
        "ff7/data/battle/mag_b.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    mesh(
        2,
        "ff7/data/battle/mag_a.rsd",
        MeshBlend::Fixed(EffectBlend::Opaque),
    ),
    mesh(
        3,
        "ff7/data/battle/mag_b.rsd",
        MeshBlend::Fixed(EffectBlend::Opaque),
    ),
    overlay_quad(OVERLAY),
];

/// Declares PUNCH's projectile meshes and the overlay quad.
static PUNCH_ASSETS: [EffectAsset; 5] = [
    mesh(
        0,
        "ff7/data/battle/gardl.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    mesh(
        1,
        "ff7/data/battle/gardr.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    mesh(
        2,
        "ff7/data/battle/gardl.rsd",
        MeshBlend::Fixed(EffectBlend::Opaque),
    ),
    mesh(
        3,
        "ff7/data/battle/gardr.rsd",
        MeshBlend::Fixed(EffectBlend::Opaque),
    ),
    overlay_quad(OVERLAY),
];

/// Declares Shield Throw: one shield for each recipient.
pub(crate) static SHIELD: EffectScript = EffectScript {
    name: "shield",
    assets: &SHIELD_ASSETS,
    entries: &EffectScriptEntry::start(&SHIELD_TEMPLATE),
};

/// Declares W-Shield Throw: two shields for each recipient.
pub(crate) static W_SHIELD: EffectScript = EffectScript {
    name: "w_shield",
    assets: &SHIELD_ASSETS,
    entries: &EffectScriptEntry::start(&W_SHIELD_TEMPLATE),
};

/// Declares Rocket Punch: one fist for each recipient.
pub(crate) static PUNCH: EffectScript = EffectScript {
    name: "punch",
    assets: &PUNCH_ASSETS,
    entries: &EffectScriptEntry::start(&PUNCH_TEMPLATE),
};

/// Declares W Rocket Punch: two fists for each recipient.
pub(crate) static W_PUNCH: EffectScript = EffectScript {
    name: "w_punch",
    assets: &PUNCH_ASSETS,
    entries: &EffectScriptEntry::start(&W_PUNCH_TEMPLATE),
};

/// Supplies the empty Shield Throw invocation state cloned at each start.
static SHIELD_TEMPLATE: Shield = Shield::new(&SHIELD_FAMILY, false);
/// Supplies the empty W-Shield Throw invocation state cloned at each start.
static W_SHIELD_TEMPLATE: Shield = Shield::new(&SHIELD_FAMILY, true);
/// Supplies the empty Rocket Punch invocation state cloned at each start.
static PUNCH_TEMPLATE: Shield = Shield::new(&PUNCH_FAMILY, false);
/// Supplies the empty W Rocket Punch invocation state cloned at each start.
static W_PUNCH_TEMPLATE: Shield = Shield::new(&PUNCH_FAMILY, true);

/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(4);
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 30;
/// Defines the travel ticks; the branch hits on this age.
const TRAVEL_TICKS: i32 = 6;
/// Defines the mesh lifetime.
const MESH_TICKS: i32 = 4;
/// Lists the camera focus native Y offsets of overlay ages 0..=3.
const SHAKE: [f32; 4] = [80.0, -60.0, 40.0, -20.0];

/// Holds the values in which SHIELD and PUNCH differ.
struct Family {
    /// Extra native Euler rotation `E` after the direction basis.
    turn: IVec3,
    /// Sound played at the acting enemy on invocation age 0.
    sound: u16,
    /// Common impact row started at the recipient.
    impact: u8,
    /// Overlay RGB per unit of channel value.
    tint: Vec3,
}

/// Supplies the SHIELD values.
static SHIELD_FAMILY: Family = Family {
    turn: IVec3::new(-0x400, 0, 0),
    sound: 0x142,
    impact: 0x46,
    tint: Vec3::new(0.0, 1.0, 1.0),
};

/// Supplies the PUNCH values.
static PUNCH_FAMILY: Family = Family {
    turn: IVec3::new(0, 0x800, 0),
    sound: 0x163,
    impact: 0x3a,
    tint: Vec3::X,
};

/// Plays every recipient branch and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selectors 6
/// and 7 and each recipient's attachment selector 0.
#[derive(Clone)]
struct Shield {
    /// Values of the played family.
    family: &'static Family,
    /// Throws projectile 1 as well when true.
    double: bool,
    /// Live projectiles.
    projectiles: Vec<Projectile>,
    /// Live meshes: projectile index, native point, native step and age.
    meshes: Vec<(usize, IVec3, IVec3, i32)>,
    /// Live overlays: overlay value `i` and age.
    overlays: Vec<(i32, i32)>,
}

/// Stores a projectile.
#[derive(Clone)]
struct Projectile {
    /// Projectile index 0 or 1.
    index: usize,
    /// Native position.
    position: IVec3,
    /// Native step `v`.
    step: IVec3,
    /// Projectile age.
    age: i32,
}

impl Shield {
    /// Returns the empty invocation state of `family`.
    const fn new(family: &'static Family, double: bool) -> Self {
        Self {
            family,
            double,
            projectiles: Vec::new(),
            meshes: Vec::new(),
            overlays: Vec::new(),
        }
    }

    /// Runs the timeline of the recipient branch `recipient` at branch age `age`.
    fn branch(
        &mut self,
        context: &mut EffectContext,
        recipient: usize,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) -> Result<()> {
        if age == 0 {
            let target = context
                .recipient_points
                .get(recipient)
                .cloned()
                .flatten()
                .and_then(|point| point.attachments.first().cloned().flatten())
                .map(native)
                .context("shield requires the recipient's attachment selector 0")?;
            let count = if self.double { 2 } else { 1 };
            for index in 0..count {
                let start = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(6 + index).cloned().flatten())
                    .map(native)
                    .context("shield requires the acting actor's attachment selectors 6 and 7")?;
                self.projectiles.push(Projectile {
                    index,
                    position: start,
                    // Integer division truncates toward zero on each axis.
                    step: (target - start) / TRAVEL_TICKS,
                    age: 0,
                });
                operations.push(EffectOperation::ActorVisual(ActorVisual::Impact {
                    visual: 0x27,
                    scale: 1.0,
                    anchor: EffectAnchor::frame(WORLD, world(start)).unshifted(),
                    mirror: false,
                }));
            }
        }
        if age == TRAVEL_TICKS as u32 {
            self.overlays.push((8, 0));
            let mut branch = context.branch(Some(recipient), 0);
            branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                self.family.impact,
                0x1000,
            )))?;
            branch.start(EffectOperation::RevealRecipient)?;
            branch.start(EffectOperation::sound(SoundRecipe::at(
                0x14,
                EffectAnchor::recipient(PointSelection::Attachment(0)),
            )))?;
        }
        // The focus offset of overlay age a reaches the view on tick a + 1.
        if age == TRAVEL_TICKS as u32 + 1 {
            let samples = SHAKE
                .iter()
                .map(|offset| CameraOffset {
                    // Native Y points down: Bevy Y moves by -offset * 0.01.
                    focus: Vec3::new(0.0, -offset * BATTLE_SCALE, 0.0),
                    ..CameraOffset::ZERO
                })
                .collect::<Vec<_>>();
            operations.push(EffectOperation::Camera(CameraRecipe {
                ticks: samples.len() as u16,
                samples: Cow::Owned(samples),
            }));
        }
        Ok(())
    }

    /// Moves the projectiles and draws the meshes and the overlays.
    fn draw(&mut self, operations: &mut Vec<EffectOperation>) {
        for projectile in &mut self.projectiles {
            projectile.position += projectile.step;
            self.meshes
                .push((projectile.index, projectile.position, projectile.step, 0));
            projectile.age += 1;
        }
        self.projectiles
            .retain(|projectile| projectile.age < TRAVEL_TICKS);
        let turn = euler_yxz(self.family.turn);
        for (index, point, step, age) in &mut self.meshes {
            let rotation =
                direction_basis(step.as_vec3()).map(|basis| from_native_matrix(&basis) * turn);
            let (mesh, control) = if *age == 0 {
                (*index + 2, 0)
            } else {
                (*index, 0x300 * *age)
            };
            operations.push(clip(
                MeshAssetId(mesh),
                *point,
                rotation,
                Vec3::splat(4096.0),
                color::control_mix(control),
            ));
            *age += 1;
        }
        self.meshes.retain(|(_, _, _, age)| *age < MESH_TICKS);
        for (value, age) in &mut self.overlays {
            let color = self.family.tint * color::flat(16 * *value);
            operations.push(overlay(OVERLAY, color));
            *value -= 2;
            *age += 1;
        }
        self.overlays.retain(|(_, age)| *age < MESH_TICKS);
    }
}

impl EffectBehavior for Shield {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(capture_world());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                self.family.sound,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age < BRANCH_TICKS {
                self.branch(context, recipient, age, &mut operations)?;
            }
        }
        self.draw(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = context.recipients_done(&SPACING, BRANCH_TICKS)?
            && self.projectiles.is_empty()
            && self.meshes.is_empty()
            && self.overlays.is_empty();
        Ok(Flow::until(done))
    }
}
