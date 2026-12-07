//! Defines PINK, a pink breath of bubbles from the acting enemy that bursts into hearts at the recipients.
//!
//! Abnormal Breath plays [`PINK`](crate::enemy::pink::PINK) (enemy effect `0x70`). [`Pink`] is a
//! mask-wide owner. It saves the acting enemy's attachment selector 8 point
//! `S` and the target-mask center `C`, the heading `h = atan2(C.x - S.x,
//! C.z - S.z)` and the horizontal step `v = (trunc((C.x - S.x) / 20), 0,
//! trunc((C.z - S.z) / 20))`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x11f` at the acting enemy; starts the bubble emitter and the `SUNA2` mesh at `S`. |
//! | 0..=109 | Draws the additive screen color `(P, 0, P)`; `P` rises by 4 after draws 0..=15 and falls by 4 after draws 95..=109. |
//! | 48 | Starts a `HIKARI` mesh at each recipient's attachment selector 0 point and plays sound `0x19b` without pan. |
//! | 80 | Reveals every result. |
//! | 110 | Returns. |
//!
//! # Bubbles
//!
//! On emitter ages 1..=24 the emitter starts four bubbles with a random
//! radius `r` in `0..=799` and angle `t` in `0..=0xfff`. A bubble draws first
//! on the next tick, at age `a = 1`, and last at age 24. Its angle falls by
//! `0x80` per tick, so it draws with `q = t - 0x80 * a`. With the emitter's
//! expansion `e = 10 * n` on emitter age `n`, it draws `MARU` at
//! `S + v * a + Ry(h) * (x, y, 0)` for
//! `x = (trunc(cos(q) * r * a / 20) * (e + 256)) >> 20` and
//! `y = (trunc(sin(q) * r * a / 20) * (e + 256)) >> 20` (32-bit products that
//! wrap, narrowed to signed words), at Q12 scale
//! `0x800 + 64 * a` with raw gray 128 through age 17 and
//! `128 - 16 * (a - 17)` after.
//!
//! # Meshes
//!
//! | Mesh | Behavior |
//! | --- | --- |
//! | `SUNA2` | Forty-five ticks at `S`, turned by native Euler `(-0x80 * age, h - 0x400, 0x400)` (Z, then X, then Y turns), Q12 scale `(w, i16(trunc(d * 5376 / 2800)), w)` with `w = ((10 * age + 256) * 0x1a00) >> 8` and the horizontal distance `d` of `C - S`. Control `16 * J`; `J` starts at 0, rises by 1 after draws 0..=7 and falls by 1 after draws 38..=44. |
//! | `HIKARI` | Forty ticks at the recipient point, turned by native Euler `(-0x400, 0, 0)`, uniform Q12 scale `0x800 + 240 * age`, inverse control `100 * age`. After draws 0..=19 it starts a `TAMA` (Q12 scale `0x800`) or `HEART` (Q12 scale `0x1000`) particle. |
//!
//! A particle starts at the recipient's X/Z with native Y `-(r % 100)` and
//! velocity `(sin t * 60 >> 12, -150 - r % 50, cos t * 60 >> 12)`. It draws
//! from the next tick for 30 ticks, camera-facing, with raw gray 128 through
//! age 22 and `128 - 16 * (age - 22)` after; after each draw it moves and
//! gains Y velocity 10.
//!
//! Mesh controls follow [`color::modulation`] and [`color::inverse_level`];
//! sprite grays follow [`color::modulation`].
//!
//! Every battle frame starts with a black packed tint, and no worker of
//! this effect sets another one, so meshes that keep the current tint draw
//! with black. A black tint leaves the control factor as the only color
//! change.
//!
//! # Differences
//!
//! - The particle pools hold 200 and 150 records; Lifestream has no such
//!   limit (capacity).
//! - Children update in callback slot order. Lifestream updates them in
//!   creation order (slot order).

use super::frames::{continued, world_frame, MeshDraw, SpriteDraw};
use crate::native::{native, word, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, PointSelection, ScreenOrigin, SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

const LIGHT_SOUND: u16 = 0x19b;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the PINK meshes, sprite banks, overlay quad and dispatch entry.
///
/// Mesh descriptors have flags `0x00b1` (additive) and multiplier 25. Sprite
/// descriptors have flags `0x2a39` (additive). Packed palettes select rows
/// `(palette >> 6) - 480`: `0x7908` row 4 (`MARU`) and `0x78c8` row 3
/// (`HEART`) of `PINK00`; `TAMA` has a single row.
pub(crate) static PINK: EffectScript = EffectScript {
    name: "pink",
    assets: &[
        mesh(SUNA.0, "ff7/data/battle/special/pink/suna2.rsd"),
        mesh(HIKARI.0, "ff7/data/battle/special/pink/hikari.rsd"),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        sprite(MARU.0, "ff7/data/battle/special/pink/maru.s", PINK00),
        sprite(
            TAMA.0,
            "ff7/data/battle/special/pink/tama.s",
            "ff7/data/battle/special/pink/tama.tex",
        ),
        sprite(HEART.0, "ff7/data/battle/special/pink/heart.s", PINK00),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `PINK00` texture page.
const PINK00: &str = "ff7/data/battle/pink00.tex";

/// Declares an additive mesh.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a single-group sprite bank with its row in [`PALETTES`].
const fn sprite(asset: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset],
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )
    })
}

