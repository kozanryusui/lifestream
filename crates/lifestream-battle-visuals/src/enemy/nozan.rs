//! Defines NOZAN, falling stars and crosses that orbit down onto the recipients.
//!
//! Northern Cross plays [`NOZAN`](crate::enemy::nozan::NOZAN) (enemy effect `0x44`). [`Nozan`] is a
//! mask-wide owner of 80 ticks that simulates every child of the cast.
//! Children draw one-tick clips in world axes.
//!
//! # Timeline
//!
//! Ages are owner ages. The center `c` is the mean of the recipients'
//! attachment selector 0 points, saved on age 0.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x123` at the acting enemy. Darkens the arena toward black: stage fade `(0x1000 << 16) / 20` per tick, read `>> 16`, to `0x1000`. |
//! | 0..=29 | Starts two `HOSI` stars with modes 0 and 1. |
//! | 16..=28, even | Starts a `NOZAN` cross with a random mode. |
//! | 21..=59 | Starts a `JO_C03` spark at each recipient's attachment selector 0 point plus independent native offsets in `[-500, 499]`. |
//! | 68, 70, 72 | Starts a `BAKU1` burst at each recipient's point plus offsets in `[-700, 699]` and a random `ELEHIT1..4` spark plus offsets in `[-300, 299]`. |
//! | 70 | Reveals every result and plays sound `0xfa`, before the births of that age. |
//! | 80 | Brings the arena back over 20 ticks; returns after every child finishes. |
//!
//! # Children
//!
//! Stars and crosses start at native `(c.x, -4000, c.z)` with a random angle
//! `t` and radius `r = random % 4000`; they draw at `(c.x + (sin(t) * r >>
//! 12), y, c.z + (cos(t) * r >> 12))`. After each draw `y` gains 133 and `t`
//! gains `64 - 128 * mode`. Children draw first and then move. Mesh controls
//! and sprite grays follow [`fade`], [`color::modulation`] and [`gray`].
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | `HOSI` star | 0..=29 | Group 0 at Q12 scale `0x1000 + ((sin(768 * a) << 11) >> 12)`, gray 128 on ages 0..=22 and `16 * (30 - a)` after. |
//! | `NOZAN` cross | 0..=29 | Turned by native Euler `(256 * a, 512 * a, 0)`, Q12 scale `0x1000`, fade control 0. After its age 29 draw it starts an expansion at that drawn point. |
//! | Expansion | 0..=19 | `DOMU1`, then `SOTO1`, turned by `256 * a` about native Y, Q12 scale `0x1000 + 512 * a`, control `128 - 6 * a`. |
//! | `JO_C03` spark | 0..=7 | Group `a` at Q12 scale `0x1800`. |
//! | `ELEHIT1..4` spark | 0..=11 | Group `a` at Q12 scale `0x2000`. |
//! | `BAKU1` burst | 0..=15 | Group `a` at Q12 scale `0x2000`. |
//!
//! Recipient sprites belong to the actor pool and draw from the tick after
//! their birth; they do not move.
//!
//! # Differences
//!
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::frames::continued;
use super::re_do::{capture_world, clip, gray, sprite};
use crate::native::native;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAssetId, PointSelection,
        SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const REVEAL_SOUND: u16 = 0xfa;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares NOZAN's meshes, sprite banks and its dispatch entry.
