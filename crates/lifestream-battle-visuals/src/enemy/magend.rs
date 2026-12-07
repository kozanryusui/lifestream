//! Defines MAGEND, a spray of blood drops that leaves the acting enemy for each recipient.
//!
//! No scene attack selects [`MAGEND`](crate::enemy::magend::MAGEND) (enemy effect `0x91`); it is
//! defined for mods. [`Magend`] runs a branch for each result recipient, starting four ticks apart.
//! Drops are simulated in native 16-bit words and drawn at native points in world axes once per
//! battle frame. The effect plays no sound.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=55 | Starts a drop at the acting enemy's current attachment selector 0 point plus a native offset `r % 200 - 100` per axis. |
//! | 55 | Reveals the recipient's result and ends every drop of the branch after its draw. |
//!
//! The root returns after the last branch ends.
//!
//! # Drops
//!
//! A drop's native velocity is `trunc(Ry(b) * Rx(a) * (0, 0, 100))` for the
//! native angles `a = 350 + r % 500` and `b = r % 500 - 250`, which sends it
//! up and forward along native +Z. A drop draws `CHI_1` group 0 facing the
//! camera at Q12 scale `0x200` and gray 128. After each draw its Y velocity
//! gains 3, it moves by its velocity and it retires when its native Y becomes
//! positive (below the floor) or when its branch has ended.
//!
//! # Differences
//!
//! - The original ends the drops through a completion flag that every
//!   branch shares: the first branch that ends also ends the drops of the
//!   later branches, which then draw once and end. Each branch here ends
//!   only its own drops (per-branch state).
//! - Drops older than the branch's last drop draw once more in the original
//!   before they see the completion flag, because they update before the
//!   branch in callback slot order. Lifestream ends them on the same tick
//!   (slot order).

use super::frames::{continued, world_frame, SpriteDraw};
use crate::native::{native, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{EffectOperation, SpriteAssetId},
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares MAGEND's drop bank and its dispatch entry.
///
/// Packed palette `0x3ff0 >> 6 = 255` equals the `CHI_1` palette origin 255,
/// so the bank binds row 0. Page word `0xac` selects additive blending.
pub(crate) static MAGEND: EffectScript = EffectScript {
    name: "magend",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        DROP.0,
        "ff7/data/battle/special/magend/chi_1.s",
        SpriteTextures::Single("ff7/data/battle/special/magend/chi_1.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&MAGEND_START),
};

/// Identifies the `CHI_1` drop bank.
const DROP: SpriteAssetId = SpriteAssetId(0);
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the branch age that starts the last drop and ends the branch.
const LAST_AGE: u32 = 55;

/// Plays recipient-spaced drop sprays and result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 0.
#[derive(Clone)]
struct Magend {
    /// Live drops: recipient branch, native position, native velocity and continuity key.
    drops: Vec<(usize, IVec3, IVec3, u16)>,
    /// Continuity key of the next started drop.
    keys: u16,
}

/// Supplies the state cloned at each start.
static MAGEND_START: Magend = Magend {
    drops: Vec::new(),
    keys: 0,
};

/// Returns `trunc(Ry(b) * Rx(a) * (0, 0, 100))` for native angles `a` and `b`.
///
/// `Rx(a)` maps `(0, 0, 100)` to `(0, -100 sin a, 100 cos a)`; `Ry(b)` then
/// turns the Z component into X.
fn velocity(a: i32, b: i32) -> IVec3 {
    let z = Q12(100 * TRIG.cos(Angle(a)).0).to_f32();
    let y = -Q12(100 * TRIG.sin(Angle(a)).0).to_f32();
    let (sin_b, cos_b) = (
        Q12(TRIG.sin(Angle(b)).0).to_f32(),
        Q12(TRIG.cos(Angle(b)).0).to_f32(),
    );
    IVec3::new((z * sin_b) as i32, y as i32, (z * cos_b) as i32)
}

impl EffectBehavior for Magend {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(world_frame());
        }
        let mut ended = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age > LAST_AGE {
                continue;
            }
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.first().cloned().flatten())
                .context("magend requires the acting actor's attachment selector 0")?;
            let jitter = IVec3::new(
                context.random.random_range(0..200) - 100,
                context.random.random_range(0..200) - 100,
                context.random.random_range(0..200) - 100,
            );
            let a = context.random.random_range(0..500) + 350;
            let b = context.random.random_range(0..500) - 250;
            self.drops.push((
                recipient,
                wrap(native(source) + jitter),
                velocity(a, b),
                self.keys,
            ));
            self.keys = self.keys.wrapping_add(1);
            if age == LAST_AGE {
                ended.push(recipient);
            }
        }
        for (_, position, velocity, key) in &mut self.drops {
            operations.push(continued(
                SpriteDraw::facing(
                    DROP,
                    0,
                    0,
                    *position,
                    Q12(0x200).to_f32(),
                    color::modulation(128),
                )
                .operation(),
                *key,
            ));
            velocity.y += 3;
            *position = wrap(*position + *velocity);
        }
        self.drops
            .retain(|(recipient, position, _, _)| position.y <= 0 && !ended.contains(recipient));
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        for recipient in ended {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(Flow::until(
            self.drops.is_empty() && context.recipients_done(&SPACING, LAST_AGE + 1)?,
        ))
    }
}
