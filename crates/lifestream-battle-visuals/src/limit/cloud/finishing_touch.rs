//! Defines Finishing Touch's sword pulses, whirlwind, dust, flying rocks and target lift.
//!
//! [`FinishingTouch`] plays effect `0x05` for the Limit's first action. Two
//! pulses flash in front of the acting actor, then a textured whirlwind grows
//! at the acting actor, moves to the recipients' center and fades. Dust rolls
//! out from its base, rocks fly up along its rim and the recipients rise into
//! the air. [`FinishingTouchFollowUp`] plays effect `0x4d` for the follow-up
//! action against the surviving recipients.
//!
//! The whirlwind, dust, rocks and lift run in the original's actor callback
//! pool, so they do not hold the action; the root releases it at the reveal.
//!
//! # First action timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 24 | Starts the 13-frame KIRA_1 pulse in front of the acting actor; sound `0x130`. |
//! | 30 | Starts the four-frame FLASH_1 pulse at the same point. |
//! | 37 | Starts the 66-frame whirlwind; its dust births nine sprites per frame through age 101. |
//! | 53 | Plays sound `0x182`, which repeats its loop region. |
//! | 60 | Starts the lift of each recipient group: the recipient and the enemies at its X/Z position climb and spin after a random delay of one to seven frames ([`lift`]); recipients that the action kills stay in the air. |
//! | 69..=91 | The whirlwind births three rocks per frame along its rim. |
//! | 95 | Reveals every result and releases the action; the whirlwind, dust and lift continue. |
//! | 96 | Stops sound `0x182` when the follow-up has no living recipient. |
//! | 105 | Stops sound `0x182` otherwise. |
//! | 105 + delay | A surviving group lands: ten landing dust sprites on this frame and the next at its recipient; sound `0xa6`. |
//! | 107 + longest delay | Ends the effect. |
//!
//! # Follow-up timeline
//!
//! The original holds its timeline at age 96 until the follow-up starts, then
//! reveals the second results 14 frames later and ends 10 frames after that.
//! [`FinishingTouchFollowUp`] reveals the results at age 14 and ends at age 24.
//! When every recipient died, the follow-up binds the acting actor alone and
//! ends at once, as the original does.
//!
//! # Whirlwind envelope
//!
//! The whirlwind is 16 rings of 16 vertices joined by 240 textured quads that
//! the effect rebuilds on every frame ([`Funnel`]). The ring centers follow
//! random angular walks that climb one ring per frame, so the whirlwind bends
//! and twists. Its height, top radius, bend and waist follow four segments of
//! the whirlwind age, with `p` the progress through the segment:
//!
//! | Age | Height | Radius | Bend | Waist radius ratio |
//! | --- | --- | --- | --- | --- |
//! | 0..=16 | `10 + 790p` | `600 + 500p` | `50 + 200p` | `0xe00` |
//! | 17..=26 | `800 + 1800p` | `1100 + 1000p` | `250 + 250p` | `0xe00 - 0x500p` |
//! | 27..=48 | `2600 + 6400p` | `2100 + 2000p` | `500 + 1200p` | `0x900 - 0x3e0p` |
//! | 49..=65 | `9000 - 4000p` | `4100 - 2300p` | `1700 - 800p` | `0x520 + 0x400p` |
//!
//! Lengths are native units and convert at scale 0.01; ratios are Q12.
//!
//! # Differences from the original
//!
//! - The original keeps the whirlwind's walk angles between casts, so a later
//!   cast continues the previous bend; Lifestream starts every cast from zero
//!   (shared state between casts).
//! - Actors that the first action killed stay in the air, as in the original,
//!   but their lease ends [`KILLED_HOLD`] frames after the climb, after their
//!   disappearance; the original never restores them.

use crate::native::world;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, RadialBurst, ScalarCurve, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, StageCoincident,
        StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe, StageSelection, StageShadow,
        StageSpin, TextureAssetId, TrailQuad, TrailVertex,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

