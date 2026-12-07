//! Defines NAPARM, a napalm missile from the acting enemy that bursts into a burning dome at each recipient.
//!
//! Napalm Bomb plays [`NAPARM`](crate::enemy::naparm::NAPARM) (enemy effect `0x6b`); the 8inch
//! Cannon item (item effect `0x37`) plays the same tree. [`Naparm`] runs a branch for each result
//! recipient, starting four ticks apart, and simulates every child of the cast. Children draw
//! one-tick clips in world axes.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment selector 9 point as the source and the recipient's attachment selector 0 point as the target; plays sound `0x82` at the source. |
//! | 0..=9 | Starts four `KEMU11` puffs at the source. |
//! | 5 | Starts two puff emitters at the source. |
//! | 10 | Starts the missile. |
//! | 20 | Starts the ground dome, the ring and twenty `HAHEN1` fragments at the target on the floor; plays sound `0x176` at the recipient. |
//! | 21..=50 | Moves the camera focus by native Y `-8` on even dome ages and `+8` on odd dome ages; the change reaches the view on the next tick. |
//! | 40 | Reveals the recipient's result. |
//! | 55 | Ends the branch; the root returns after the last branch ends and every child finishes. |
//!
//! # Children
//!
//! The facing `h` is the native angle of the source-to-target X/Z direction:
//! `sin(h)` follows X and `cos(h)` follows Z. Children draw first and then
//! move. Mesh controls and sprite grays follow [`fade`], [`color::modulation`]
//! and [`gray`].
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | `KEMU11` puff | 0..=15 | Group `a`, Q12 scale `0x1800`, gray 128. Then moves by its velocity. |
//! | Emitter | 0..=9 | Draws nothing. Moves by its velocity, adds 10 to the Y velocity, then starts a `KEMU2` puff at its new point. |
//! | `KEMU2` puff | 0..=15 | Group `a`, Q12 scale `0x2000`, gray 128, stationary. |
//! | Missile | 0..=9 | `MISA` turned by native Euler XYZ `(-0x400, -0x400, 0)`, then by `h` about native Y, Q12 scale `0x1000`, fade control 0; `HUNSYA` group `a % 3` at Q12 scale `0x2000`; twelve `ENMAKU` sprites, group `i >> 1`, Q12 scale `0x2000`, from the missile point back along `-h` with spacing 80 on even ages and 160 on odd ages. Then moves by `trunc((target - source) / 10)` per axis. |
//! | `HAHEN1` fragment | 0..=29 | Group `random % 7`, Q12 scale `0x2000`, rolled by its roll word, gray 128 on ages 0..=21 and `16 * (30 - a)` after. |
//! | Dome | 0..=29 | `SINDOM1` and `BAKU11` turned by `32 * a` about native Y, Q12 scale `0x1000 + 400 * a`, control `16 * e`; `HIKARI` at the same transform with fade control `0x1000 - 0x200 * e`. |
//! | Ring | 0..=14 | `WA` at native Y `-300`, Q12 scale `1500 * a`, fade control `0x100 * a`. |
//! | `KEMU3` smoke | 0..=7 | Group `a`, Q12 scale `0x1800`, gray `64 - 4 * a`, stationary. |
//!
//! A `KEMU11` puff velocity is native `(cos(t) * 80 >> 12, -(random % 80),
//! sin(t) * 80 >> 12)` for a random angle `t`. An emitter velocity is native
//! `(sin(h ± 300) * 150 >> 12, -(random % 50) - 50, cos(h ± 300) * 150 >> 12)`.
//!
//! A fragment starts with native `(0, m, 0)`, `m = -250 + 2 * (random % 100)
//! - 100`, turned about native Z, then X, by independent random angles in
//! `[-400, 399]`. After each draw it adds its velocity; a positive native Y
//! (below the floor) clamps to zero and reverses the Y velocity; then the Y
//! velocity gains 20 and the roll gains `0x200`.
//!
//! The dome control `e` starts at 8 and falls by 1 after the draws of dome
//! ages 23..=29. After its draws on ages 0..=21 the dome starts four `KEMU3`
//! smokes at native radius `80 * a` in a random direction around the target,
//! native Y `-150`. Smokes belong to the actor pool and draw from the tick
//! after their birth.
//!
//! # Differences
//!
//! - The original morphs the first vertex of `SINDOM1` toward `SINDOM2` with
//!   a counter that the recipient branches share. A branch writes the final
//!   vertex only after the last draw of its dome, so only a later recipient's
//!   dome can show it. Each branch keeps its own counter and control `e`, and
//!   `SINDOM1` keeps its loaded geometry (shared state between recipient
//!   branches; shared-buffer side effects).
//! - The `HAHEN1` roll word starts from a value that the original never
//!   writes; Lifestream starts it at zero (uninitialized values).
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::frames::continued;
use super::re_do::{capture_world, clip, gray, sprite};
use crate::native::native;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, MeshAssetId, PointSelection,
        SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares NAPARM's meshes, sprite banks and its dispatch entry.
