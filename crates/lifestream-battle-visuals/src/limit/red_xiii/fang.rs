//! Defines the fang ribbons and impact smoke of Sled Fang and Blood Fang.
//!
//! [`Fang`] runs an invocation-wide timeline selected by its [`FangVariant`].
//! The actor stream owns the charge motion and the forward movement, and its
//! target event reveals the result, so these definitions reveal nothing.
//!
//! # Timeline
//!
//! | Age | Sled Fang | Blood Fang |
//! | --- | --- | --- |
//! | 12 | Sound `0x186`; three blue first ribbons. | Sound `0x186`; three red first ribbons. |
//! | 21 | | Three red second ribbons. |
//! | 27 | Impact frame and sound `0x1a3`. | Impact frame and sound `0x1a3`. |
//! | 27..=29 | Eight `SMOKE_1` particles on each frame. | Eleven `SMOKE_1` particles on each frame. |
//! | 28..=31 | | Four flat `SLD_FANG` ground sprites on each frame, twice as long along the facing. |
//! | 41, 42 | Sled Fang ends. | Blood Fang ends. |
//!
//! # Fang ribbons
//!
//! Each family starts three ribbons `i = 0..3` together. A ribbon keeps a
//! history of at most 23 points of the acting actor's attachment point 10 at
//! native height `-380`; its birth sample seeds the history. On each frame it
//! inserts two points, the midpoint toward the new sample and the sample,
//! before the switch age and four points at quarter steps afterwards.
//!
//! Frame `a` draws `S` sections behind a head point. With the newest point
//! `N`, the actor's current facing frame `F` and the forward distance `d`, the
//! head is `N + F * (0, 0, d)`. Section `k = 1..=S` uses the history point `k`
//! steps older than `N`, the roll `c = i * 0x550 + p + a * u + k * v` and the
//! half angle and radius `(h, r)` from the family table. Its edges are
//! `F * Rz(c +- h) * (0, -(r + w), d)` from that point, in native Euler units
//! of `0x1000` per turn. Quads join section `k` to section `k - 1`; section 1
//! joins the head. Section `k` has raw RGB
//! `bright * f + dim * (1 - f)` with `f = min(trunc(0x1000 / S) * (S - k), 0x1000) / 0x1000`;
//! the head is `dim`. From the drain age on, each frame removes two points from
//! the tail after its draw.
//!
//! | Family | Phase `p` | Roll per frame `u` | Roll per section `v` | Width `w` | Forward `d` | Sections | Switch age | Drain age | Last frame | Bright and dim raw RGB |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Sled first | 0 | `-48` | `64` | 120 | `-600` | 22 | 10 | 16 | 24 | `(32, 32, 136)`, `(0, 0, 8)` |
//! | Blood first | 0 | `-48` | `64` | 120 | `-600` | 22 | 10 | 16 | 24 | `(136, 32, 32)`, `(8, 0, 0)` |
//! | Blood second | 1000 | `-144` | `82` | 300 | `-800` | 15 | 2 | 7 | 16 | `(160, 40, 40)`, `(8, 0, 0)` |
//!
//! The first family's table rises from `(128, 100)` through `(224, 425)` to
//! `(45, 365)`; the second rises from `(64, 50)` to `(285, 665)`. The quads are
//! untextured, Gouraud and additive.
//!
//! # Impact smoke
//!
//! The impact frame sits at the first recipient's horizontal position and the
//! height of the acting actor's attachment point, facing along the actor's
//! facing. A particle draws a native local direction with X and Y in
//! `-0x800..0x800` and Z in `-0x1000..-0x800`, normalized, starts `0..=259`
//! native units along it from the frame origin and flies along it at `290..=409`
//! native units per frame. Each frame removes `1/16` of its speed. They show `SMOKE_1`
//! group `age / 4` for twelve frames at Q12 scale `0xddd * (0xc00..=0x17ff) >> 12`.
//!
//! # Ground sprites
//!
//! Blood Fang's ground sprites start `80` native units above the ground,
//! `768..=2303` native units from the impact in the half plane behind the
//! actor's facing at their birth. They move forward at `100..=259` native units
//! per frame and lose `1/16` of their speed each frame. They show `SLD_FANG`
//! groups `0, 1, 2` and hold the last group for eight frames in total, at Q12
//! scale `0x2333 * (0xa00..=0x15ff) >> 12` across and twice that along the
//! facing. On every frame they lie flat in the actor's current facing frame,
//! rotated by native Euler `(0x400, 0, 0)`, with the texture top toward the
//! facing; each frame draws a one-frame sprite.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`.