const PULSE_SOUND: u16 = 0x130;
const WHIRLWIND_SOUND: u16 = 0x182;
const LANDING_SOUND: u16 = 0xa6;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the pulse meshes, the rocks, the whirlwind and its texture and the dust banks.
static ASSETS: [EffectAsset; 11] = [
    EffectAsset::Mesh(MeshSource {
        scale: 100.0,
        ..MeshSource::new(
            FLASH,
            "ff7/data/battle/limit2/garyoten/flash_1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 100.0,
        ..MeshSource::new(
            KIRA,
            "ff7/data/battle/limit2/garyoten/kira_1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        // Descriptors 4 to 6 draw the rocks opaque and descriptors 7 to 9 additively;
        // native descriptor multiplier 50.
        scale: 50.0,
        ..MeshSource::new(
            ROCKS[0],
            "ff7/data/battle/limit2/garyoten/rock_1.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(
            ROCKS[1],
            "ff7/data/battle/limit2/garyoten/rock_2.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(
            ROCKS[2],
            "ff7/data/battle/limit2/garyoten/rock_3.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(
            FADING_ROCKS[0],
            "ff7/data/battle/limit2/garyoten/rock_1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(
            FADING_ROCKS[1],
            "ff7/data/battle/limit2/garyoten/rock_2.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        ..MeshSource::new(
            FADING_ROCKS[2],
            "ff7/data/battle/limit2/garyoten/rock_3.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Texture(TextureSource {
        asset: TextureAssetId(0),
        texture: "ff7/data/battle/limit2/garyoten/typhoon2.tex",
        palette: 0,
    }),
    // Dust draws group `2 * age` for eight frames.
    EffectAsset::Sprite(SpriteSource::new(
        DUST,
        "ff7/data/battle/limit2/garyoten/smoke_1.s",
        SpriteTextures::Single("ff7/data/battle/limit2/garyoten/smoke_2.tex"),
        SpriteFrames::Indices(&[0, 2, 4, 6, 8, 10, 12, 14]),
        EffectBlend::Additive,
    )),
    // Landing dust draws group `age` for sixteen frames.
    EffectAsset::Sprite(SpriteSource::new(
        LANDING_DUST,
        "ff7/data/battle/limit2/garyoten/smoke_1.s",
        SpriteTextures::Single("ff7/data/battle/limit2/garyoten/smoke_2.tex"),
        SpriteFrames::Range { start: 0, end: 16 },
        EffectBlend::Additive,
    )),
];

/// Declares the first action's script.
pub(crate) static FINISHING_TOUCH: EffectScript = EffectScript {
    name: "finishing_touch",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&FIRST_ACTION),
};

/// Supplies the first action's behavior template with no landings.
static FIRST_ACTION: FinishingTouch = FinishingTouch {
    landings: Vec::new(),
    pending: Vec::new(),
};

/// Declares the follow-up action's script.
pub(crate) static FINISHING_TOUCH_FOLLOW_UP: EffectScript = EffectScript {
    name: "finishing_touch_follow_up",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&FinishingTouchFollowUp),
};

/// Identifies the FLASH_1 pulse mesh.
const FLASH: usize = 0;

/// Identifies the KIRA_1 pulse mesh.
const KIRA: usize = 1;

/// Identifies the three opaque rock meshes.
const ROCKS: [usize; 3] = [2, 3, 4];

/// Identifies the three additive rock meshes that the rocks switch to while they fade.
const FADING_ROCKS: [usize; 3] = [5, 6, 7];

/// Defines the rock frames drawn opaque.
const ROCK_SOLID: usize = 14;

/// Identifies the dust bank.
const DUST: usize = 0;

/// Identifies the landing dust bank.
const LANDING_DUST: usize = 1;

/// Defines the age that starts the lift.
const LIFT_AGE: u32 = 60;

/// Defines the lift age at which a group lands, after its delay.
const LANDING: u32 = 45;

/// Defines the whirlwind's start age.
const WHIRLWIND_AGE: u32 = 37;

/// Defines the whirlwind's lifetime in battle frames.
const WHIRLWIND_TICKS: u32 = 66;

/// Defines the age that reveals the first results and ends the first action.
const REVEAL_AGE: u32 = 95;

/// Defines the follow-up age that reveals the second results.
const FOLLOW_UP_REVEAL: u32 = 14;

/// Defines the follow-up age that ends the follow-up.
const FOLLOW_UP_END: u32 = 24;

/// Selects the pulse point saved at the FLASH_1 pulse age.
const PULSE: usize = 0;

/// Selects the point 555 native units along the acting actor's sword, where the star shines.
///
/// The native weapon-local offset `(0, 0, -555)` converts to Bevy `(x, -y, -z) * 0.01`.
const FRONT: EffectAnchor =
    EffectAnchor::source_local(PointSelection::Weapon, Vec3::new(0.0, 0.0, 5.55));

/// Selects the ground below the branch recipient's placement, where its landing dust starts.
const LANDING_POINT: EffectAnchor = EffectAnchor::recipient(PointSelection::Placement).ground();

/// Selects the acting actor's ground position saved at the whirlwind age.
const START: usize = 1;

/// Selects the recipients' ground center saved at the whirlwind age.
const CENTER: usize = 2;

/// Defines the whirlwind's ring count; ring 0 is the base.
const RINGS: usize = 16;

/// Defines the whirlwind's vertex count per ring.
const SECTORS: usize = 16;

/// Plays the pulses, the whirlwind, its dust and rocks and the lift, then reveals the results.
#[derive(Clone)]
struct FinishingTouch {
    /// Behavior-owned landing ages of the surviving groups and their recipients, set at the lift age.
    landings: Vec<(usize, u32)>,
    /// Behavior-owned additive rock clips waiting for their start age.
    pending: Vec<(u32, MeshRecipe)>,
}

impl EffectBehavior for FinishingTouch {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let rocks = match age.checked_sub(WHIRLWIND_AGE) {
            Some(local @ 32..=54) => rocks(context, local),
            _ => Vec::new(),
        };
        let whirlwind = if age == WHIRLWIND_AGE {
            Some(whirlwind(context))
        } else {
            None
        };
        // Sound zero on channel 1 stops the looping 0x182 at age 105, or on the frame after the
        // hold at age 95 when the follow-up has no living recipient.
        let silence = if context.follow_up {
            105
        } else {
            REVEAL_AGE + 1
        };
        let mut effect = context.branch(None, 0);
        match age {
            24 => {
                effect.start(EffectOperation::Mesh(kira_pulse()))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(PULSE_SOUND, FRONT)))?;
            }
            30 => {
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(PULSE),
                    anchor: FRONT,
                })?;
                effect.start(EffectOperation::Mesh(flash_pulse()))?;
            }
            WHIRLWIND_AGE => {
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(START),
                    anchor: EffectAnchor::source(PointSelection::Placement).ground(),
                })?;
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::INVOCATION.ground(),
                })?;
                if let Some(trail) = whirlwind {
                    effect.start(EffectOperation::detached(EffectOperation::QuadTrail(trail)))?;
                }
            }
            53 => effect.start(EffectOperation::Sound {
                voice: SoundVoice::Loop,
                recipe: SoundRecipe::center(WHIRLWIND_SOUND),
            })?,
            _ => {}
        }
        if age == silence {
            effect.start(EffectOperation::StopSound(SoundChannel::Channel1))?;
        }
        if let Some(local @ 0..65) = age.checked_sub(WHIRLWIND_AGE) {
            effect.start(EffectOperation::detached(EffectOperation::ParticleBurst(
                dust(local),
            )))?;
        }
        for (solid, fading) in rocks {
            effect.start(EffectOperation::detached(EffectOperation::Mesh(solid)))?;
            self.pending.push((age + ROCK_SOLID as u32, fading));
        }
        let (due, waiting): (Vec<_>, Vec<_>) =
            self.pending.drain(..).partition(|(start, _)| *start == age);
        self.pending = waiting;
        for (_, fading) in due {
            effect.start(EffectOperation::detached(EffectOperation::Mesh(fading)))?;
        }
        if age == LIFT_AGE {
            // Each group draws its inputs; a recipient at an earlier group's X/Z
            // moves with that group.
            let mut claimed: Vec<Vec2> = Vec::new();
            for recipient in 0..context.recipients {
                let Some(outcome) = context.outcomes.get(recipient).cloned() else {
                    continue;
                };
                let point = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .context("finishing touch requires each recipient's attachment")?;
                let placement = point.placement.xz();
                if !outcome.first || claimed.contains(&placement) {
                    continue;
                }
                claimed.push(placement);
                // Native Y is negative above the ground: 0.01 Bevy units per native unit.
                let height = point
                    .attachments
                    .get(10)
                    .cloned()
                    .flatten()
                    .context("finishing touch requires each recipient's attachment 10")?
                    .y;
                let draw = LiftDraw::draw(&mut context.random);
                let lift = lift(&draw, (-height / BATTLE_SCALE) as i32, outcome.killed);
                if !outcome.killed {
                    self.landings
                        .push((recipient, LIFT_AGE + u32::from(draw.delay) + LANDING));
                }
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::detached(EffectOperation::StageActors(
                        lift,
                    )))?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let landings = self.landings.clone();
        // Killed groups stay in the air, so only the surviving groups land.
        for (recipient, landing) in landings {
            if let Some(local @ 0..2) = age.checked_sub(landing) {
                let extent = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .context("finishing touch requires each recipient's attachment")?
                    .extent;
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ParticleBurst(landing_dust(extent)))?;
                if local == 0 {
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        LANDING_SOUND,
                        LANDING_POINT,
                    )))?;
                }
            }
        }
        // The reveal releases the action, so the follow-up starts while the landing dust waits.
        let last = self
            .landings
            .iter()
            .map(|(_, landing)| *landing)
            .max()
            .unwrap_or(REVEAL_AGE);
        // Waiting additive rocks still have to start before the effect returns.
        Ok(if age > last.max(REVEAL_AGE) && self.pending.is_empty() {
            Flow::Return
        } else if age >= REVEAL_AGE {
            Flow::Release
        } else {
            Flow::Running
        })
    }
}