///
/// Mesh descriptors have multiplier 25 and flags `0x00b1` (additive). Sprite
/// descriptors have flags `0x2a39` (additive); palette rows are the packed
/// palette `>> 6` minus the texture's palette origin 480. `SINDOM2` and
/// `SENKOU1` load in the original but never draw.
pub(crate) static NAPARM: EffectScript = EffectScript {
    name: "naparm",
    assets: &[
        mesh(MISSILE.0, "ff7/data/battle/special/naparm/misa.rsd"),
        mesh(DOME.0, "ff7/data/battle/special/naparm/sindom1.rsd"),
        mesh(DOME_BURST.0, "ff7/data/battle/special/naparm/baku11.rsd"),
        mesh(DOME_GLOW.0, "ff7/data/battle/special/naparm/hikari.rsd"),
        mesh(RING.0, "ff7/data/battle/special/naparm/wa.rsd"),
        bank(
            EXHAUST,
            "ff7/data/battle/special/naparm/hunsya.s",
            "ff7/data/battle/napalm02.tex",
            3,
        ),
        bank(
            TRAIL_PUFF,
            "ff7/data/battle/special/naparm/kemu11.s",
            "ff7/data/battle/napalm03.tex",
            16,
        ),
        bank(
            PUFF,
            "ff7/data/battle/special/naparm/kemu2.s",
            "ff7/data/battle/napalm02.tex",
            16,
        ),
        bank(
            SMOKE,
            "ff7/data/battle/special/naparm/kemu3.s",
            "ff7/data/battle/napalm02.tex",
            8,
        ),
        bank(
            CONTRAIL,
            "ff7/data/battle/special/naparm/enmaku.s",
            "ff7/data/battle/napalm01.tex",
            6,
        ),
        bank(
            FRAGMENT,
            "ff7/data/battle/special/naparm/hahen1.s",
            "ff7/data/battle/napalm02.tex",
            7,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an additive mesh with the descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares the sprite bank `bank` with `groups` groups and its palette row.
const fn bank(
    bank: Bank,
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

/// Pairs a sprite bank with its palette row.
#[derive(Clone)]
struct Bank {
    /// Sprite bank identity.
    asset: SpriteAssetId,
    /// Palette row: packed palette `>> 6` minus 480.
    palette: u8,
}

/// Identifies the `MISA` missile mesh.
const MISSILE: MeshAssetId = MeshAssetId(0);
/// Identifies the `SINDOM1` dome mesh.
const DOME: MeshAssetId = MeshAssetId(1);
/// Identifies the `BAKU11` dome burst mesh.
const DOME_BURST: MeshAssetId = MeshAssetId(2);
/// Identifies the `HIKARI` dome glow mesh.
const DOME_GLOW: MeshAssetId = MeshAssetId(3);
/// Identifies the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(4);
/// Identifies the `HUNSYA` exhaust bank: packed palette `0x7848 >> 6 = 481` gives row 1.
const EXHAUST: Bank = Bank {
    asset: SpriteAssetId(0),
    palette: 1,
};
/// Identifies the `KEMU11` puff bank: packed palette `0x7908 >> 6 = 484` gives row 4.
const TRAIL_PUFF: Bank = Bank {
    asset: SpriteAssetId(1),
    palette: 4,
};
/// Identifies the `KEMU2` puff bank: packed palette `0x7988 >> 6 = 486` gives row 6.
const PUFF: Bank = Bank {
    asset: SpriteAssetId(2),
    palette: 6,
};
/// Identifies the `KEMU3` smoke bank: packed palette `0x7948 >> 6 = 485` gives row 5.
const SMOKE: Bank = Bank {
    asset: SpriteAssetId(3),
    palette: 5,
};
/// Identifies the `ENMAKU` contrail bank: packed palette `0x7a08 >> 6 = 488` gives row 8.
const CONTRAIL: Bank = Bank {
    asset: SpriteAssetId(4),
    palette: 8,
};
/// Identifies the `HAHEN1` fragment bank: packed palette `0x7888 >> 6 = 482` gives row 2.
const FRAGMENT: Bank = Bank {
    asset: SpriteAssetId(5),
    palette: 2,
};

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 55;
/// Defines the branch age that starts the emitters.
const EMITTER_AGE: u32 = 5;
/// Defines the branch age that starts the missile.
const MISSILE_AGE: u32 = 10;
/// Defines the branch age that starts the dome, the ring and the fragments.
const IMPACT_AGE: u32 = 20;
/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 40;
/// Defines the lifetime of a puff, one tick per `KEMU11` or `KEMU2` group.
const PUFF_TICKS: i32 = 16;
/// Defines the number of puffs an emitter starts, one per tick.
const EMITTER_TICKS: i32 = 10;
/// Defines the missile lifetime.
const MISSILE_TICKS: i32 = 10;
/// Defines the lifetime of the dome and of a fragment.
const DOME_TICKS: i32 = 30;
/// Defines the ring lifetime.
const RING_TICKS: i32 = 15;
/// Defines the lifetime of a smoke, one tick per `KEMU3` group.
const SMOKE_TICKS: i32 = 8;
/// Defines the continuity keys of a missile: the mesh, the exhaust and 12 contrail sprites.
const MISSILE_KEYS: u16 = 14;

/// Plays every recipient branch and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Naparm {
    /// Native source and target points of each started recipient branch.
    lines: Vec<Option<(IVec3, IVec3)>>,
    /// Live `KEMU11` and `KEMU2` puffs.
    puffs: Vec<Puff>,
    /// Live emitters.
    emitters: Vec<Mover>,
    /// Live missiles.
    missiles: Vec<Missile>,
    /// Live `HAHEN1` fragments.
    fragments: Vec<Fragment>,
    /// Live domes.
    domes: Vec<Dome>,
    /// Live rings: native point, age and continuity key.
    rings: Vec<(IVec3, i32, u16)>,
    /// Live `KEMU3` smokes: native point and age.
    smokes: Vec<(IVec3, i32)>,
    /// First continuity key that no started child uses.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Naparm = Naparm {
    lines: Vec::new(),
    puffs: Vec::new(),
    emitters: Vec::new(),
    missiles: Vec::new(),
    fragments: Vec::new(),
    domes: Vec::new(),
    rings: Vec::new(),
    smokes: Vec::new(),
    keys: 0,
};

/// Stores a native point that moves by a native velocity per tick.
#[derive(Clone)]
struct Mover {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Child age.
    age: i32,
}

/// Stores a `KEMU11` or a `KEMU2` puff.
#[derive(Clone)]
struct Puff {
    /// Point, velocity and age; a `KEMU2` puff has zero velocity.
    mover: Mover,
    /// Selects `KEMU11` at Q12 scale `0x1800` when true and `KEMU2` at `0x2000` otherwise.
    trail: bool,
    /// Continuity key of a moving puff; still puffs have none.
    key: Option<u16>,
}

/// Stores a missile.
#[derive(Clone)]
struct Missile {
    /// Point, per-tick step and age.
    mover: Mover,
    /// Native facing `h`, `0x1000` per turn.
    facing: i32,
    /// First of the [`MISSILE_KEYS`] continuity keys of the missile draws.
    key: u16,
}

/// Stores a `HAHEN1` fragment.
#[derive(Clone)]
struct Fragment {
    /// Point, velocity and age.
    mover: Mover,
    /// `HAHEN1` group `0..=6`.
    group: usize,
    /// Native roll word, `0x1000` per turn.
    roll: i32,
    /// Continuity key of the fragment sprite.
    key: u16,
}

/// Stores a dome.
#[derive(Clone)]
struct Dome {
    /// Native floor point under the target.
    point: IVec3,
    /// Dome control `e`.
    control: i32,
    /// Dome age.
    age: i32,
    /// First of the three continuity keys of the dome meshes.
    key: u16,
}

/// Returns the native angle of the X/Z direction `(x, z)`: `sin` follows X and `cos` follows Z.
fn facing(x: i32, z: i32) -> i32 {
    Angle::units_from_radians((x as f32).atan2(z as f32)).round() as i32
}

/// Builds the camera focus track of a dome: native Y `-8` on even ages and `+8` on odd ages.
fn dome_shake() -> EffectOperation {
    let samples = (0..DOME_TICKS)
        .map(|age| CameraOffset {
            // Native Y -8 points up, so Bevy Y moves by 8 * 0.01 = 0.08.
            focus: Vec3::new(0.0, if age % 2 == 0 { 0.08 } else { -0.08 }, 0.0),
            ..CameraOffset::ZERO
        })
        .collect::<Vec<_>>();
    EffectOperation::Camera(CameraRecipe {
        ticks: samples.len() as u16,
        samples: Cow::Owned(samples),
    })
}

/// Samples a fragment's native velocity: `(0, m, 0)` turned about native Z, then X.
fn fragment_velocity(context: &mut EffectContext) -> IVec3 {
    let magnitude = -250 + 2 * context.random.random_range(0..100) - 100;
    let x_angle = context.random.random_range(0..800) - 400;
    let z_angle = context.random.random_range(0..800) - 400;
    let (cos_x, sin_x) = (TRIG.cos(Angle(x_angle)), TRIG.sin(Angle(x_angle)));
    let (cos_z, sin_z) = (TRIG.cos(Angle(z_angle)), TRIG.sin(Angle(z_angle)));
    // Rz maps (0, m, 0) to (-sin_z * m, cos_z * m, 0); Rx then turns Y into Z.
    let y = cos_z.mul(magnitude);
    IVec3::new((-sin_z).mul(magnitude), cos_x.mul(y), sin_x.mul(y))
}

impl Naparm {
    /// Runs the timeline of the recipient branch `recipient` at branch age `age`.
    fn branch(
        &mut self,
        context: &mut EffectContext,
        recipient: usize,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) -> Result<()> {
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten())
                .map(native)
                .context("naparm requires the acting actor's attachment selector 9")?;
            let target = context
                .recipient_points
                .get(recipient)
                .cloned()
                .flatten()
                .and_then(|point| point.attachments.first().cloned().flatten())
                .map(native)
                .context("naparm requires the recipient's attachment selector 0")?;
            if self.lines.len() <= recipient {
                self.lines.resize(recipient + 1, None);
            }
            if let Some(line) = self.lines.get_mut(recipient) {
                *line = Some((source, target));
            }
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x82,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let Some((source, target)) = self.lines.get(recipient).cloned().flatten() else {
            return Ok(());
        };
        let delta = target - source;
        let heading = facing(delta.x, delta.z);
        if age < MISSILE_AGE {
            for _ in 0..4 {
                let angle = context.random.random_range(0..0x1000);
                let rise = context.random.random_range(0..80);
                let key = self.keys;
                self.keys = self.keys.wrapping_add(1);
                self.puffs.push(Puff {
                    mover: Mover {
                        position: source,
                        velocity: IVec3::new(
                            TRIG.cos(Angle(angle)).mul(80),
                            -rise,
                            TRIG.sin(Angle(angle)).mul(80),
                        ),
                        age: 0,
                    },
                    trail: true,
                    key: Some(key),
                });
            }
        }
        if age == EMITTER_AGE {
            for side in [-300, 300] {
                let fall = context.random.random_range(0..50);
                self.emitters.push(Mover {
                    position: source,
                    velocity: IVec3::new(
                        TRIG.sin(Angle(heading + side)).mul(150),
                        -fall - 50,
                        TRIG.cos(Angle(heading + side)).mul(150),
                    ),
                    age: 0,
                });
            }
        }
        if age == MISSILE_AGE {
            let key = self.keys;
            self.keys = self.keys.wrapping_add(MISSILE_KEYS);
            self.missiles.push(Missile {
                mover: Mover {
                    position: source,
                    // Integer division truncates toward zero on each axis.
                    velocity: delta / 10,
                    age: 0,
                },
                facing: heading,
                key,
            });
        }
        if age == IMPACT_AGE {
            let floor = IVec3::new(target.x, 0, target.z);
            let key = self.keys;
            self.keys = self.keys.wrapping_add(4);
            self.domes.push(Dome {
                point: floor,
                control: 8,
                age: 0,
                key,
            });
            self.rings
                .push((IVec3::new(target.x, -300, target.z), 0, key.wrapping_add(3)));
            for _ in 0..20 {
                let velocity = fragment_velocity(context);
                let group = context.random.random_range(0..7);
                let key = self.keys;
                self.keys = self.keys.wrapping_add(1);
                self.fragments.push(Fragment {
                    mover: Mover {
                        position: floor,
                        velocity,
                        age: 0,
                    },
                    group,
                    roll: 0,
                    key,
                });
            }
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x176,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
        }
        // The focus offset of dome age a reaches the view on tick a + 1.
        if age == IMPACT_AGE + 1 {
            operations.push(dome_shake());
        }
        if age == REVEAL_AGE {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(())
    }

    /// Draws and moves the puffs, the emitters and the missiles.
    fn launch(&mut self, operations: &mut Vec<EffectOperation>) {
        for emitter in &mut self.emitters {
            emitter.position += emitter.velocity;
            emitter.velocity.y += 10;
            self.puffs.push(Puff {
                mover: Mover {
                    position: emitter.position,
                    velocity: IVec3::ZERO,
                    age: 0,
                },
                trail: false,
                key: None,
            });
            emitter.age += 1;
        }
        self.emitters.retain(|emitter| emitter.age < EMITTER_TICKS);
        for puff in &mut self.puffs {
            let (bank, scale) = if puff.trail {
                (TRAIL_PUFF, 0x1800)
            } else {
                (PUFF, 0x2000)
            };
            let draw = sprite(
                bank.asset,
                bank.palette,
                puff.mover.age as usize,
                puff.mover.position,
                0.0,
                scale,
                0,
                gray(128),
            );
            operations.push(match puff.key {
                Some(key) => continued(draw, key),
                None => draw,
            });
            puff.mover.position += puff.mover.velocity;
            puff.mover.age += 1;
        }
        self.puffs.retain(|puff| puff.mover.age < PUFF_TICKS);
        for missile in &mut self.missiles {
            let point = missile.mover.position;
            let age = missile.mover.age;
            let rotation = euler_yxz(IVec3::new(0, missile.facing, 0))
                * euler_xyz(IVec3::new(-0x400, -0x400, 0));
            operations.push(continued(
                clip(
                    MISSILE,
                    point,
                    Some(rotation),
                    Vec3::splat(4096.0),
                    color::control_mix(0),
                ),
                missile.key,
            ));
            operations.push(continued(
                sprite(
                    EXHAUST.asset,
                    EXHAUST.palette,
                    (age % 3) as usize,
                    point,
                    0.0,
                    0x2000,
                    0,
                    gray(128),
                ),
                missile.key.wrapping_add(1),
            ));
            let spacing = if age % 2 == 0 { 80 } else { 160 };
            let step = IVec3::new(
                (-TRIG.sin(Angle(missile.facing))).mul(spacing),
                0,
                (-TRIG.cos(Angle(missile.facing))).mul(spacing),
            );
            for index in 0..12 {
                operations.push(continued(
                    sprite(
                        CONTRAIL.asset,
                        CONTRAIL.palette,
                        index >> 1,
                        point + step * index as i32,
                        0.0,
                        0x2000,
                        0,
                        gray(128),
                    ),
                    missile.key.wrapping_add(2 + index as u16),
                ));
            }
            missile.mover.position += missile.mover.velocity;
            missile.mover.age += 1;
        }
        self.missiles
            .retain(|missile| missile.mover.age < MISSILE_TICKS);
    }

    /// Draws and moves the fragments, the domes, the rings and the smokes.
    fn impact(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        for fragment in &mut self.fragments {
            let age = fragment.mover.age;
            let color = if age < 22 {
                gray(128)
            } else {
                gray(16 * (30 - age))
            };
            operations.push(continued(
                sprite(
                    FRAGMENT.asset,
                    FRAGMENT.palette,
                    fragment.group,
                    fragment.mover.position,
                    0.0,
                    0x2000,
                    fragment.roll,
                    color,
                ),
                fragment.key,
            ));
            fragment.mover.position += fragment.mover.velocity;
            // Native Y points down: a fragment below the floor returns to it and reverses.
            if fragment.mover.position.y > 0 {
                fragment.mover.position.y = 0;
                fragment.mover.velocity.y = -fragment.mover.velocity.y;
            }
            fragment.mover.velocity.y += 20;
            fragment.roll += 0x200;
            fragment.mover.age += 1;
        }
        self.fragments
            .retain(|fragment| fragment.mover.age < DOME_TICKS);
        // The smokes update before the domes, so a smoke born this tick draws from the next tick.
        for (point, age) in &mut self.smokes {
            operations.push(sprite(
                SMOKE.asset,
                SMOKE.palette,
                *age as usize,
                *point,
                0.0,
                0x1800,
                0,
                gray(64 - 4 * *age),
            ));
            *age += 1;
        }
        self.smokes.retain(|(_, age)| *age < SMOKE_TICKS);
        for dome in &mut self.domes {
            let rotation = Some(euler_xyz(IVec3::new(0, 32 * dome.age, 0)));
            let scale = Vec3::splat((0x1000 + 400 * dome.age) as f32);
            let control = color::keep(color::modulation(16 * dome.control));
            let glow = color::control_mix(0x1000 - 0x200 * dome.control);
            for (key, mesh, mix) in [
                (dome.key, DOME, control),
                (dome.key.wrapping_add(1), DOME_BURST, control),
                (dome.key.wrapping_add(2), DOME_GLOW, glow),
            ] {
                operations.push(continued(clip(mesh, dome.point, rotation, scale, mix), key));
            }
            if dome.age < 22 {
                let radius = 80 * dome.age;
                for _ in 0..4 {
                    let angle = context.random.random_range(0..0x1000);
                    let point = IVec3::new(
                        dome.point.x + (TRIG.cos(Angle(angle)).mul(radius)),
                        -150,
                        dome.point.z + (TRIG.sin(Angle(angle)).mul(radius)),
                    );
                    self.smokes.push((point, 0));
                }
            }
            if dome.age > 22 {
                dome.control -= 1;
            }
            dome.age += 1;
        }
        self.domes.retain(|dome| dome.age < DOME_TICKS);
        for (point, age, key) in &mut self.rings {
            operations.push(continued(
                clip(
                    RING,
                    *point,
                    Some(Quat::IDENTITY),
                    Vec3::splat((1500 * *age) as f32),
                    color::control_mix(0x100 * *age),
                ),
                *key,
            ));
            *age += 1;
        }
        self.rings.retain(|(_, age, _)| *age < RING_TICKS);
    }

    /// Reports whether every child that holds the action has finished.
    fn idle(&self) -> bool {
        self.puffs.is_empty()
            && self.emitters.is_empty()
            && self.missiles.is_empty()
            && self.fragments.is_empty()
            && self.domes.is_empty()
            && self.rings.is_empty()
    }
}

impl EffectBehavior for Naparm {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(capture_world());
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age < BRANCH_TICKS {
                self.branch(context, recipient, age, &mut operations)?;
            }
        }
        self.launch(&mut operations);
        self.impact(context, &mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = context.recipients_done(&SPACING, BRANCH_TICKS)? && self.idle();
        // The smokes run in the original's actor callback pool, so the root
        // releases the action while only smokes remain.
        Ok(if done && self.smokes.is_empty() {
            Flow::Return
        } else if done {
            Flow::Release
        } else {
            Flow::Running
        })
    }
}