use crate::native::world;
use crate::sprite_euler;
use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        mix_raw, ramp_step, BasisFrame, ContinuityKey, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, SoundRecipe,
        SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale, TrailQuad, TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

const RIBBON_SOUND: u16 = 0x186;

/// Declares the impact smoke and ground banks shared by both fang scripts.
const ASSETS: [EffectAsset; 2] = [
    EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/limit3/sld_fang/smoke_1.s",
        SpriteTextures::Single("ff7/data/battle/slmoke_1.tex"),
        SpriteFrames::Indices(&SMOKE_FRAMES),
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        1,
        "ff7/data/battle/sld_fang.s",
        SpriteTextures::Single("ff7/data/battle/sld_fang.tex"),
        SpriteFrames::Indices(&GROUND_FRAMES),
        EffectBlend::Additive,
    )),
];

/// Declares the Sled Fang dispatch entry.
pub(crate) static SLED_FANG: EffectScript = EffectScript {
    name: "sled-fang",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&SLED_START),
};

/// Declares the Blood Fang dispatch entry.
pub(crate) static BLOOD_FANG: EffectScript = EffectScript {
    name: "blood-fang",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&BLOOD_START),
};

/// Draws the fang ribbons along the charge and the burst at the impact.
#[derive(Clone)]
struct Fang {
    /// Script-owned variant timing and colors.
    variant: &'static FangVariant,
    /// Live Blood Fang ground sprites, in birth order.
    ground: Vec<GroundSprite>,
    /// Continuity key of the next started ground sprite.
    keys: u16,
}

/// Supplies the state cloned at each Sled Fang invocation.
static SLED_START: Fang = Fang {
    variant: &SLED,
    ground: Vec::new(),
    keys: 0,
};

/// Supplies the state cloned at each Blood Fang invocation.
static BLOOD_START: Fang = Fang {
    variant: &BLOOD,
    ground: Vec::new(),
    keys: 0,
};

/// Holds a Blood Fang ground sprite's native state.
#[derive(Clone)]
struct GroundSprite {
    /// Native X/Z offset from the impact point.
    offset: IVec2,
    /// Native X/Z velocity per frame.
    velocity: IVec2,
    /// Q12 scale across the facing; the scale along it is twice this.
    scale: i32,
    /// Draw age in battle frames.
    age: usize,
    /// Continuity key of the sprite.
    key: u16,
}

/// Selects the ribbons and the impact of a fang variant.
struct FangVariant {
    /// Ribbon families in start order.
    ribbons: &'static [RibbonFamily],
    /// Smoke births on each impact birth frame.
    smoke: u16,
    /// Reports whether the impact births ground sprites.
    ground: bool,
    /// Age that ends the effect, after the last particle.
    returns: u32,
}

/// Defines a family of three ribbons that start together.
#[derive(Debug)]
struct RibbonFamily {
    /// Invocation age that starts the family.
    age: u32,
    /// Roll phase added to every ribbon, in native angle units of `0x1000` per turn.
    phase: i32,
    /// Roll change per frame in native angle units.
    roll_age: i32,
    /// Roll change per section in native angle units.
    roll_section: i32,
    /// Width added to the table radius in native units.
    width: i32,
    /// Forward distance along native local Z in native units, negative in front of the actor.
    forward: i32,
    /// Half angle and radius of each section, indexed by the section, in native units.
    table: &'static [(i32, i32)],
    /// Maximum drawn sections.
    sections: usize,
    /// Ribbon age from which a frame inserts four points instead of two.
    switch: u16,
    /// Ribbon age from which each frame removes two points after its draw.
    drain: u16,
    /// Last ribbon age that draws.
    last: u16,
    /// Raw RGB that the brightest section approaches.
    bright: [u8; 3],
    /// Raw RGB of the head and the tail.
    dim: [u8; 3],
}

/// Lists the first family's half angle and radius per section in native units.
const FIRST_TABLE: [(i32, i32); 24] = [
    (0, 0),
    (128, 100),
    (148, 180),
    (168, 240),
    (180, 290),
    (198, 330),
    (208, 370),
    (216, 400),
    (224, 410),
    (224, 420),
    (224, 425),
    (224, 420),
    (220, 415),
    (210, 410),
    (200, 405),
    (190, 400),
    (175, 395),
    (155, 390),
    (135, 385),
    (110, 380),
    (80, 375),
    (65, 370),
    (50, 365),
    (45, 365),
];