/// Reveals the follow-up results after the original's resumed timeline delay.
#[derive(Clone, Copy)]
struct FinishingTouchFollowUp;

impl EffectBehavior for FinishingTouchFollowUp {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.source_only {
            context.reveal_recipients()?;
            return Ok(Flow::Return);
        }
        if context.age == FOLLOW_UP_REVEAL {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(context.age >= FOLLOW_UP_END))
    }
}

/// Holds the whirlwind envelope of a frame in native units.
struct Envelope {
    /// Native height of the top ring above the base.
    height: i32,
    /// Native radius of the base and top rings.
    radius: i32,
    /// Native length of the ring center offsets that bend the whirlwind.
    bend: i32,
    /// Q12 ratio of the waist radius to `radius`.
    profile: i32,
}

/// Returns the whirlwind envelope at whirlwind age `age` with the original's integer steps.
///
/// Each segment computes the Q12 progress `p` and adds `p * span >> 12` to the
/// segment start. Ages past the last segment hold its end values.
fn envelope(age: u32) -> Envelope {
    let age = age.min(WHIRLWIND_TICKS - 1) as i32;
    let segment = |progress: i32, spans: [[i32; 2]; 4]| {
        let [height, radius, bend, profile] =
            spans.map(|[start, span]| Q12(progress).mul(span) + start);
        Envelope {
            height,
            radius,
            bend,
            profile,
        }
    };
    match age {
        0..17 => segment(
            Q12::ratio(age, 17).0,
            [[10, 790], [600, 500], [50, 200], [0xe00, 0]],
        ),
        17..27 => segment(
            Q12::ratio(age - 17, 10).0,
            [[800, 1800], [1100, 1000], [250, 250], [0xe00, -0x500]],
        ),
        27..49 => segment(
            Q12::ratio(age - 27, 22).0,
            [[2600, 6400], [2100, 2000], [500, 1200], [0x900, -0x3e0]],
        ),
        _ => segment(
            Q12::ratio(age - 49, 17).0,
            [[9000, -4000], [4100, -2300], [1700, -800], [0x520, 0x400]],
        ),
    }
}