///
/// Mesh descriptors have multiplier 25 and flags `0x00b1` (additive); `SOKO`
/// loads in the original but never draws. Sprite descriptors have flags
/// `0x2a39` (additive); palette rows are the packed palette `>> 6` minus the
/// texture's palette origin 480. `JO_C03` draws from stage page `seffect3`.
pub(crate) static NOZAN: EffectScript = EffectScript {
    name: "nozan",
    assets: &[
        mesh(CROSS.0, "ff7/data/battle/nozan.rsd", None),
        mesh(
            SHELL.0,
            "ff7/data/battle/special/nozan/soto1.rsd",
            Some("ff7/data/battle"),
        ),
        mesh(DOME.0, "ff7/data/battle/special/nozan/domu1.rsd", None),
        bank(
            &STAR,
            "ff7/data/battle/special/nozan/hosi.s",
            "ff7/data/battle/northe03.tex",
            1,
        ),
        bank(
            &SPARKS[0],
            "ff7/data/battle/special/nozan/jo_c03.s",
            "ff7/data/battle/seffect3.tex",
            8,
        ),
        bank(
            &SPARKS[1],
            "ff7/data/battle/special/nozan/elehit1.s",
            NORTHE01,
            12,
        ),
        bank(
            &SPARKS[2],
            "ff7/data/battle/special/nozan/elehit2.s",
            NORTHE01,
            12,
        ),
        bank(
            &SPARKS[3],
            "ff7/data/battle/special/nozan/elehit3.s",
            NORTHE01,
            12,
        ),
        bank(
            &SPARKS[4],
            "ff7/data/battle/special/nozan/elehit4.s",
            NORTHE01,
            12,
        ),
        bank(
            &SPARKS[5],
            "ff7/data/battle/special/nozan/baku1.s",
            "ff7/data/battle/northe00.tex",
            16,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Names the texture of the `ELEHIT1..4` banks.
const NORTHE01: &str = "ff7/data/battle/northe01.tex";

/// Declares an additive mesh with the descriptor multiplier 25.
const fn mesh(
    asset: usize,
    descriptor: &'static str,
    texture_directory: Option<&'static str>,
) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares the sprite bank `bank` with `groups` groups and its palette row.
const fn bank(
    bank: &Bank,
    table: &'static str,
    texture: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Describes a sprite bank and how its sprites draw.
struct Bank {
    /// Sprite bank identity.
    asset: SpriteAssetId,
    /// Palette row: packed palette `>> 6` minus 480.
    palette: u8,
    /// Q12 scale.
    scale: i32,
    /// Lifetime, one tick per group.
    ticks: i32,
}

/// Identifies the `NOZAN` cross mesh.
const CROSS: MeshAssetId = MeshAssetId(0);
/// Identifies the `SOTO1` shell mesh.
const SHELL: MeshAssetId = MeshAssetId(1);
/// Identifies the `DOMU1` dome mesh.
const DOME: MeshAssetId = MeshAssetId(2);
/// Describes the `HOSI` star bank: packed palette `0x7908 >> 6 = 484` gives row 4.
const STAR: Bank = Bank {
    asset: SpriteAssetId(0),
    palette: 4,
    scale: 0x1000,
    ticks: 30,
};
/// Describes the recipient sprite modes 0..=5.
///
/// | Mode | Bank | Packed palette | Row |
/// | --- | --- | --- | --- |
/// | 0 | `JO_C03` | `0x7d87 >> 6 = 502` | 22 |
/// | 1..=4 | `ELEHIT1..4` | `0x7848 >> 6 = 481` | 1 |
/// | 5 | `BAKU1` | `0x7808 >> 6 = 480` | 0 |
const SPARKS: [Bank; 6] = [
    Bank {
        asset: SpriteAssetId(1),
        palette: 22,
        scale: 0x1800,
        ticks: 8,
    },
    Bank {
        asset: SpriteAssetId(2),
        palette: 1,
        scale: 0x2000,
        ticks: 12,
    },
    Bank {
        asset: SpriteAssetId(3),
        palette: 1,
        scale: 0x2000,
        ticks: 12,
    },
    Bank {
        asset: SpriteAssetId(4),
        palette: 1,
        scale: 0x2000,
        ticks: 12,
    },
    Bank {
        asset: SpriteAssetId(5),
        palette: 1,
        scale: 0x2000,
        ticks: 12,
    },
    Bank {
        asset: SpriteAssetId(6),
        palette: 0,
        scale: 0x2000,
        ticks: 16,
    },
];

/// Defines the owner age at which the root returns.
const OWNER_TICKS: u32 = 80;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 70;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 20;
/// Defines the lifetime of a star and of a cross.
const ORBIT_TICKS: i32 = 30;
/// Defines the expansion lifetime.
const EXPANSION_TICKS: i32 = 20;

/// Plays the owner timeline and every child of the cast.
///
/// Action bindings must supply each recipient's attachment selector 0.
#[derive(Clone)]
struct Nozan {
    /// Native center `c`, saved on age 0.
    center: IVec3,
    /// Live stars.
    stars: Vec<Orbit>,
    /// Live crosses.
    crosses: Vec<Orbit>,
    /// Live expansions: native point, age and first of two continuity keys.
    expansions: Vec<(IVec3, i32, u16)>,
    /// Live recipient sprites: mode, native point and age; negative on the birth tick, which does not draw.
    sparks: Vec<(usize, IVec3, i32)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Nozan = Nozan {
    center: IVec3::ZERO,
    stars: Vec::new(),
    crosses: Vec::new(),
    expansions: Vec::new(),
    sparks: Vec::new(),
};

/// Continuity keys of the stars, plus two per birth age and the mode.
const STAR_KEY: u16 = 0;
/// Continuity keys of the crosses, plus the birth age.
const CROSS_KEY: u16 = 64;
/// Continuity keys of the expansions, two per cross.
const EXPANSION_KEY: u16 = 128;

/// Stores a star or a cross on its orbit.
#[derive(Clone)]
struct Orbit {
    /// Native Y.
    y: i32,
    /// Native angle `t`, `0x1000` per turn.
    angle: i32,
    /// Native radius `r`.
    radius: i32,
    /// Mode 0 turns by `+64` per tick and mode 1 by `-64`.
    mode: i32,
    /// Child age.
    age: i32,
    /// Continuity key of the star sprite or the cross mesh.
    key: u16,
}

impl Orbit {
    /// Returns the native draw point around the center `center`.
    fn point(&self, center: IVec3) -> IVec3 {
        IVec3::new(
            center.x + TRIG.sin(Angle(self.angle)).mul(self.radius),
            self.y,
            center.z + TRIG.cos(Angle(self.angle)).mul(self.radius),
        )
    }

    /// Moves along the orbit and ages by one tick.
    fn advance(&mut self) {
        self.y += 133;
        self.angle += 64 - 128 * self.mode;
        self.age += 1;
    }
}

/// Lists the native attachment selector 0 point of every bound recipient.
fn recipient_points(context: &EffectContext) -> Vec<IVec3> {
    context
        .recipient_points
        .iter()
        .flatten()
        .filter_map(|point| point.attachments.first().cloned().flatten())
        .map(native)
        .collect()
}

/// Returns independent native offsets in `[-half, half - 1]`.
fn jitter(context: &mut EffectContext, half: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(0..2 * half) - half,
        context.random.random_range(0..2 * half) - half,
        context.random.random_range(0..2 * half) - half,
    )
}

impl Nozan {
    /// Starts the children of owner age `age`.
    fn births(&mut self, context: &mut EffectContext, age: u32) {
        let orbit = |context: &mut EffectContext, mode: i32, key: u16| {
            let angle = context.random.random_range(0..0x1000);
            let radius = context.random.random_range(0..4000);
            Orbit {
                y: -4000,
                angle,
                radius,
                mode,
                age: 0,
                key,
            }
        };
        if age < 30 {
            for mode in 0..2 {
                let star = orbit(context, mode, STAR_KEY + 2 * age as u16 + mode as u16);
                self.stars.push(star);
            }
        }
        if (16..30).contains(&age) && age.is_multiple_of(2) {
            let mut cross = orbit(context, 0, CROSS_KEY + age as u16);
            cross.mode = context.random.random_range(0..2);
            self.crosses.push(cross);
        }
        if (21..60).contains(&age) {
            for point in recipient_points(context) {
                let offset = jitter(context, 500);
                self.sparks.push((0, point + offset, -1));
            }
        }
        if (68..74).contains(&age) && age.is_multiple_of(2) {
            for point in recipient_points(context) {
                let burst = jitter(context, 700);
                self.sparks.push((5, point + burst, -1));
                let offset = jitter(context, 300);
                let mode = context.random.random_range(1..5);
                self.sparks.push((mode, point + offset, -1));
            }
        }
    }

    /// Draws and moves every child.
    fn draw(&mut self, operations: &mut Vec<EffectOperation>) {
        for (mode, point, age) in &mut self.sparks {
            let bank = SPARKS.get(*mode).filter(|_| *age >= 0);
            if let Some(bank) = bank {
                operations.push(sprite(
                    bank.asset,
                    bank.palette,
                    *age as usize,
                    *point,
                    0.0,
                    bank.scale,
                    0,
                    gray(128),
                ));
            }
            *age += 1;
        }
        self.sparks
            .retain(|(mode, _, age)| SPARKS.get(*mode).is_some_and(|bank| *age < bank.ticks));
        for star in &mut self.stars {
            let scale = STAR.scale + TRIG.sin(Angle(768 * star.age)).mul(0x800);
            let color = if star.age < 23 {
                gray(128)
            } else {
                gray(16 * (ORBIT_TICKS - star.age))
            };
            operations.push(continued(
                sprite(
                    STAR.asset,
                    STAR.palette,
                    0,
                    star.point(self.center),
                    0.0,
                    scale,
                    0,
                    color,
                ),
                star.key,
            ));
            star.advance();
        }
        self.stars.retain(|star| star.age < STAR.ticks);
        for cross in &mut self.crosses {
            let point = cross.point(self.center);
            operations.push(continued(
                clip(
                    CROSS,
                    point,
                    Some(euler_yxz(IVec3::new(256 * cross.age, 512 * cross.age, 0))),
                    Vec3::splat(0x1000 as f32),
                    color::control_mix(0),
                ),
                cross.key,
            ));
            cross.advance();
            // The expansion starts at the point of the last draw, before the move.
            if cross.age == ORBIT_TICKS {
                let key = EXPANSION_KEY + 2 * (cross.key - CROSS_KEY);
                self.expansions.push((point, 0, key));
            }
        }
        self.crosses.retain(|cross| cross.age < ORBIT_TICKS);
        for (point, age, key) in &mut self.expansions {
            let rotation = Some(euler_yxz(IVec3::new(0, 256 * *age, 0)));
            let scale = Vec3::splat((0x1000 + 512 * *age) as f32);
            let control = color::keep(color::modulation(128 - 6 * *age));
            operations.push(continued(
                clip(DOME, *point, rotation, scale, control),
                *key,
            ));
            operations.push(continued(
                clip(SHELL, *point, rotation, scale, control),
                *key + 1,
            ));
            *age += 1;
        }
        self.expansions.retain(|(_, age, _)| *age < EXPANSION_TICKS);
    }
}

impl EffectBehavior for Nozan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let points = recipient_points(context);
            let count = i32::try_from(points.len()).unwrap_or(i32::MAX).max(1);
            // The original sums the points and divides with truncation.
            self.center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
            operations.push(capture_world());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x123,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, FADE_TICKS, OWNER_TICKS, FADE_TICKS, RampTop::Peak)
                            .weights(OWNER_TICKS + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
            operations.push(EffectOperation::sound(SoundRecipe::center(REVEAL_SOUND)));
        }
        if age < OWNER_TICKS {
            self.births(context, age);
        }
        self.draw(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = age + 1 >= OWNER_TICKS
            && self.stars.is_empty()
            && self.crosses.is_empty()
            && self.expansions.is_empty()
            && self.sparks.is_empty();
        Ok(Flow::until(done))
    }
}