/// Lists the second family's half angle and radius per section in native units.
const SECOND_TABLE: [(i32, i32); 16] = [
    (0, 0),
    (64, 50),
    (96, 150),
    (128, 270),
    (148, 340),
    (168, 400),
    (180, 450),
    (198, 490),
    (208, 520),
    (216, 540),
    (224, 565),
    (228, 580),
    (240, 605),
    (255, 625),
    (270, 645),
    (285, 665),
];

/// Defines the ribbon history length: the 24-entry ring keeps at most 23 points.
const HISTORY: usize = 23;

/// Defines the ribbon height: native Y -380 converts to Bevy Y 3.8.
const RIBBON_HEIGHT: f32 = 380.0 * BATTLE_SCALE;

/// Draws a fang ribbon from the actor's point history.
///
/// Anchors are the acting actor's attachment point 10 and its placement.
#[derive(Debug)]
struct FangRibbon {
    /// Family parameters.
    family: &'static RibbonFamily,
    /// Ribbon roll start: `i * 0x550` plus the family phase.
    roll: i32,
}

impl FangRibbon {
    /// Returns the section edge offset in the actor's facing frame at native roll `roll` and radius `radius`.
    fn edge(&self, roll: i32, radius: i32, facing: &Quat) -> Vec3 {
        // Native (0, -(r + w), d) converts to Bevy (0, r + w, -d) * 0.01.
        let offset = Vec3::new(
            0.0,
            (radius + self.family.width) as f32,
            -self.family.forward as f32,
        ) * BATTLE_SCALE;
        *facing * euler_yxz(IVec3::new(0, 0, roll)) * offset
    }
}

impl QuadTrailBuilder for FangRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let family = self.family;
        if frame.age > family.last {
            return Ok(false);
        }
        let ground = |position: Vec3| Vec3::new(position.x, RIBBON_HEIGHT, position.z);
        let Some(seed) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let mut points = vec![ground(seed.position)];
        let mut count = 1_usize;
        let mut facing = Quat::IDENTITY;
        for (age, sample) in frame.samples.iter().enumerate() {
            let (Some(point), Some(placement)) = (sample.first(), sample.get(1)) else {
                return Ok(false);
            };
            facing = placement.rotation;
            let next = ground(point.position);
            let last = points.last().cloned().unwrap_or(next);
            let middle = (next + last) * 0.5;
            if age < usize::from(family.switch) {
                points.extend([middle, next]);
                count += 2;
            } else {
                points.extend([(middle + last) * 0.5, middle, (middle + next) * 0.5, next]);
                count += 4;
            }
            count = count.min(HISTORY);
            // Earlier frames drain after their draw; the current frame draws first.
            if age + 1 < frame.samples.len() && age >= usize::from(family.drain) {
                count = count.saturating_sub(2);
            }
        }
        let Some(newest) = points.last().cloned() else {
            return Ok(false);
        };
        let sections = count.saturating_sub(1).min(family.sections);
        let age = i32::from(frame.age);
        // Native (0, 0, d) in the facing frame converts to Bevy (0, 0, -d) * 0.01.
        let head = newest + facing * Vec3::new(0.0, 0.0, -family.forward as f32 * BATTLE_SCALE);
        let mut previous = [
            TrailVertex::raw(head, family.dim),
            TrailVertex::raw(head, family.dim),
        ];
        for section in 1..=sections {
            let (Some(point), Some((half, radius))) = (
                points
                    .len()
                    .checked_sub(section + 1)
                    .and_then(|index| points.get(index)),
                family.table.get(section),
            ) else {
                break;
            };
            let roll = self.roll + age * family.roll_age + section as i32 * family.roll_section;
            let rgb = mix_raw(
                family.dim,
                family.bright,
                ramp_step(sections - section, sections),
            );
            let current = [
                TrailVertex::raw(*point + self.edge(roll + half, *radius, &facing), rgb),
                TrailVertex::raw(*point + self.edge(roll - half, *radius, &facing), rgb),
            ];
            TrailQuad::strip(&previous, &current, false, quads);
            previous = current;
        }
        Ok(true)
    }
}

/// Defines Sled Fang: blue ribbons and eight smoke particles per frame.
static SLED: FangVariant = FangVariant {
    ribbons: &[RibbonFamily {
        bright: [32, 32, 136],
        dim: [0, 0, 8],
        ..FIRST
    }],
    smoke: 8,
    ground: false,
    returns: 41,
};