/// Returns the fraction of the start-to-center span that the whirlwind base covers at whirlwind age `age`.
///
/// On ages 17 through 26 the base moves by a speed that starts at `2 / 10` of
/// the span and loses `1/8` after each frame, so it passes the center by
/// about a fifth of the span.
fn path(age: u32) -> f32 {
    let mut fraction = 0.0;
    let mut speed = 0.2;
    for _ in 17..=age.min(26) {
        fraction += speed;
        speed -= speed / 8.0;
    }
    fraction
}

/// Holds the whirlwind's ring vertices of every frame.
///
/// Positions are native XYZ relative to the base center; native Y points down.
#[derive(Debug)]
struct Funnel {
    /// Frame-major vertices: frame `a`, ring `c` and vertex `j` sit at `(a * 16 + c) * 16 + j`.
    vertices: Vec<IVec3>,
}

impl Funnel {
    /// Simulates the ring centers, radii and spin of the 66 frames.
    ///
    /// Before each frame's draw, the rings update from the top ring down. Ring
    /// `c > 0` takes ring `c - 1`'s angles of the previous frame plus
    /// `random & 0x1f - 16` each; ring 0 takes the walk angles, whose speeds
    /// change by `random & 0xff - 0x80` and which then add
    /// `sin(speed) * 512 >> 12`. With `t = c * 0x1000 / 15`, a ring tilts by
    /// the native Euler angles `sin(angle) * 512 >> 12` (`Ry * Rx * Rz`), its
    /// center is that rotation of `(bend * ((t * 0xe00 >> 12) + 0x200) >> 12, 0, 0)`
    /// with Y divided by 16 and raised by `height * t >> 12`, and its radius is
    /// `radius * (0x1000 - ((0x1000 - profile) * w >> 12)) >> 12` with
    /// `w = sin(sin(t / 2) / 4)`. Vertex `j` of ring `c` sits at angle
    /// `j * 0x100 + age * 128 - 64 * c` around the center, at
    /// `(r * sin >> 12, 0, r * cos >> 12)`.
    fn simulate(random: &mut SmallRng) -> Self {
        let mut walk = [0_i16; 3];
        let mut speed = [0_i16; 3];
        let mut angles = [[0_i16; 3]; RINGS];
        let mut vertices = Vec::with_capacity(WHIRLWIND_TICKS as usize * RINGS * SECTORS);
        for age in 0..WHIRLWIND_TICKS {
            let envelope = envelope(age);
            let mut rings = [(IVec3::ZERO, 0_i32); RINGS];
            for ring in (0..RINGS).rev() {
                let t = Q12::ratio(ring as i32, 15).0;
                if ring == 0 {
                    angles[0] = walk;
                    for axis in 0..3 {
                        speed[axis] =
                            speed[axis].wrapping_add(random.random_range(0..0x100_i16) - 0x80);
                        walk[axis] = walk[axis]
                            .wrapping_add(TRIG.sin(Angle::from(speed[axis])).mul(0x200) as i16);
                    }
                } else {
                    for axis in 0..3 {
                        angles[ring][axis] = angles[ring - 1][axis]
                            .wrapping_add(random.random_range(0..0x20_i16) - 0x10);
                    }
                }
                let tilt = angles[ring].map(|angle| TRIG.sin(Angle::from(angle)).mul(0x200));
                let length = Q12(envelope.bend).mul(Q12(t).mul(0xe00) + 0x200);
                let (sx, cx) = (tilt[0] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                let (sy, cy) = (tilt[1] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                let (sz, cz) = (tilt[2] as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
                // Ry * Rx * Rz applied to (length, 0, 0) in native axes.
                let offset = Vec3::new(cy * cz + sy * sx * sz, cx * sz, cy * sx * sz - sy * cz)
                    * length as f32;
                let center = IVec3::new(
                    offset.x as i32,
                    ((offset.y as i32) >> 4) - Q12(envelope.height).mul(t),
                    offset.z as i32,
                );
                let waist = TRIG.sin(Angle(TRIG.sin(Angle(Q12(0x800).mul(t))).0 / 4));
                let radius =
                    Q12(0x1000 - waist.mul(0x1000 - envelope.profile)).mul(envelope.radius);
                rings[ring] = (center, radius);
            }
            for (ring, (center, radius)) in rings.iter().enumerate() {
                let phase = age as i32 * 128 - 64 * ring as i32;
                for vertex in 0..SECTORS {
                    let angle = vertex as i32 * 0x100 + phase;
                    vertices.push(
                        *center
                            + IVec3::new(
                                TRIG.sin(Angle(angle)).mul(*radius),
                                0,
                                TRIG.sin(Angle(angle + 0x400)).mul(*radius),
                            ),
                    );
                }
            }
        }
        Self { vertices }
    }
}

impl QuadTrailBuilder for Funnel {
    /// Draws the 15 bands of 16 quads of frame `frame.age` at the base center.
    ///
    /// The base moves from the acting actor's saved ground position toward the
    /// recipients' ground center by [`path`]. Native `(x, y, z)` converts to
    /// Bevy `(x, -y, -z) * 0.01`. Sector `j` spans image U `16 * (j % 8)` to
    /// `16 * (j % 8) + 15` for `j % 8 < 4` and runs backward for the other
    /// four sectors, so the image mirrors every four sectors. Band `b` spans
    /// image V `254 - b * 254 / 16` at its lower ring to the value of `b + 1`
    /// at its upper ring. The gray rises by `128 / 10` per frame for ten
    /// frames, holds 128 through frame 53 and falls by `128 / 12` per frame
    /// after that; 128 draws the image unchanged.
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = u32::from(frame.age);
        if age >= WHIRLWIND_TICKS {
            return Ok(false);
        }
        let Some([start, center]) = frame.samples.first().map(Vec::as_slice) else {
            return Ok(true);
        };
        let base = start.position.lerp(center.position, path(age));
        let gray = color::modulation(match age as i32 {
            age @ 0..10 => (age << 7) / 10,
            10..54 => 128,
            age => 128 - (age - 54) * 128 / 12,
        });
        let first = age as usize * RINGS * SECTORS;
        let point = |ring: usize, vertex: usize| -> Result<Vec3> {
            let native = self
                .vertices
                .get(first + ring * SECTORS + vertex % SECTORS)
                .context("finishing touch whirlwind vertex is absent")?;
            Ok(base + world(*native))
        };
        let color = Vec4::new(gray, gray, gray, 1.0);
        for band in 0..RINGS - 1 {
            let lower = (254 - band * 254 / 16) as f32;
            let upper = (254 - (band + 1) * 254 / 16) as f32;
            for sector in 0..SECTORS {
                let step = (sector % 8) as f32;
                let (left, right) = if sector % 8 < 4 {
                    (step * 16.0, step * 16.0 + 15.0)
                } else {
                    ((8.0 - step) * 16.0 - 1.0, (8.0 - step) * 16.0 - 16.0)
                };
                let corners = [
                    (band + 1, sector, left, upper),
                    (band + 1, sector + 1, right, upper),
                    (band, sector, left, lower),
                    (band, sector + 1, right, lower),
                ];
                let mut vertices = Vec::with_capacity(4);
                for (ring, vertex, u, v) in corners {
                    vertices.push(TrailVertex {
                        position: point(ring, vertex)?,
                        color,
                        texel: Vec2::new(u, v),
                    });
                }
                if let Ok(vertices) = <[TrailVertex; 4]>::try_from(vertices) {
                    quads.push(TrailQuad(vertices));
                }
            }
        }
        Ok(true)
    }
}

/// Defines the 66-frame whirlwind that moves from the acting actor to the recipients' center.
///
/// The geometry of every frame is simulated at birth ([`Funnel::simulate`]).
/// The trail samples the saved start and center once.
fn whirlwind(context: &mut EffectContext) -> QuadTrailRecipe {
    QuadTrailRecipe {
        texture: Some(TextureAssetId(0)),
        ..QuadTrailRecipe::new(
            vec![EffectAnchor::saved(START), EffectAnchor::saved(CENTER)],
            1,
            WHIRLWIND_TICKS as u16,
            Arc::new(Funnel::simulate(&mut context.random)),
        )
    }
}

/// Selects the whirlwind's base center on the ground at whirlwind age `age`.
fn base(age: u32) -> EffectAnchor {
    EffectAnchor::between(START, CENTER, path(age)).ground()
}

/// Defines the nine dust sprites that roll out from the whirlwind's base at whirlwind age `age`.
///
/// Births sit at the whirlwind radius `r` plus up to `r / 4` on the ground. The
/// outward speed `60 + 8 * age + random % 50` native units per frame converts as
/// `0.01 * 30` world units per second and loses `1/8` each frame. The Q12 scale
/// is `r / 3 * 16 * (0x800 + 8 * age + random % 0xa00) / 4096`.
fn dust(age: u32) -> ParticleRecipe {
    let radius = envelope(age).radius as f32;
    let growth = 8.0 * age as f32;
    let scale = |factor: f32| radius / 3.0 * 16.0 * (factor + growth) / 4096.0 / 4096.0;
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native view offset -(scale >> 3) for the mean Q12 scale.
                radial: AnchorRadial::Fixed {
                    distance: -scale(0x1100 as f32) * 4096.0 / 8.0 * BATTLE_SCALE,
                },
                ..base(age)
            },
            scale: SpriteScale::UniformRange {
                min: scale(0x800 as f32),
                max: scale(0x11ff as f32),
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(DUST)),
            ..SpriteRecipe::DEFAULT
        },
        count: 9,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new(radius, radius * 1.25) * BATTLE_SCALE,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::new(60.0 + growth, 109.0 + growth) * BATTLE_SCALE * BATTLE_RATE,
            vertical: Vec2::ZERO,
        }),
        velocity_scale: Vec3::new(7.0 / 8.0, 1.0, 7.0 / 8.0),
        ..ParticleRecipe::DEFAULT
    }
}