/// Identifies the `SUNA2` mesh.
const SUNA: MeshAssetId = MeshAssetId(0);
/// Identifies the `HIKARI` mesh.
const HIKARI: MeshAssetId = MeshAssetId(1);
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(2);
/// Identifies the `MARU` bank.
const MARU: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `TAMA` bank.
const TAMA: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HEART` bank.
const HEART: SpriteAssetId = SpriteAssetId(2);

/// Lists the palette row of each sprite bank, indexed by bank identity.
const PALETTES: [u8; 3] = [4, 0, 3];

/// Defines the owner's lifetime in battle frames.
const OWNER_TICKS: u32 = 110;
/// Defines the age that starts the `HIKARI` meshes.
const HIKARI_AGE: u32 = 48;
/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 80;

/// Plays the PINK owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 8,
/// each recipient's attachment selector 0 and the target-mask center as the
/// invocation placement.
#[derive(Clone)]
struct Pink {
    /// Native source point `S`.
    source: IVec3,
    /// Native heading `h`.
    heading: i32,
    /// Native horizontal step `v`.
    step: IVec3,
    /// Native Y scale word of `SUNA2`.
    length: i32,
    /// Emitter age, while the emitter lives.
    emitter: Option<i32>,
    /// Live bubbles: radius, birth angle, age and continuity key.
    bubbles: Vec<(i32, i32, i32, u16)>,
    /// `SUNA2` age, while it lives.
    suna: Option<i32>,
    /// `SUNA2` intensity `J`.
    intensity: i32,
    /// Live `HIKARI` meshes: native point and age.
    lights: Vec<(IVec3, i32)>,
    /// Live particles.
    particles: Vec<Particle>,
    /// Continuity key of the next started bubble or particle.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Pink = Pink {
    source: IVec3::ZERO,
    heading: 0,
    step: IVec3::ZERO,
    length: 0,
    emitter: None,
    bubbles: Vec::new(),
    suna: None,
    intensity: 0,
    lights: Vec::new(),
    particles: Vec::new(),
    keys: CHILD_KEY,
};

/// Continuity key of the `SUNA2` mesh.
const SUNA_KEY: u16 = 0;
/// Continuity keys of the `HIKARI` meshes, one per recipient.
const LIGHT_KEY: u16 = 1;
/// First continuity key of the bubbles and particles, above every light key.
const CHILD_KEY: u16 = 16;

/// Stores a `TAMA` or `HEART` particle.
#[derive(Clone)]
struct Particle {
    bank: SpriteAssetId,
    /// Native point.
    point: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Particle age; negative before the first draw.
    age: i32,
    /// Continuity key of the particle sprite.
    key: u16,
}

/// Builds the overlay: additive screen color `(P, 0, P) / 255`.
fn overlay() -> EffectOperation {
    let mut intensity = 0_i32;
    let samples: Vec<MeshSample> = (0..OWNER_TICKS)
        .map(|age| {
            let shown = color::flat(intensity & 0xff);
            if age < 16 {
                intensity += 4;
            }
            if age > 94 {
                intensity -= 4;
            }
            MeshSample {
                display_mix: Vec4::new(shown, 0.0, shown, 1.0),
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

impl Pink {
    /// Draws the bubbles, then ages them and starts the emitter's births.
    fn draw_bubbles(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let Some(emitter) = self.emitter else {
            return operations;
        };
        let expansion = 10 * emitter;
        let (sin, cos) = (TRIG.sin(Angle(self.heading)), TRIG.cos(Angle(self.heading)));
        for (radius, angle, age, key) in &self.bubbles {
            let q = angle - 0x80 * age;
            // Products wrap in signed 32-bit integers and the results narrow to
            // signed words, as in the original; large radii and ages wrap.
            let radial = |unit: i32| {
                let product = unit.wrapping_mul(*radius).wrapping_mul(*age) / 20;
                word(product.wrapping_mul(expansion + 256) >> 20)
            };
            let (x, y) = (radial(TRIG.cos(Angle(q)).0), radial(TRIG.sin(Angle(q)).0));
            // Native Y rotation: x' = (c * x + s * z) >> 12, z' = (c * z - s * x) >> 12.
            let local = IVec3::new(cos.mul(x), y, (-sin).mul(x));
            let point = wrap(self.source + self.step * *age + local);
            let raw = if *age <= 17 {
                128
            } else {
                128 - 16 * (age - 17)
            };
            operations.push(continued(
                SpriteDraw::facing(
                    MARU,
                    PALETTES[MARU.0],
                    0,
                    point,
                    Q12(0x800 + 64 * age).to_f32(),
                    color::modulation(raw),
                )
                .operation(),
                *key,
            ));
        }
        if (1..=24).contains(&emitter) {
            for _ in 0..4 {
                let radius = context.random.random_range(0..800);
                let angle = context.random.random_range(0..0x1000);
                self.bubbles.push((radius, angle, 0, self.keys));
                self.keys = self.keys.wrapping_add(1);
            }
        }
        for bubble in &mut self.bubbles {
            bubble.2 += 1;
        }
        self.bubbles.retain(|(_, _, age, _)| *age < 25);
        self.emitter = (emitter <= 25 || !self.bubbles.is_empty()).then_some(emitter + 1);
        operations
    }

    /// Draws the `SUNA2` mesh.
    fn draw_suna(&mut self) -> Vec<EffectOperation> {
        let Some(age) = self.suna else {
            return Vec::new();
        };
        let width = Q12(((10 * age + 256) * 0x1a00) >> 8).to_f32();
        let operation = continued(
            MeshDraw {
                mesh: SUNA,
                point: self.source,
                rotation: euler_yxz(IVec3::new(-0x80 * age, self.heading - 0x400, 0x400)),
                scale: Vec3::new(width, Q12(self.length).to_f32(), width),
                factor: color::modulation(self.intensity << 4),
            }
            .operation(),
            SUNA_KEY,
        );
        if age < 8 {
            self.intensity += 1;
        }
        if age > 37 {
            self.intensity -= 1;
        }
        self.suna = (age < 44).then_some(age + 1);
        vec![operation]
    }

    /// Draws the particles, then the `HIKARI` meshes and their births.
    fn draw_lights(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for particle in &mut self.particles {
            if particle.age < 0 {
                particle.age = 0;
                continue;
            }
            let raw = if particle.age <= 22 {
                128
            } else {
                128 - 16 * (particle.age - 22)
            };
            let scale = if particle.bank == TAMA { 0.5 } else { 1.0 };
            operations.push(continued(
                SpriteDraw::facing(
                    particle.bank,
                    PALETTES.get(particle.bank.0).cloned().unwrap_or(0),
                    0,
                    particle.point,
                    scale,
                    color::modulation(raw),
                )
                .operation(),
                particle.key,
            ));
            particle.point = wrap(particle.point + particle.velocity);
            particle.velocity.y += 10;
            particle.age += 1;
        }
        self.particles.retain(|particle| particle.age < 30);
        // The lights start on the same tick and live as long, so their index stays stable.
        for (index, (point, age)) in self.lights.iter_mut().enumerate() {
            operations.push(continued(
                MeshDraw {
                    mesh: HIKARI,
                    point: *point,
                    rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::splat(Q12(0x800 + 240 * *age).to_f32()),
                    factor: color::inverse_level(100 * *age),
                }
                .operation(),
                LIGHT_KEY + index as u16,
            ));
            if *age < 20 {
                let turn = context.random.random_range(0..0x1000);
                let bank = if context.random.random_bool(0.5) {
                    HEART
                } else {
                    TAMA
                };
                self.particles.push(Particle {
                    bank,
                    point: IVec3::new(point.x, -context.random.random_range(0..100), point.z),
                    velocity: IVec3::new(
                        TRIG.sin(Angle(turn)).mul(60),
                        -150 - context.random.random_range(0..50),
                        TRIG.cos(Angle(turn)).mul(60),
                    ),
                    // The particle pool's ticker draws before the mesh births, so a particle draws from the next tick.
                    age: -1,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
            *age += 1;
        }
        self.lights.retain(|(_, age)| *age < 40);
        operations
    }
}

impl EffectBehavior for Pink {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .context("pink requires the acting actor's attachment selector 8")?;
            // The invocation placement is the target-mask center.
            let difference = wrap(native(context.origin) - source);
            self.source = source;
            self.heading =
                Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32)).round()
                    as i32;
            self.step = IVec3::new(difference.x / 20, 0, difference.z / 20);
            let distance =
                ((difference.x * difference.x + difference.z * difference.z) as f32).sqrt() as i32;
            self.length = word((word(distance) * 0x1500) / 0xaf0);
            self.emitter = Some(0);
            self.suna = Some(0);
            operations.push(world_frame());
            operations.push(overlay());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x11f,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        if age == HIKARI_AGE {
            for point in context.recipient_points.clone() {
                if let Some(point) = point
                    .as_ref()
                    .and_then(|point| point.attachments.first().cloned().flatten())
                {
                    self.lights.push((native(point), 0));
                }
            }
            operations.push(EffectOperation::sound(SoundRecipe::center(LIGHT_SOUND)));
        }
        operations.extend(self.draw_bubbles(context));
        operations.extend(self.draw_suna());
        operations.extend(self.draw_lights(context));
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age + 1 >= OWNER_TICKS))
    }
}
