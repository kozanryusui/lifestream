//! Defines UTAGOE, music notes that fly from the acting enemy to the recipients.
//!
//! No scene attack selects [`UTAGOE`](crate::enemy::utagoe::UTAGOE) (enemy effect `0x74`); it is
//! defined for mods. [`Utagoe`] is a mask-wide owner. On age 0 it saves the acting enemy's
//! attachment selector 0 point `S` and the target-mask center `C` with native Y replaced by
//! `-1536`. Notes are simulated in native 16-bit words and drawn at native points in world axes
//! once per battle frame.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x16f` at the target-mask center. |
//! | 0..=60 | Sets the stage fade toward black directly: `0x80 * age` through age 7, `0x400` through age 51, then `0x400 - 0x80 * (age - 52)`, zero on age 60. |
//! | 2..=39 | Starts two notes per age. |
//! | 53 | Reveals every result. |
//! | 60 | Returns once the notes end. |
//!
//! # Notes
//!
//! A note starts at `S` with native velocity `trunc((D - S) / 21)` toward a
//! random destination `D = C + (r % 5120 - 2560, 1536 - r % 2304, r % 5120 - 2560)`.
//! Its Q12 scale starts at 0 and grows by `trunc(((0xa3d * ((r & 0xfff) + 0x800)) >> 12) / 13)`
//! after its draws of ages 0..=12. Its phase step `p` is `220 + r % 96` and
//! its phase starts at `p`.
//!
//! A note draws `ONPU` group 0 facing the camera, moved `scale >> 2` native
//! units toward the camera, at gray 128 through age 14, then
//! `128 - 16 * (age - 14)`. It retires after its draw of age 22. After each
//! draw it moves by its velocity and then by a wobble:
//!
//! ```text
//! delta = i16((amplitude * sin(phase) >> 12) - previous_delta)
//! y = i16(y - delta)
//! previous_delta = delta
//! amplitude = i16(amplitude + (amplitude >> 4))
//! phase = i16(phase + p)
//! ```
//!
//! # Differences
//!
//! - The original computes the initial wobble amplitude as
//!   `isqrt(w) >> 5` from a stack word `w` that it never writes. Lifestream
//!   uses the squared native distance from `S` to `D` for `w`, so the
//!   amplitude is the distance `>> 5` (uninitialized values).

use super::frames::{continued, world_frame, SpriteDraw};
use crate::native::{native, word, wrap};
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{ArenaFadeRecipe, ArenaTarget, EffectOperation, SoundRecipe, SpriteAssetId},
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const START_SOUND: u16 = 0x16f;

/// Declares UTAGOE's note bank and its dispatch entry.
///
/// Packed palette `0x7808` selects row 0 of `ONPU1`; page word `0x2c`
/// selects additive blending. The table exists only in the battle directory.
pub(crate) static UTAGOE: EffectScript = EffectScript {
    name: "utagoe",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        NOTE.0,
        "ff7/data/battle/onpu.s",
        SpriteTextures::Single("ff7/data/battle/special/utagoe/onpu1.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&UTAGOE_START),
};

/// Identifies the `ONPU` note bank.
const NOTE: SpriteAssetId = SpriteAssetId(0);
/// Defines the first owner age that starts notes.
const FIRST_BIRTH: u32 = 2;
/// Defines the last owner age that starts notes.
const LAST_BIRTH: u32 = 39;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 53;
/// Defines the owner age on which the owner retires.
const OWNER_END: u32 = 60;
/// Defines the last draw age of a note.
const LAST_DRAW: i32 = 22;
/// Defines the base Q12 scale `0x0a3d` of the scale growth.
const BASE_SCALE: i32 = 0x0a3d;
/// Defines the native Y of the target-mask center: signed 16-bit `64000`.
const CENTER_Y: i32 = -1536;

/// Plays the UTAGOE owner and simulates its notes.
///
/// Action bindings must supply the acting actor's attachment selector 0 and
/// the target-mask center as the invocation placement.
#[derive(Clone)]
struct Utagoe {
    /// Native source point `S`, saved on age 0.
    source: IVec3,
    /// Native center `C`, saved on age 0.
    center: IVec3,
    /// Live notes.
    notes: Vec<Note>,
    /// Continuity key of the next started note.
    keys: u16,
}

/// Supplies the state cloned at each start.
static UTAGOE_START: Utagoe = Utagoe {
    source: IVec3::ZERO,
    center: IVec3::ZERO,
    notes: Vec::new(),
    keys: 0,
};

/// Holds a note's native 16-bit words.
#[derive(Clone)]
struct Note {
    /// Native position.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Q12 scale growth per battle frame through age 12.
    growth: i32,
    /// Wobble amplitude in native units.
    amplitude: i32,
    /// Wobble phase in native angle units.
    phase: i32,
    /// Wobble phase step in native angle units.
    step: i32,
    /// Previous wobble delta in native units.
    delta: i32,
    /// Note age in battle frames.
    age: i32,
    /// Continuity key of the note sprite.
    key: u16,
}

/// Returns the direct stage fade weight of owner age `age`.
///
/// Stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn stage_weight(age: i32) -> f32 {
    let fade = if age >= OWNER_END as i32 {
        0
    } else if age < 8 {
        0x80 * age
    } else if age < 52 {
        0x400
    } else {
        (0x400 - 0x80 * (age - 52)).max(0)
    };
    color::stage_weight(fade)
}