/// Defines the ten landing dust sprites that roll out on each of the two frames after a lifted actor lands.
///
/// With the actor's native extent `e`, the base radius is `r = e / 3 * 2`.
/// Births sit `r + random % (r >> 3)` native units from the actor on the ground
/// and fly outward at `90 + random % 70 + (r >> 4)` native units per frame,
/// which converts as `0.01 * 30` world units per second and loses `1/8` each
/// frame. With `s = min(r + 0xe0, 0x4f2)`, the Q12 scale is
/// `(s << 4) * (0x600 + random % 0xb00) >> 12`, and the sprite moves toward the
/// camera by `scale >> 3` native units. Each sprite draws its sixteen groups.
fn landing_dust(extent: f32) -> ParticleRecipe {
    // Bevy extent converts to native units at 100 per world unit.
    let base = ((extent * 100.0) as i32 / 3 * 2).max(0);
    let spread = (base >> 3).max(1);
    let size = (base + 0xe0).min(0x4f2) as f32;
    let scale = |factor: f32| size * 16.0 * factor / 4096.0 / 4096.0;
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native view offset -(scale >> 3) for the mean Q12 scale.
                radial: AnchorRadial::Fixed {
                    distance: -scale(0xb7f as f32) * 4096.0 / 8.0 * BATTLE_SCALE,
                },
                ..LANDING_POINT
            },
            scale: SpriteScale::UniformRange {
                min: scale(0x600 as f32),
                max: scale(0x10ff as f32),
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(LANDING_DUST)),
            ..SpriteRecipe::DEFAULT
        },
        count: 10,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new(base as f32, (base + spread - 1) as f32) * BATTLE_SCALE,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::new((90 + (base >> 4)) as f32, (159 + (base >> 4)) as f32)
                * BATTLE_SCALE
                * BATTLE_RATE,
            vertical: Vec2::ZERO,
        }),
        velocity_scale: Vec3::new(7.0 / 8.0, 1.0, 7.0 / 8.0),
        ..ParticleRecipe::DEFAULT
    }
}

