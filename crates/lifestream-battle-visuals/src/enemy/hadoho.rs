//! Defines HADOHO, a cannon blast from the acting enemy that rolls an energy ball toward the recipients.
//!
//! Dragon Cannon plays [`HADOHO`](crate::enemy::hadoho::HADOHO) (enemy effect `0x45`). [`Hadoho`]
//! is a mask-wide owner. It saves the acting enemy's attachment selector 8 point `S`, the truncated
//! mean `C` of the recipients' attachment selector 0 points, the direction basis `O` of `C - S` and
//! the step `v = (normalize(C - S) * 600) >> 12` in native units.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Mixes the arena to black over 16 ticks; starts the source flash and the source `KOU`; plays sound `0x174` at the acting enemy. |
//! | 20 | Starts the `HADO` beam and the moving ball at `S`, and the orange screen overlay; plays sound `0x176` at the acting enemy. |
//! | 21..=74 | Moves the camera focus by native Y -16 after odd ages and +16 after even ages. |
//! | 37..=43 | Starts a `BAKU1` burst at each recipient's attachment selector 0 point per tick. |
//! | 40 | Reveals every result and plays sound `0xfa` without pan. |
//! | 54 | Returns the arena colors over 16 ticks. |
//! | 75 | Returns. |
//!
//! # Children
//!
//! Meshes at `S` and at the ball turn by `O * E(-0x400, 0, 0)` (Euler: Z,
//! then X, then Y turns). Children draw on their birth tick, then update.
//!
//! | Child | Behavior |
//! | --- | --- |
//! | Source flash | Twenty ticks of `SENKOU1` at `S`, uniform Q12 scale `1500 * age`, inverse control `age << 8`. |
//! | Source `KOU` | Two ticks at `S`, group `age`, Q12 scale `0x1000 + 128 * ((sin(51 * age) * 128) >> 12)`, raw gray 128. |
//! | Beam | Twenty ticks of `HADO` and `SOTO` at `S`, Q12 scale `(0x4000 - 300 * age, 900 * age, 0x4000 - 300 * age)`, inverse control `0x1000 - 256 * H`. |
//! | Ball | Twenty ticks of `TAMA1`, `TAMA2` and `MOTO` at Q12 scale `0x3000` with control `16 * K`, then `KOU` group `age % 2` at Q12 scale `0x4000` with raw gray `(20 * K) & 0xff`. Then it moves by `v`. On even ages it starts a ring at its new point; when its new native Y is negative it starts a fragment at its X/Z on the ground, and on ages divisible by 3 also a rock. |
//! | Ring | Twenty ticks of `SOTO`, drawn on ages 3..=19 at uniform Q12 scale `0x4000 - 400 * age` with inverse control `200 * age`. |
//! | Fragment | Twenty ticks of a random `HAHEN1` group at Q12 scale `0x2000`, camera-facing, rolling `0x200` per tick. Velocity `(cos t * 120 >> 12, -(r % 300) - 50, sin t * 120 >> 12)`; after each draw it moves, reflects a positive native Y to zero with a negated Y velocity and gains Y velocity 20. Raw gray 128 through age 12, then `16 * (20 - age)`. |
//! | Rock | Twenty ticks of a random `ISI1..4` at the ball's X/Z plus `r % 4000 - 2000` per axis on the ground, turned by Euler `(0, 0, q)` at Q12 scale `0x1400` with control `128 - 6 * age`; it rises by native 200 and `q` grows by `0x100` after each draw. |
//! | Burst | `BAKU1` groups 0..=15 at Q12 scale `0x4000`, raw gray 128, drawing from the next tick; it moves by `R(e) * (0, 80, 0)` per tick for Euler `e = (r & 0xfff, 0, r & 0xfff)`. |
//! | Overlay | Fifty ticks of an additive screen color `(I, I >> 1, 0)`; `I` rises by 15 after draws 0..=15 and falls by 15 after draws 35..=49. |
//!
//! `H` and `K` start at 8 and fall by 1 after the beam's and the ball's
//! draws on ages 13..=19. Mesh controls follow [`color::modulation`] and
//! [`color::inverse_level`]; sprite grays follow [`color::modulation`].
//!
//! Every battle frame starts with a black packed tint, and no worker of
//! this effect sets another one, so meshes that keep the current tint draw
//! with black. A black tint leaves the control factor as the only color
//! change.
//!
//! # Differences
//!
//! - The original starts the fragment and rock rolls from unwritten words;
//!   Lifestream starts them at random angles (uninitialized values).
//! - The original keeps the overlay intensity at 15 after the cast and shares
//!   `H` and `K` with an overlapping cast; each cast here owns them (shared
//!   state between casts).
//! - Children update in callback slot order. Lifestream updates them in
//!   creation order and starts primary children on their birth tick (slot
//!   order).

