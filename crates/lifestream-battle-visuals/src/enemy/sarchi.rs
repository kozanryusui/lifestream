//! Defines SARCHI and SCORP, swaying search beams from the acting enemy that leave hit sparks along their ends.
//!
//! Search plays [`SARCHI`](crate::enemy::sarchi::SARCHI) (enemy effect `0x11`) and Search Scope
//! plays [`SCORP`](crate::enemy::sarchi::SCORP) (`0x4b`). Both start four beam meshes at the acting
//! enemy's attachment selector 9 point `S`, aimed at a point `T`:
//!
//! | Variant | `T` | Owners | Results |
//! | --- | --- | --- | --- |
//! | [`SARCHI`](crate::enemy::sarchi::SARCHI) | Each recipient's attachment selector 0 | A sweep per recipient branch, four ticks apart | Reveals the branch recipient on sweep age 16 |
//! | [`SCORP`](crate::enemy::sarchi::SCORP) | Truncated mean of the recipients' attachment selector 0 points | A mask-wide sweep | Reveals every recipient on age 32 |
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x62` at the acting enemy and mixes the arena toward black to stage fade `0x400` over 10 ticks. |
//! | 0..=31 | Each sweep draws its four beams and starts sparks. |
//! | 40 | Returns the arena colors over 10 ticks; the root returns when the last sweep and spark end. |
//!
//! # Beams
//!
//! A sweep saves `D = |T - S|` (signed words) and the direction basis `O` of
//! `T - S`. Beam `i` in `0..=3` draws on sweep ages `a = 0..=31` with sign
//! `g = -1` for `i < 2`, else `+1`:
//!
//! - `p = trunc(sin(0x100 * a) / 40) * g` and `y = (sin(0x80 * a) >> n) * g`, with `n = 5` for
//!   [`SARCHI`](crate::enemy::sarchi::SARCHI) and 4 for [`SCORP`](crate::enemy::sarchi::SCORP);
//! - turn `O * E(p - 0x400, y, 0)` (Euler: Z, then X, then Y turns);
//! - Q12 scale `(w, i16(trunc(D * 5376 / 2800)), w)`;
//! - inverse control `0x1000 - 32 * I` for even beams and `0x1000 - 24 * I`
//!   for odd beams, following [`color::inverse_level`].
//!
//! | Variant | Even beams | Odd beams |
//! | --- | --- | --- |
//! | [`SARCHI`](crate::enemy::sarchi::SARCHI) | `SARCHI2`, `w = 0x1400` | `SARCHI`, `w = 0x1e00` |
//! | [`SCORP`](crate::enemy::sarchi::SCORP) | `SARCHI33`, `w = 0x3000` | `SARCHI2`, `w = 0x4000` |
//!
//! The beams draw in index order; each beam adds 1 to the sweep intensity
//! `I` after its draws on ages 0..=7 and subtracts 1 after ages 25..=31, so
//! later beams of a tick read the earlier beams' changes. After each draw an
//! even beam starts a spark at `S + O * E(p, y, 0) * (0, 0, D)`, truncated.
//!
//! # Sparks
//!
//! A spark stays at its birth point, camera-facing at raw gray 128.
//! [`SARCHI`](crate::enemy::sarchi::SARCHI) plays `HIT11` groups 0..=7 at Q12 scale `0x1800`;
//! [`SCORP`](crate::enemy::sarchi::SCORP) plays `HIT11` at Q12 scale `0x2400`, then `BAKU11` at the
//! same point.
//!
//! # Differences
//!
//! - The original keeps `I` and `O` in words that no cast resets and that
//!   every sweep of a cast changes. Each sweep here starts with `I = 0` and
//!   its own basis (shared state between casts and between recipient
//!   branches).
//! - The children update in callback slot order. Lifestream updates them in
//!   creation order and starts the sparks on their birth tick (slot order).

use super::frames::{continued, world_frame, MeshDraw, WORLD};
use crate::native::{native, word, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAssetId,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use crate::direction_basis;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares enemy effect `0x11`: a sweep per recipient.
///
/// Mesh descriptors have flags `0x00b1` (additive) and multiplier 25. The
/// `HIT11` descriptor has flags `0x2a39` (additive); packed palette `0x7808`
/// selects row 0.
pub(crate) static SARCHI: EffectScript = EffectScript {
    name: "sarchi",
    assets: &[
        mesh(EVEN.0, "ff7/data/battle/special/sarchi/sarchi2.rsd"),
        mesh(ODD.0, "ff7/data/battle/special/sarchi/sarchi.rsd"),
        sprite(
            HIT.0,
            "ff7/data/battle/special/sarchi/hit11.s",
            "ff7/data/battle/special/sarchi/hit1.tex",
            8,
        ),
    ],
    entries: &EffectScriptEntry::start(&SEARCH_TEMPLATE),
};

/// Declares enemy effect `0x4b`: a mask-wide sweep with two-phase sparks.
///
/// Mesh descriptors have flags `0x00b1` (additive) and multiplier 25;
/// `SARCHI33` resolves at the battle root. Sprite descriptors have flags
/// `0xaa39` (additive). `HIT1` and `BAKU1` have a single palette row.
pub(crate) static SCORP: EffectScript = EffectScript {
    name: "scorp",
    assets: &[
        mesh(EVEN.0, "ff7/data/battle/sarchi33.rsd"),
        mesh(ODD.0, "ff7/data/battle/special/scorp/sarchi2.rsd"),
        sprite(
            HIT.0,
            "ff7/data/battle/special/scorp/hit11.s",
            "ff7/data/battle/special/scorp/hit1.tex",
            8,
        ),
        sprite(
            BLAST.0,
            "ff7/data/battle/special/scorp/baku11.s",
            "ff7/data/battle/special/scorp/baku1.tex",
            12,
        ),
    ],
    entries: &EffectScriptEntry::start(&SCOPE_TEMPLATE),
};

/// Declares an additive mesh.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a single-row sprite bank with its group count.
const fn sprite(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range {
            start: 0,
            end: groups,
        },
        EffectBlend::Additive,
    ))
}

/// Identifies the even beams' mesh.
const EVEN: MeshAssetId = MeshAssetId(0);
/// Identifies the odd beams' mesh.
const ODD: MeshAssetId = MeshAssetId(1);
/// Identifies the `HIT11` bank.
const HIT: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `BAKU11` bank of [`SCORP`].
const BLAST: SpriteAssetId = SpriteAssetId(1);

/// Defines the recipient branch spacing of [`SARCHI`].
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the age that returns the arena colors.
const RETURN_AGE: u32 = 40;
/// Defines the arena fade's rise and fall duration in battle frames.
const FADE_TICKS: u32 = 10;
/// Defines the beam draws of a sweep.
const SWEEP_TICKS: i32 = 32;
/// Defines the `HIT11` groups that a [`SCORP`] spark plays before `BAKU11`.
const HIT_GROUPS: u16 = 8;

/// Describes the differences between the two variants.
struct Style {
    /// Starts a sweep per recipient instead of a mask-wide sweep.
    per_recipient: bool,
    /// Sweep age that reveals the results.
    reveal: i32,
    /// Right shift of the yaw sine.
    yaw_shift: i32,
    /// Q12 X/Z scale of the even and odd beams.
    widths: [i32; 2],
    /// Q12 spark scale.
    spark: i32,
    /// Plays `BAKU11` after `HIT11`.
    blast: bool,
}

/// Describes [`SARCHI`].
static SEARCH: Style = Style {
    per_recipient: true,
    reveal: 16,
    yaw_shift: 5,
    widths: [0x1400, 0x1e00],
    spark: 0x1800,
    blast: false,
};

/// Describes [`SCORP`].
static SCOPE: Style = Style {
    per_recipient: false,
    reveal: 32,
    yaw_shift: 4,
    widths: [0x3000, 0x4000],
    spark: 0x2400,
    blast: true,
};

/// Plays the sweeps of a variant.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Sarchi {
    /// Variant description.
    style: &'static Style,
    /// Live sweeps.
    sweeps: Vec<Sweep>,
    /// `BAKU11` phases that start after a delay: ticks left and the operation.
    sparks: Vec<(u16, EffectOperation)>,
}

/// Supplies the empty [`SARCHI`] state cloned at each start.
static SEARCH_TEMPLATE: Sarchi = Sarchi {
    style: &SEARCH,
    sweeps: Vec::new(),
    sparks: Vec::new(),
};

/// Supplies the empty [`SCORP`] state cloned at each start.
static SCOPE_TEMPLATE: Sarchi = Sarchi {
    style: &SCOPE,
    sweeps: Vec::new(),
    sparks: Vec::new(),
};

/// Stores a sweep of four beams.
#[derive(Clone)]
struct Sweep {
    /// Recipient branch that owns the sweep; `None` for the mask-wide sweep.
    recipient: Option<usize>,
    /// Native source point `S`.
    source: IVec3,
    /// Native direction basis `O`.
    basis: Mat3,
    /// Native distance `D`.
    distance: i32,
    /// Sweep intensity `I`.
    intensity: i32,
    /// Sweep age.
    age: i32,
    /// First of the four continuity keys of the beams.
    key: u16,
}

/// Builds a stationary sprite that plays `bank` once at a native point with a Q12 scale.
fn spark(bank: SpriteAssetId, point: IVec3, scale: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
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

impl Sweep {
    /// Saves a sweep from `source` toward `target`, both native, whose beams use continuity keys `key..key + 4`.
    fn new(recipient: Option<usize>, source: IVec3, target: IVec3, key: u16) -> Self {
        // The original narrows the difference and the root to signed words.
        let difference = wrap(target - source);
        let distance = word(difference.as_vec3().length() as i32);
        Self {
            recipient,
            source,
            basis: direction_basis(difference.as_vec3()).unwrap_or(Mat3::ZERO),
            distance,
            intensity: 0,
            age: 0,
            key,
        }
    }

    /// Draws the four beams and returns their operations and spark births.
    fn draw(&mut self, style: &Style) -> (Vec<EffectOperation>, Vec<IVec3>) {
        let mut operations = Vec::new();
        let mut sparks = Vec::new();
        let age = self.age;
        let basis = from_native_matrix(&self.basis);
        let length = Q12(word((self.distance * 5376) / 2800)).to_f32();
        for beam in 0..4 {
            let sign = if beam < 2 { -1 } else { 1 };
            let pitch = (Trig::F64RoundMasked.sin(Angle(0x100 * age)).0 / 40) * sign;
            let yaw = (Trig::F64RoundMasked.sin(Angle(0x80 * age)).0 >> style.yaw_shift) * sign;
            let even = beam % 2 == 0;
            let (mesh, width, step) = if even {
                (EVEN, style.widths[0], 32)
            } else {
                (ODD, style.widths[1], 24)
            };
            let width = Q12(width).to_f32();
            operations.push(continued(
                MeshDraw {
                    mesh,
                    point: self.source,
                    rotation: basis * euler_yxz(IVec3::new(pitch - 0x400, yaw, 0)),
                    scale: Vec3::new(width, length, width),
                    factor: color::inverse_level(0x1000 - step * self.intensity),
                }
                .operation(),
                self.key + beam,
            ));
            if even {
                // Native local (0, 0, D) converts to Bevy (0, 0, -D) at the battle scale.
                let end = world(self.source)
                    + basis
                        * euler_yxz(IVec3::new(pitch, yaw, 0))
                        * Vec3::new(0.0, 0.0, -(self.distance as f32) * BATTLE_SCALE);
                sparks.push(native(end));
            }
            if age < 8 {
                self.intensity += 1;
            }
            if age > 24 {
                self.intensity -= 1;
            }
        }
        self.age += 1;
        (operations, sparks)
    }
}

impl EffectBehavior for Sarchi {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let style = self.style;
        let source = context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(9).cloned().flatten())
            .map(native);
        if age == 0 {
            let mut root = context.branch(None, 0);
            root.start(world_frame())?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x62,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            // Stage fade 0x400 is the weight (0x400 >> 4) / 255 = 64 / 255.
            let peak = color::stage_weight(0x400);
            let samples = (0..RETURN_AGE + FADE_TICKS)
                .map(|tick| {
                    let rise = (tick + 1).min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = 1.0 - tick.saturating_sub(RETURN_AGE - 1) as f32 / FADE_TICKS as f32;
                    peak * rise.min(fall)
                })
                .collect();
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
            if !style.per_recipient {
                let source =
                    source.context("scorp requires the acting actor's attachment selector 9")?;
                let points = context
                    .recipient_points
                    .iter()
                    .map(|point| {
                        point
                            .as_ref()
                            .and_then(|point| point.attachments.first().cloned().flatten())
                            .map(native)
                    })
                    .collect::<Option<Vec<IVec3>>>()
                    .context("scorp requires each recipient's attachment selector 0")?;
                let count = points.len().max(1) as i32;
                let center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
                // The sweeps never retire before the end, so their count keys the next sweep.
                let key = 4 * self.sweeps.len() as u16;
                self.sweeps.push(Sweep::new(None, source, center, key));
            }
        }
        if style.per_recipient {
            for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
                if branch_age != 0 {
                    continue;
                }
                let source =
                    source.context("sarchi requires the acting actor's attachment selector 9")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .map(native)
                    .context("sarchi requires the recipient's attachment selector 0")?;
                let key = 4 * self.sweeps.len() as u16;
                self.sweeps
                    .push(Sweep::new(Some(recipient), source, target, key));
            }
        }
        let mut root = Vec::new();
        for (ticks, operation) in &mut self.sparks {
            *ticks -= 1;
            if *ticks == 0 {
                root.push(operation.clone());
            }
        }
        self.sparks.retain(|(ticks, _)| *ticks > 0);
        let mut branches = Vec::new();
        let mut reveal_all = false;
        for sweep in &mut self.sweeps {
            if sweep.age == style.reveal {
                match sweep.recipient {
                    Some(recipient) => {
                        branches.push((recipient, EffectOperation::RevealRecipient));
                    }
                    None => reveal_all = true,
                }
            }
            if sweep.age >= SWEEP_TICKS {
                // A sweep keeps counting past its last draw until its reveal age.
                if sweep.age <= style.reveal {
                    sweep.age += 1;
                }
                continue;
            }
            let (operations, births) = sweep.draw(style);
            root.extend(operations);
            for point in births {
                root.push(spark(HIT, point, style.spark));
                if style.blast {
                    self.sparks
                        .push((HIT_GROUPS, spark(BLAST, point, style.spark)));
                }
            }
        }
        if reveal_all {
            context.reveal_recipients()?;
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        let started = !style.per_recipient || context.recipients_done(&SPACING, 1)?;
        let done = started
            && self.sparks.is_empty()
            && self
                .sweeps
                .iter()
                .all(|sweep| sweep.age >= SWEEP_TICKS && sweep.age > style.reveal);
        Ok(Flow::until(age >= RETURN_AGE && done))
    }
}