/// Samples the three rocks that the whirlwind births along its rim on whirlwind age `age` (32 through 54).
///
/// A rock starts at a random native angle `a` on the base ring of the
/// envelope radius `r`, at native `(r * cos a >> 12, 0, -(r * sin a >> 12))`
/// from the base center. Its native upward speed `38..=145` per frame grows
/// by `speed >> 3` after each frame. It turns by the native Euler angles
/// `(x, 0, z)` (`Rx * Ry * Rz`), which start at zero and add `0x40..=0x125`
/// and `0x30..=0xe3` per frame. The Q12 scale `0x260 + random % 0x580`
/// selects the mesh by its remainder modulo three. Rocks draw 21 frames:
/// the opaque mesh through frame 13, then the additive mesh, whose color
/// drops by `21 / 128` of full intensity per frame from frame 14. Returns the
/// opaque and the additive clip of each rock. Native `(x, y, z)` converts to
/// Bevy `(x, -y, -z) * 0.01`.
fn rocks(context: &mut EffectContext, age: u32) -> Vec<(MeshRecipe, MeshRecipe)> {
    let radius = envelope(age).radius;
    (0..3)
        .map(|_| {
            let angle = context.random.random_range(0..0x1000);
            let mut speed = -context.random.random_range(38..146);
            let turn = IVec2::new(
                context.random.random_range(0x40..0x126),
                context.random.random_range(0x30..0xe4),
            );
            let scale = context.random.random_range(0x260..0x7e0);
            let start = IVec3::new(
                TRIG.sin(Angle(angle + 0x400)).mul(radius),
                0,
                -(TRIG.sin(Angle(angle)).mul(radius)),
            );
            let mut height = 0;
            let samples: Vec<MeshSample> = (0..21)
                .map(|frame| {
                    let native = start + IVec3::new(0, height, 0);
                    let sample = MeshSample {
                        transform: Transform::from_translation(world(native))
                            .with_rotation(euler_xyz(IVec3::new(turn.x * frame, 0, turn.y * frame)))
                            .with_scale(Vec3::splat(Q12(scale).to_f32())),
                        // The fade scales the additive color toward black.
                        display_mix: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            ((frame - ROCK_SOLID as i32).max(0) * 21) as f32 / 128.0,
                        ),
                        ..MeshSample::IDENTITY
                    };
                    height += speed;
                    speed += speed >> 3;
                    sample
                })
                .collect();
            let variant = (scale % 3) as usize;
            let (solid, fading) = samples.split_at(ROCK_SOLID);
            (
                MeshRecipe {
                    mesh: MeshAssetId(ROCKS[variant]),
                    anchor: base(age),
                    animation: MeshAnimation::Samples(solid.into()),
                    ..MeshRecipe::DEFAULT
                },
                MeshRecipe {
                    mesh: MeshAssetId(FADING_ROCKS[variant]),
                    anchor: base(age),
                    animation: MeshAnimation::Samples(fading.into()),
                    ..MeshRecipe::DEFAULT
                },
            )
        })
        .collect()
}