/// Defines Blood Fang: two red ribbon families, eleven smoke particles per frame and ground sprites.
static BLOOD: FangVariant = FangVariant {
    ribbons: &[
        RibbonFamily {
            bright: [136, 32, 32],
            dim: [8, 0, 0],
            ..FIRST
        },
        RibbonFamily {
            age: 21,
            phase: 1000,
            roll_age: -144,
            roll_section: 82,
            width: 300,
            forward: -800,
            table: &SECOND_TABLE,
            sections: 15,
            switch: 2,
            drain: 7,
            last: 16,
            bright: [160, 40, 40],
            dim: [8, 0, 0],
        },
    ],
    smoke: 11,
    ground: true,
    // The red emitter retires after its age 14, which is owner age 41.
    returns: 42,
};

/// Defines the first ribbon family's geometry and timing; colors differ by variant.
const FIRST: RibbonFamily = RibbonFamily {
    age: 12,
    phase: 0,
    roll_age: -48,
    roll_section: 64,
    width: 120,
    forward: -600,
    table: &FIRST_TABLE,
    sections: 22,
    switch: 10,
    drain: 16,
    last: 24,
    bright: [255, 255, 255],
    dim: [0, 0, 0],
};

/// Defines the age that captures the impact frames and starts the smoke.
const IMPACT_AGE: u32 = 27;

/// Defines the number of smoke birth frames.
const SMOKE_TICKS: u32 = 3;

/// Defines the first ground sprite age: emitter ages 1..=4.
const GROUND_AGE: u32 = IMPACT_AGE + 1;

/// Defines the number of ground sprite birth frames.
const GROUND_TICKS: u32 = 4;

/// Defines the ground sprite births on each birth frame.
const GROUND_COUNT: u16 = 4;

/// Identifies the impact frame.
const IMPACT: usize = 0;

/// Identifies the world-axis frame at the ground sprite height below the impact.
const GROUND: usize = 1;

/// Identifies the frame that follows the acting actor's facing on each frame.
const FACING: usize = 2;

/// Defines the ground sprite lifetime: ages 0 through 7.
const GROUND_LIFE: usize = 8;

/// Defines the ground sprite height: native Y `-80` converts to Bevy Y `0.8`.
const GROUND_HEIGHT: f32 = 80.0 * BATTLE_SCALE;

/// Lists the `SMOKE_1` groups in display order: group `age / 4` over twelve frames.
const SMOKE_FRAMES: [usize; 12] = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2];

/// Lists the `SLD_FANG` groups in display order: its three groups, then the last group held.
const GROUND_FRAMES: [usize; 8] = [0, 1, 2, 2, 2, 2, 2, 2];

/// Defines the ribbon roll step between the three ribbons in native angle units.
const RIBBON_STEP: i32 = 0x550;