impl Utagoe {
    /// Starts a note toward a random destination around the center.
    fn birth(&mut self, context: &mut EffectContext) {
        let destination = self.center
            + IVec3::new(
                context.random.random_range(0..5120) - 2560,
                1536 - context.random.random_range(0..2304),
                context.random.random_range(0..5120) - 2560,
            );
        let difference = destination - self.source;
        let growth = Q12(BASE_SCALE).mul((rand15(&mut context.random) & 0xfff) + 0x800) / 13;
        // The distance stands in for the unwritten stack word; see the module differences.
        let distance = difference.as_vec3().length() as i32;
        let step = 220 + context.random.random_range(0..96);
        self.notes.push(Note {
            position: self.source,
            // Division truncates toward zero, as the original's signed division does.
            velocity: wrap(difference / 21),
            scale: 0,
            growth: word(growth),
            amplitude: word(distance >> 5),
            phase: step,
            step,
            delta: 0,
            age: 0,
            key: self.keys,
        });
        self.keys = self.keys.wrapping_add(1);
    }

    /// Draws every note, then moves, ages and retires them.
    fn notes(&mut self, operations: &mut Vec<EffectOperation>) {
        for note in &mut self.notes {
            let raw = if note.age < 14 {
                0x80
            } else {
                0x80 - 16 * (note.age - 14)
            };
            // A zero scale draws nothing.
            if note.scale > 0 {
                operations.push(continued(
                    SpriteDraw::facing(
                        NOTE,
                        0,
                        0,
                        note.position,
                        Q12(note.scale).to_f32(),
                        color::modulation(raw),
                    )
                    .operation_toward(-(note.scale >> 2)),
                    note.key,
                ));
            }
            note.position = wrap(note.position + note.velocity);
            let delta = word(
                Trig::F64RoundMasked
                    .sin(Angle(note.phase))
                    .mul(note.amplitude)
                    - note.delta,
            );
            note.position.y = word(note.position.y - delta);
            note.delta = delta;
            note.amplitude = word(note.amplitude + (note.amplitude >> 4));
            note.phase = word(note.phase + note.step);
            if note.age < 13 {
                note.scale = word(note.scale + note.growth);
            }
            note.age += 1;
        }
        self.notes.retain(|note| note.age <= LAST_DRAW);
    }
}

impl EffectBehavior for Utagoe {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.first().cloned().flatten())
                .context("utagoe requires the acting actor's attachment selector 0")?;
            self.source = native(source);
            // The invocation placement is the target-mask center.
            let center = native(context.origin);
            self.center = IVec3::new(center.x, CENTER_Y, center.z);
            operations.push(world_frame());
            operations.push(EffectOperation::sound(SoundRecipe::center(START_SOUND)));
            // The owner writes the stage fade directly on every age and clears the stage color through age 7.
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..=OWNER_END as i32).map(stage_weight).collect()),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if (FIRST_BIRTH..=LAST_BIRTH).contains(&age) {
            self.birth(context);
            self.birth(context);
        }
        self.notes(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= OWNER_END && self.notes.is_empty()))
    }
}