/// Defines the KIRA_1 pulse that follows the point in front of the acting actor for 13 frames.
///
/// The Q12 scale starts at `0x3d7`, grows by `0x3d7` per frame for five frames and
/// shrinks by `0x333` per frame after that. The camera-plane roll advances by
/// native `300` per frame; native view Y points down, so the roll turns clockwise.
fn kira_pulse() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..13_u32)
        .map(|age| {
            let scale = 0x3d7 as f32 * (1 + age.min(5)) as f32
                - 0x333 as f32 * age.saturating_sub(5) as f32;
            MeshSample {
                transform: Transform::from_rotation(Quat::from_rotation_z(
                    -(age as f32) * 300.0 * Angle::RADIANS_PER_UNIT,
                ))
                .with_scale(Vec3::splat(scale.max(0.0) / 4096.0)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(KIRA),
        anchor: FRONT,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the four-frame FLASH_1 pulse at the saved pulse point.
///
/// The Q12 scales are `0x1ccc * {0xe00, 0x2200, 0x1000, 0x500} >> 12`.
fn flash_pulse() -> MeshRecipe {
    let samples: Vec<MeshSample> = [0xe00, 0x2200, 0x1000, 0x500]
        .into_iter()
        .map(|factor: u32| MeshSample::scaled(Q12(Q12(factor as i32).mul(0x1ccc)).to_f32()))
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(FLASH),
        anchor: EffectAnchor::saved(PULSE),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines how long killed actors hold their last lift pose after lift age 34, in battle frames.
///
/// Their results reveal at owner age 95; the longest disappearance lasts 64
/// frames, so 128 frames end the hold after the actor is hidden.
const KILLED_HOLD: u16 = 128;

/// Defines the native lift height beyond which the climb and its yaw spin stop.
const LIFT_LIMIT: i32 = -10000;

/// Holds the random inputs of a lift group, drawn at owner age 60.
pub(super) struct LiftDraw {
    /// Frames before the climb, `random % 7 + 1`.
    pub delay: u16,
    /// Native vertical speed at the first climb frame, `-(random % 30 + 40)`.
    pub speed: i32,
    /// Native yaw acceleration, `random % 34 + 28`, negated for an odd speed.
    pub turn: i32,
}

impl LiftDraw {
    /// Draws a group's inputs in the original's order.
    fn draw(random: &mut SmallRng) -> Self {
        let speed = -(random.random_range(0..30) + 40);
        let mut turn = random.random_range(0..34) + 28;
        if speed & 1 != 0 {
            turn = -turn;
        }
        Self {
            delay: random.random_range(0..7) + 1,
            speed,
            turn,
        }
    }
}

/// Builds the lift of a recipient and of every enemy at the same X/Z position.
///
/// The group waits `delay` frames, then climbs; `point` is the native Y of the
/// recipient's attachment 10, negative above the ground. Native lift age `a`
/// counts the frames after the delay:
///
/// | Lift age | Native height `Y` and rotation |
/// | --- | --- |
/// | 0..=34 | While `Y > -10000`, `Y += v`, `v += v / 6`; yaw `+= w`, `w += c`, `c += c >> 4`. |
/// | 35..=44 | `s` starts at the age-34 height and loses `s / 10` per frame; `Y = s + point`; roll `0x800`; yaw `+= w`, `w += c`, `c -= c >> 3`. |
/// | 45 | Restores the birth pose. |
///
/// Native `-Y` becomes the Bevy rise at 0.01; the native yaw and roll change
/// signs in Bevy axes. The ground shadow and the selection pointer hide from
/// the delay's last frame until the restoration. The co-located enemies
/// receive the recipient's poses. `killed` skips the return: the group holds
/// its age-34 pose for [`KILLED_HOLD`] frames.
fn lift(draw: &LiftDraw, point: i32, killed: bool) -> StageRecipe {
    let constant = |start| ScalarCurve {
        start,
        ..ScalarCurve::ZERO
    };
    let pose = |height: i32, yaw: i32, roll: i32, shadow: StageShadow| StagePhase {
        rise: constant(-height as f32 * BATTLE_SCALE),
        spin: StageSpin {
            yaw: constant(-Angle(yaw).radians()),
            roll: constant(-Angle(roll).radians()),
            ..StageSpin::NONE
        },
        shadow,
        ..StagePhase::HOLD
    };
    let mut phases = Vec::new();
    for frame in 0..draw.delay {
        // The delay's last frame sets the presentation bits that hide the shadow and the pointer.
        let shadow = if frame + 1 == draw.delay {
            StageShadow::HiddenWithPointer
        } else {
            StageShadow::Follow
        };
        phases.push(pose(0, 0, 0, shadow));
    }
    let (mut height, mut speed, mut yaw, mut turn, mut gain) = (0, draw.speed, 0, 0, draw.turn);
    for _ in 0..35 {
        if height > LIFT_LIMIT {
            height += speed;
            speed += speed / 6;
            yaw += turn;
            turn += gain;
            gain += gain >> 4;
        }
        phases.push(pose(height, yaw, 0, StageShadow::HiddenWithPointer));
    }
    if killed {
        phases.push(StagePhase {
            ticks: KILLED_HOLD,
            ..pose(height, yaw, 0, StageShadow::HiddenWithPointer)
        });
    } else {
        let mut level = height;
        let step = height / 10;
        for _ in 0..10 {
            level -= step;
            yaw += turn;
            turn += gain;
            gain -= gain >> 3;
            phases.push(pose(
                level + point,
                yaw,
                0x800,
                StageShadow::HiddenWithPointer,
            ));
        }
    }
    StageRecipe {
        selection: StageSelection::Recipient,
        coincident: StageCoincident::Seed,
        follow: StageFollow::Off,
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        phases: Cow::Owned(phases),
    }
}