impl EffectBehavior for Fang {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let variant = self.variant;
        for family in variant.ribbons.iter().filter(|family| family.age == age) {
            let mut effect = context.branch(None, 0);
            if age == FIRST.age {
                effect.start(EffectOperation::sound(SoundRecipe::center(RIBBON_SOUND)))?;
            }
            for ribbon in 0..3 {
                effect.start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
                    vec![
                        EffectAnchor::source(PointSelection::Attachment(10)),
                        EffectAnchor::source(PointSelection::Placement),
                    ],
                    family.last + 1,
                    family.last + 1,
                    Arc::new(FangRibbon {
                        family,
                        roll: ribbon * RIBBON_STEP + family.phase,
                    }),
                )))?;
            }
        }
        if age == IMPACT_AGE {
            let source = context
                .source
                .clone()
                .context("fang requires the acting actor's pose")?;
            let facing = (source.rotation * Vec3::Z * Vec3::new(1.0, 0.0, 1.0))
                .try_normalize()
                .context("fang actor facing is vertical")?;
            let mut effect = context.branch(Some(0), 0);
            // The upright frames keep world Y, so their offsets set absolute heights.
            for (slot, height, heading) in [
                (IMPACT, source.position.y, facing),
                (GROUND, GROUND_HEIGHT, Vec3::Z),
            ] {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(slot),
                    origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    axes: Vec3::new(1.0, 0.0, 1.0),
                    heading: FrameHeading::Direction(heading),
                    offset: Vec3::new(0.0, height, 0.0),
                    reach: None,
                    floor: false,
                }))?;
            }
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x1a3,
                EffectAnchor::frame(IMPACT, Vec3::ZERO),
            )))?;
        }
        if (IMPACT_AGE..IMPACT_AGE + SMOKE_TICKS).contains(&age) {
            for _ in 0..variant.smoke {
                let random = &mut context.random;
                // The native local direction has X and Y in -0x800..0x800 and Z in
                // -0x1000..-0x800, normalized; position and speed share it.
                let direction = Vec3::new(
                    random.random_range(-0x800..0x800) as f32,
                    random.random_range(-0x800..0x800) as f32,
                    -(random.random_range(0..0x800) + 0x800) as f32,
                )
                .normalize_or(Vec3::NEG_Z);
                let distance = random.random_range(0..260) as f32;
                let speed = random.random_range(290..410) as f32;
                // Native frame-local (x, y, z) is Bevy (x, -y, -z) in the facing frame.
                let local = direction * Vec3::new(1.0, -1.0, -1.0);
                context
                    .branch(Some(0), 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            anchor: EffectAnchor::frame(IMPACT, Vec3::ZERO),
                            // Q12 0xddd * 0xc00 >> 12 = 0xa65 and 0xddd * 0x17ff >> 12 = 0x14c9.
                            scale: SpriteScale::UniformRange {
                                min: Q12(0xa65).to_f32(),
                                max: Q12(0x14c9).to_f32(),
                            },
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed {
                                value: local * distance * BATTLE_SCALE,
                            },
                            velocity: VectorSpread::Fixed {
                                value: local * speed * BATTLE_SCALE * BATTLE_RATE,
                            },
                        },
                        // Each frame removes v >> 4 after the move.
                        velocity_scale: Vec3::splat(15.0 / 16.0),
                        integrator: ParticleIntegrator::PositionFirst,
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if variant.ground && (GROUND_AGE..GROUND_AGE + GROUND_TICKS).contains(&age) {
            let rotation = context
                .source
                .as_ref()
                .context("fang requires the acting actor's pose")?
                .rotation;
            for _ in 0..GROUND_COUNT {
                let random = &mut context.random;
                // The native local half plane behind the facing: X in -0x800..0x800, Z in
                // 0..0x800, normalized and turned by the acting yaw.
                let direction = Vec3::new(
                    random.random_range(-0x800..0x800) as f32,
                    0.0,
                    random.random_range(0..0x800) as f32,
                )
                .normalize_or(Vec3::Z);
                let distance = (random.random_range(0..0x600) + 0x300) as f32;
                let speed = (random.random_range(0..0xa0) + 100) as f32;
                let scale = Q12(0x2333).mul(random.random_range(0..0xc00) + 0xa00);
                // Native (x, y, z) is Bevy (x, -y, -z); the facing turns it into world axes.
                let place = rotation * (direction * Vec3::new(1.0, 0.0, -1.0)) * distance;
                // The compiled native (0, 0, -0x1000) is the facing, Bevy +Z.
                let push = rotation * Vec3::Z * speed;
                // World Bevy (x, z) back to native (x, -z), truncated like the Q12 products.
                let native =
                    |value: Vec3| IVec2::new(value.x.trunc() as i32, -value.z.trunc() as i32);
                self.ground.push(GroundSprite {
                    offset: native(place),
                    velocity: native(push),
                    scale,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if !self.ground.is_empty() {
            let mut effect = context.branch(Some(0), 0);
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FACING),
                origin: EffectAnchor::source(PointSelection::Placement),
                axes: Vec3::ONE,
                heading: FrameHeading::Facing,
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            for sprite in &mut self.ground {
                let scale = Q12(sprite.scale).to_f32();
                // Each sprite continues its draw of the previous frame as it slides.
                effect.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    continuity: Some(ContinuityKey(sprite.key)),
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(sprite.age),
                            ticks: 1,
                        },
                        // Native world (x, z) converts to Bevy (x, -z) at the battle scale.
                        anchor: EffectAnchor::frame(
                            GROUND,
                            world(IVec3::new(sprite.offset.x, 0, sprite.offset.y)),
                        ),
                        // The native Y scale is twice the X scale.
                        scale: SpriteScale::StretchedRange {
                            min: scale,
                            max: scale,
                            stretch: Vec2::new(1.0, 2.0),
                        },
                        // Native Euler (0x400, 0, 0) in the live facing lays the sheet flat with
                        // its top along the facing.
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Slot(FrameSlot(FACING))),
                            angles: VectorSpread::Fixed {
                                value: sprite_euler(Vec3::new(0x400 as f32, 0.0, 0.0)),
                            },
                            rates: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
                sprite.offset += sprite.velocity;
                sprite.velocity -= sprite.velocity >> 4;
                sprite.age += 1;
            }
            self.ground.retain(|sprite| sprite.age < GROUND_LIFE);
        }
        Ok(Flow::until(age >= variant.returns))
    }
}