use super::frames::{continued, world_frame, MeshDraw, SpriteDraw, WORLD};
use crate::native::{native, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraLift, CameraRecipe, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const REVEAL_SOUND: u16 = 0xfa;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the HADOHO meshes, sprite banks, overlay quad and dispatch entry.
///
/// Mesh descriptors have flags `0x00b1` (additive) and multiplier 25. Sprite
/// descriptors have flags `0x2a39` (additive). Packed palettes select rows
/// `(palette >> 6) - 480`: `0x7808` row 0 (`KOU`), `0x78c8` row 3 (`HAHEN1`)
/// and `0x7988` row 6 (`BAKU1`).
pub(crate) static HADOHO: EffectScript = EffectScript {
    name: "hadoho",
    assets: &[
        mesh(HADO.0, "ff7/data/battle/special/hadoho/hado.rsd"),
        mesh(TAMA[0].0, "ff7/data/battle/special/hadoho/tama1.rsd"),
        mesh(TAMA[1].0, "ff7/data/battle/special/hadoho/tama2.rsd"),
        mesh(TAMA[2].0, "ff7/data/battle/special/hadoho/moto.rsd"),
        mesh(SOTO.0, "ff7/data/battle/special/hadoho/soto.rsd"),
        mesh(SENKOU.0, "ff7/data/battle/special/hadoho/senkou1.rsd"),
        mesh(ISI[0].0, "ff7/data/battle/special/hadoho/isi1.rsd"),
        mesh(ISI[1].0, "ff7/data/battle/special/hadoho/isi2.rsd"),
        mesh(ISI[2].0, "ff7/data/battle/special/hadoho/isi3.rsd"),
        mesh(ISI[3].0, "ff7/data/battle/special/hadoho/isi4.rsd"),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        sprite(KOU.0, "ff7/data/battle/special/hadoho/kou.s", ENERGY00, 2),
        sprite(
            HAHEN.0,
            "ff7/data/battle/special/hadoho/hahen1.s",
            ENERGY00,
            7,
        ),
        sprite(
            BAKU.0,
            "ff7/data/battle/special/hadoho/baku1.s",
            ENERGY02,
            16,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `ENERGY00` texture page.
const ENERGY00: &str = "ff7/data/battle/special/hadoho/energy00.tex";
/// Defines the `ENERGY02` texture page.
const ENERGY02: &str = "ff7/data/battle/special/hadoho/energy02.tex";

/// Declares an additive mesh.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank with its group count and its row in [`PALETTES`].
const fn sprite(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset],
        ..SpriteSource::new(
            asset,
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

/// Identifies the `HADO` mesh.
const HADO: MeshAssetId = MeshAssetId(0);
/// Identifies the `TAMA1`, `TAMA2` and `MOTO` meshes.
const TAMA: [MeshAssetId; 3] = [MeshAssetId(1), MeshAssetId(2), MeshAssetId(3)];
/// Identifies the `SOTO` mesh.
const SOTO: MeshAssetId = MeshAssetId(4);
/// Identifies the `SENKOU1` mesh.
const SENKOU: MeshAssetId = MeshAssetId(5);
/// Identifies the `ISI1..4` meshes.
const ISI: [MeshAssetId; 4] = [
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
];
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(10);
/// Identifies the `KOU` bank.
const KOU: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HAHEN1` bank.
const HAHEN: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `BAKU1` bank.
const BAKU: SpriteAssetId = SpriteAssetId(2);

/// Lists the palette row of each sprite bank, indexed by bank identity.
const PALETTES: [u8; 3] = [0, 3, 6];

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 40;
/// Defines the age that starts the arena fade's return.
const LIGHTEN_AGE: u32 = 54;
/// Defines the arena fade's rise and fall duration in battle frames.
const FADE_TICKS: u32 = 16;
/// Defines the age on which the owner retires.
const OWNER_TICKS: u32 = 75;
/// Defines the draws of most children.
const CHILD_TICKS: i32 = 20;

/// Continuity keys of the `HADO` and `SOTO` beam meshes.
const BEAM_KEY: u16 = 0;
/// Continuity keys of the `TAMA` ball meshes and the ball `KOU` after them.
const BALL_KEY: u16 = 2;
/// Continuity keys of the rings, plus the ball age at their start.
const RING_KEY: u16 = 0x100;
/// Continuity keys of the fragments, plus the ball age at their start.
const FRAGMENT_KEY: u16 = 0x200;
/// Continuity keys of the rocks, plus the ball age at their start.
const ROCK_KEY: u16 = 0x300;
/// Defines the overlay lifetime in battle frames.
const OVERLAY_TICKS: i32 = 50;

/// Plays the HADOHO owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Hadoho {
    /// Native source point `S`.
    source: IVec3,
    /// Bevy rotation of `O * E(-0x400, 0, 0)`.
    rotation: Quat,
    /// Native ball step `v`.
    step: IVec3,
    /// Source flash age.
    flash: Option<i32>,
    /// Source `KOU` age.
    glow: Option<i32>,
    /// Beam age.
    beam: Option<i32>,
    /// Beam intensity `H`.
    beam_intensity: i32,
    /// Ball point and age.
    ball: Option<(IVec3, i32)>,
    /// Ball intensity `K`.
    ball_intensity: i32,
    /// Live rings: point, age and continuity key.
    rings: Vec<(IVec3, i32, u16)>,
    /// Live fragments.
    fragments: Vec<Fragment>,
    /// Live rocks.
    rocks: Vec<Rock>,
    /// Bursts that start on the next tick.
    bursts: Vec<EffectOperation>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Hadoho = Hadoho {
    source: IVec3::ZERO,
    rotation: Quat::IDENTITY,
    step: IVec3::ZERO,
    flash: None,
    glow: None,
    beam: None,
    beam_intensity: 8,
    ball: None,
    ball_intensity: 8,
    rings: Vec::new(),
    fragments: Vec::new(),
    rocks: Vec::new(),
    bursts: Vec::new(),
};

/// Stores a fragment.
#[derive(Clone)]
struct Fragment {
    /// Native point.
    point: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// `HAHEN1` group.
    group: usize,
    /// Roll in native angle units.
    roll: i32,
    /// Fragment age.
    age: i32,
    /// Continuity key of the fragment sprite.
    key: u16,
}

/// Stores a rock.
#[derive(Clone)]
struct Rock {
    /// Native point.
    point: IVec3,
    /// `ISI` mesh.
    mesh: MeshAssetId,
    /// Roll `q` in native angle units.
    roll: i32,
    /// Rock age.
    age: i32,
    /// Continuity key of the rock mesh.
    key: u16,
}

/// Builds the overlay: additive screen color `(I, I >> 1, 0) / 255`.
fn overlay() -> EffectOperation {
    let mut intensity = 0_i32;
    let samples: Vec<MeshSample> = (0..OVERLAY_TICKS)
        .map(|age| {
            let shown = intensity;
            if age < 16 {
                intensity += 15;
            }
            if age >= 35 {
                intensity -= 15;
            }
            MeshSample {
                display_mix: Vec4::new(color::flat(shown), color::flat(shown >> 1), 0.0, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a `BAKU1` burst at a native point that moves by a native velocity per tick.
///
/// The original runs it in the actor callback pool, so it does not hold the action.
fn burst(point: IVec3, velocity: IVec3) -> EffectOperation {
    let path: Vec<Vec3> = (0..16)
        .map(|age| world(point + velocity * age) - world(point))
        .collect();
    EffectOperation::detached(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(BAKU),
            palettes: SpriteChoice::Fixed(PALETTES[BAKU.0]),
            playback: SpritePlayback::Bank,
            // Native Q12 scale 0x4000 is 4.0.
            scale: SpriteScale::uniform(4.0),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    }))
}

impl Hadoho {
    /// Draws the source flash, the source `KOU` and the beam.
    fn draw_source(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        if let Some(age) = self.flash {
            operations.push(
                MeshDraw {
                    mesh: SENKOU,
                    point: self.source,
                    rotation: self.rotation,
                    scale: Vec3::splat(Q12(1500 * age).to_f32()),
                    factor: color::inverse_level(age << 8),
                }
                .operation(),
            );
            self.flash = (age < CHILD_TICKS - 1).then_some(age + 1);
        }
        if let Some(age) = self.glow {
            let scale = 0x1000 + 128 * TRIG.sin(Angle(51 * age)).mul(128);
            operations.push(
                SpriteDraw::facing(
                    KOU,
                    PALETTES[KOU.0],
                    age as usize,
                    self.source,
                    Q12(scale).to_f32(),
                    color::modulation(128),
                )
                .operation(),
            );
            self.glow = (age < 1).then_some(age + 1);
        }
        if let Some(age) = self.beam {
            let width = Q12(0x4000 - 300 * age).to_f32();
            let scale = Vec3::new(width, Q12(900 * age).to_f32(), width);
            let factor = color::inverse_level(0x1000 - 256 * self.beam_intensity);
            for (key, mesh) in [(BEAM_KEY, HADO), (BEAM_KEY + 1, SOTO)] {
                operations.push(continued(
                    MeshDraw {
                        mesh,
                        point: self.source,
                        rotation: self.rotation,
                        scale,
                        factor,
                    }
                    .operation(),
                    key,
                ));
            }
            if age > 12 {
                self.beam_intensity -= 1;
            }
            self.beam = (age < CHILD_TICKS - 1).then_some(age + 1);
        }
        operations
    }

    /// Draws and moves the ball and starts its children.
    fn draw_ball(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let Some((point, age)) = self.ball else {
            return operations;
        };
        for (key, mesh) in (BALL_KEY..).zip(TAMA) {
            operations.push(continued(
                MeshDraw {
                    mesh,
                    point,
                    rotation: self.rotation,
                    // Native Q12 scale 0x3000 is 3.0.
                    scale: Vec3::splat(3.0),
                    factor: color::modulation(self.ball_intensity << 4),
                }
                .operation(),
                key,
            ));
        }
        operations.push(continued(
            SpriteDraw::facing(
                KOU,
                PALETTES[KOU.0],
                (age % 2) as usize,
                point,
                4.0,
                color::modulation(20 * self.ball_intensity),
            )
            .operation(),
            BALL_KEY + TAMA.len() as u16,
        ));
        // The ball starts at most one ring, fragment and rock per age.
        let birth = age as u16;
        let point = wrap(point + self.step);
        if age % 2 == 0 {
            self.rings.push((point, 0, RING_KEY + birth));
        }
        if point.y < 0 {
            let turn = context.random.random_range(0..0x1000);
            let velocity = IVec3::new(
                TRIG.cos(Angle(turn)).mul(120),
                -context.random.random_range(0..300) - 50,
                TRIG.sin(Angle(turn)).mul(120),
            );
            let group = context.random.random_range(0..7);
            let roll = context.random.random_range(0..0x1000);
            self.fragments.push(Fragment {
                point: point.with_y(0),
                velocity,
                group,
                roll,
                age: 0,
                key: FRAGMENT_KEY + birth,
            });
            if age % 3 == 0 {
                let rock = IVec3::new(
                    point.x - 2000 + context.random.random_range(0..4000),
                    0,
                    point.z - 2000 + context.random.random_range(0..4000),
                );
                let mesh = ISI
                    .get(context.random.random_range(0..4))
                    .cloned()
                    .unwrap_or(MeshAssetId(6));
                let roll = context.random.random_range(0..0x1000);
                self.rocks.push(Rock {
                    point: rock,
                    mesh,
                    roll,
                    age: 0,
                    key: ROCK_KEY + birth,
                });
            }
        }
        if age > 12 {
            self.ball_intensity -= 1;
        }
        self.ball = (age < CHILD_TICKS - 1).then_some((point, age + 1));
        operations
    }

    /// Draws and updates the rings, fragments and rocks.
    fn draw_debris(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for (point, age, key) in &mut self.rings {
            if *age >= 3 {
                operations.push(continued(
                    MeshDraw {
                        mesh: SOTO,
                        point: *point,
                        rotation: self.rotation,
                        scale: Vec3::splat(Q12(0x4000 - 400 * *age).to_f32()),
                        factor: color::inverse_level(200 * *age),
                    }
                    .operation(),
                    *key,
                ));
            }
            *age += 1;
        }
        self.rings.retain(|(_, age, _)| *age < CHILD_TICKS);
        for fragment in &mut self.fragments {
            let raw = if fragment.age <= 12 {
                128
            } else {
                16 * (CHILD_TICKS - fragment.age)
            };
            operations.push(continued(
                SpriteDraw {
                    // Native view Y reverses, so a native roll turns negative camera-local Z.
                    roll: -Angle(fragment.roll).radians(),
                    ..SpriteDraw::facing(
                        HAHEN,
                        PALETTES[HAHEN.0],
                        fragment.group,
                        fragment.point,
                        2.0,
                        color::modulation(raw),
                    )
                }
                .operation(),
                fragment.key,
            ));
            fragment.point = wrap(fragment.point + fragment.velocity);
            if fragment.point.y > 0 {
                fragment.point.y = 0;
                fragment.velocity.y = -fragment.velocity.y;
            }
            fragment.velocity.y += 20;
            fragment.roll += 0x200;
            fragment.age += 1;
        }
        self.fragments.retain(|fragment| fragment.age < CHILD_TICKS);
        for rock in &mut self.rocks {
            operations.push(continued(
                MeshDraw {
                    mesh: rock.mesh,
                    point: rock.point,
                    rotation: euler_yxz(IVec3::new(0, 0, rock.roll)),
                    // Native Q12 scale 0x1400 is 1.25.
                    scale: Vec3::splat(1.25),
                    factor: color::modulation(128 - 6 * rock.age),
                }
                .operation(),
                rock.key,
            ));
            rock.point.y -= 200;
            rock.roll += 0x100;
            rock.age += 1;
        }
        self.rocks.retain(|rock| rock.age < CHILD_TICKS);
        operations
    }

    /// Reports whether every child ended.
    fn idle(&self) -> bool {
        self.flash.is_none()
            && self.glow.is_none()
            && self.beam.is_none()
            && self.ball.is_none()
            && self.rings.is_empty()
            && self.fragments.is_empty()
            && self.rocks.is_empty()
            && self.bursts.is_empty()
    }
}

impl EffectBehavior for Hadoho {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // Bursts are actor-pool children of the previous tick.
        let mut operations: Vec<EffectOperation> = self.bursts.drain(..).collect();
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .context("hadoho requires the acting actor's attachment selector 8")?;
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
                .context("hadoho requires each recipient's attachment selector 0")?;
            let count = points.len().max(1) as i32;
            let center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
            // The original stores the difference in signed words.
            let difference = wrap(center - source);
            let basis = direction_basis(difference.as_vec3()).unwrap_or(Mat3::ZERO);
            let unit = difference.as_vec3().normalize_or_zero() * 4096.0;
            self.source = source;
            self.rotation = from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0));
            self.step = Q12Vec3(unit.trunc().as_ivec3()).scale(600);
            self.flash = Some(0);
            self.glow = Some(0);
            operations.push(world_frame());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x174,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            // Stage fade 0x1000 over 16 ticks, held until the request at age 54
            // returns it over 16 ticks.
            let samples = (0..LIGHTEN_AGE + 1 + FADE_TICKS)
                .map(|tick| {
                    let rise = (tick + 1).min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = 1.0 - tick.saturating_sub(LIGHTEN_AGE) as f32 / FADE_TICKS as f32;
                    rise.min(fall)
                })
                .collect();
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == 20 {
            self.beam = Some(0);
            self.ball = Some((self.source, 0));
            operations.push(overlay());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x176,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        if age == 21 {
            // The focus shakes on ages 21..=74: native Y -16 after odd ages (Bevy
            // +0.16), back after even ages.
            operations.push(EffectOperation::Camera(CameraRecipe::lift(
                (21..OWNER_TICKS).map(|age| if age % 2 == 1 { 0.16 } else { 0.0 }),
                CameraLift::Focus,
            )));
        }
        if (37..=43).contains(&age) {
            for point in context.recipient_points.clone() {
                let Some(point) = point
                    .as_ref()
                    .and_then(|point| point.attachments.first().cloned().flatten())
                else {
                    continue;
                };
                let angles = IVec3::new(
                    context.random.random_range(0..0x1000),
                    0,
                    context.random.random_range(0..0x1000),
                );
                // Native (0, 80, 0) converts to Bevy (0, -80, 0) and back.
                let turned = euler_yxz(angles) * Vec3::new(0.0, -80.0, 0.0);
                let velocity = Vec3::new(turned.x, -turned.y, -turned.z).trunc().as_ivec3();
                self.bursts.push(burst(native(point), velocity));
            }
        }
        if age == REVEAL_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::center(REVEAL_SOUND)));
        }
        operations.extend(self.draw_source());
        operations.extend(self.draw_ball(context));
        operations.extend(self.draw_debris());
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age + 1 >= OWNER_TICKS && self.idle()))
    }
}
