//! Defines ROKET, a smoking missile from the acting enemy that explodes in a dome at each recipient.
//!
//! Hell Bomber plays [`ROKET`](crate::enemy::roket::ROKET) (enemy effect `0x3f`). [`Roket`] plays
//! sound `0x82` at the acting enemy on age 0 and starts a branch for each result recipient, four
//! ticks apart. Each branch saves the acting enemy's attachment selector 9 point `S` and the
//! recipient's attachment selector 0 point `T` on its age 0. Every child draws at fixed native
//! points.
//!
//! # Recipient branch timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=9 | Starts four `KEMU11` smoke puffs per tick at `S`. |
//! | 5 | Starts two smoke trails from `S`. |
//! | 10 | Launches the missile from `S`. |
//! | 30 | Starts the impact and the `WA` ring at `T` and twenty fragments; mixes the arena to stage color `(0x20, 0, 0)` over 10 ticks and plays sound `0x176` at the recipient. |
//! | 50 | Reveals the recipient's result. |
//! | 60 | Returns the arena colors over 10 ticks; the branch ends when its children end. |
//!
//! # Children
//!
//! Children draw on their birth tick, then update. Smoke sprites play group
//! `age` of their bank and end after the last group; they draw raw gray
//! `0x80`.
//!
//! | Child | Behavior |
//! | --- | --- |
//! | Puff | `KEMU11` at Q12 scale `0x1800`. Velocity `(cos t * 80 >> 12, -(r % 80), sin t * 80 >> 12)` for a random turn `t`; moves after each draw. |
//! | Trail | Ten ticks. Heading `h = atan2(T.x - S.x, T.z - S.z)`; trail `k` has velocity `(sin a * 150 >> 12, -(r % 200) - 200, cos a * 150 >> 12)` with `a = h - 300 + 600k`. Each tick it moves, gains native Y velocity `0x28` and starts a still `KEMU2` puff (Q12 `0x2000`) at its new point. |
//! | Missile | Twenty ticks from `S` with velocity `(trunc((T.x - S.x) / 20), -300, trunc((T.z - S.z) / 20))`. Draws `MISA` turned by the direction basis of its velocity times Euler `(-0x400, 0, 0)` (Z, then Y, then X turns) and `HUNSYA` group `age % 3` at Q12 scale `0x2000`. After each draw it starts a still `ENMAKU` puff (Q12 `0x3000`) at its point, moves and gains Y velocity 30. |
//! | Impact | Thirty ticks at `(T.x, 0, T.z)`: Euler `(0, 32 * age, 0)`, uniform Q12 scale `0x1000 + 400 * age`. Draws `SINDOM1` with control `16 * I`, `BAKU11` with control `16 * I` and `HIKARI` with inverse control `0x1000 - 0x200 * I`. `I` is 8 and falls by 1 after draws 23..=29. On ages 0..=21 it starts four `KEMU3` puffs at radius `80 * age`, random turn, native Y -150; they draw from the next tick at Q12 scale `0x1800` with raw gray `64 - 4 * age`. The camera focus moves by native Y -8 after even draws and +8 after odd draws. |
//! | Ring | Fifteen ticks of `WA` at `(T.x, -300, T.z)`, uniform Q12 scale `1500 * age`, inverse control `age << 8`. |
//! | Fragment | Thirty ticks of a random `HAHEN1` group at Q12 scale `0x2000`, camera-facing, rolling `0x200` per tick. Velocity from [`fragment_velocity`]; after each draw it moves, reflects a positive native Y to zero with a negated Y velocity and gains Y velocity 20. Intensity `I` is 8 through age 22, then `30 - age`; raw gray `I << 4`. It draws with source-alpha blending while `I` is 8 and additively after. |
//!
//! Mesh controls follow [`color::modulation`] and [`color::inverse_level`].
//!
//! Every battle frame starts with a black packed tint, and no worker of
//! this effect sets another one, so meshes that keep the current tint draw
//! with black. A black tint leaves the control factor as the only color
//! change.
//!
//! # Differences
//!
//! - The impacts of all recipients share the intensity `I`, the arena fade
//!   requests and a vertex edit counter. Each branch here owns its intensity
//!   and its arena fade. The vertex edit moves the first vertex of `SINDOM1`
//!   only after an impact's last draw, so it shows only while another
//!   recipient's impact still draws; Lifestream leaves the mesh unchanged
//!   (shared state between recipient branches).
//! - The fragment roll starts from an unwritten word; Lifestream starts it at
//!   a random angle (uninitialized values).
//! - Children update in callback slot order. Lifestream updates them in
//!   creation order and starts primary children on their birth tick (slot
//!   order).

use super::{
    frames::{continued, world_frame, MeshDraw, SpriteDraw},
    renmisa::fragment_velocity,
};
use crate::native::{native, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation,
        MeshAssetId, PointSelection, SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares the ROKET meshes, sprite banks and dispatch entry.
///
/// Mesh descriptors use multiplier 25 (`BAKU11` 40); `MISA` has flags
/// `0x00b4` (loaded material), the others `0x00b1` (additive). Sprite
/// descriptors have flags `0x2a39` (additive), except the solid `HAHEN1`
/// with `0x2a3c` (source alpha). Packed palettes select rows
/// `(palette >> 6) - 480`.
pub(crate) static ROKET: EffectScript = EffectScript {
    name: "roket",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                MISA.0,
                "ff7/data/battle/special/roket/misa.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        mesh(SINDOM.0, "ff7/data/battle/special/roket/sindom1.rsd", 25.0),
        mesh(BAKU.0, "ff7/data/battle/special/roket/baku11.rsd", 40.0),
        mesh(HIKARI.0, "ff7/data/battle/special/roket/hikari.rsd", 25.0),
        mesh(WA.0, "ff7/data/battle/special/roket/wa.rsd", 25.0),
        sprite(
            HUNSYA,
            "ff7/data/battle/special/roket/hunsya.s",
            ROCKET02,
            3,
            EffectBlend::Additive,
        ),
        sprite(
            KEMU11,
            "ff7/data/battle/special/roket/kemu11.s",
            ROCKET03,
            16,
            EffectBlend::Additive,
        ),
        sprite(
            KEMU2,
            "ff7/data/battle/special/roket/kemu2.s",
            ROCKET02,
            16,
            EffectBlend::Additive,
        ),
        sprite(
            KEMU3,
            "ff7/data/battle/special/roket/kemu3.s",
            ROCKET02,
            8,
            EffectBlend::Additive,
        ),
        sprite(
            ENMAKU,
            "ff7/data/battle/special/roket/enmaku.s",
            ROCKET01,
            6,
            EffectBlend::Additive,
        ),
        sprite(
            HAHEN_SOLID,
            "ff7/data/battle/special/roket/hahen1.s",
            ROCKET02,
            7,
            EffectBlend::Opaque,
        ),
        sprite(
            HAHEN,
            "ff7/data/battle/special/roket/hahen1.s",
            ROCKET02,
            7,
            EffectBlend::Additive,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `ROCKET01` texture page.
const ROCKET01: &str = "ff7/data/battle/rocket01.tex";
/// Defines the `ROCKET02` texture page.
const ROCKET02: &str = "ff7/data/battle/rocket02.tex";
/// Defines the `ROCKET03` texture page.
const ROCKET03: &str = "ff7/data/battle/rocket03.tex";

/// Declares an additive mesh with its descriptor multiplier.
const fn mesh(asset: usize, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a `special/roket` sprite bank with its group count, blend and row in [`PALETTES`].
const fn sprite(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    blend: EffectBlend,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset.0],
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            blend,
        )
    })
}

/// Identifies the `MISA` missile mesh.
const MISA: MeshAssetId = MeshAssetId(0);
/// Identifies the `SINDOM1` dome mesh.
const SINDOM: MeshAssetId = MeshAssetId(1);
/// Identifies the `BAKU11` blast mesh.
const BAKU: MeshAssetId = MeshAssetId(2);
/// Identifies the `HIKARI` light mesh.
const HIKARI: MeshAssetId = MeshAssetId(3);
/// Identifies the `WA` ring mesh.
const WA: MeshAssetId = MeshAssetId(4);
/// Identifies the `HUNSYA` exhaust bank.
const HUNSYA: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `KEMU11` puff bank.
const KEMU11: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `KEMU2` trail puff bank.
const KEMU2: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `KEMU3` ground puff bank.
const KEMU3: SpriteAssetId = SpriteAssetId(3);
/// Identifies the `ENMAKU` missile smoke bank.
const ENMAKU: SpriteAssetId = SpriteAssetId(4);
/// Identifies the source-alpha `HAHEN1` fragment bank.
const HAHEN_SOLID: SpriteAssetId = SpriteAssetId(5);
/// Identifies the additive `HAHEN1` fragment bank.
const HAHEN: SpriteAssetId = SpriteAssetId(6);

/// Lists the palette row of each sprite bank, from packed palettes `0x7848`, `0x7908`, `0x7988`, `0x7948`, `0x7a08` and `0x7888`.
const PALETTES: [u8; 7] = [1, 4, 6, 5, 8, 2, 2];

/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the branch age that ends every child of a branch.
const BRANCH_TICKS: u32 = 61;
/// Defines the arena fade's rise and fall duration in battle frames.
const FADE_TICKS: u32 = 10;

/// Continuity keys of the `MISA` missile mesh and its `HUNSYA` flame.
const MISSILE_KEY: u16 = 0;
/// Continuity key of the `WA` ring.
const RING_KEY: u16 = 2;
/// Continuity keys of the `SINDOM`, `BAKU` and `HIKARI` impact meshes.
const IMPACT_KEY: u16 = 3;
/// Continuity keys of the fragments.
const FRAGMENT_KEY: u16 = 0x100;
/// Continuity keys of the moving `KEMU11` puffs, plus four per birth age and the birth order.
const PUFF_KEY: u16 = 0x200;

/// Defines the impact's focus offsets: native Y -8 after even draws (Bevy +0.08), back after odd draws.
const IMPACT_CAMERA: CameraRecipe = CameraRecipe {
    ticks: 30,
    samples: Cow::Borrowed(&[
        CameraOffset {
            focus: Vec3::new(0.0, 0.08, 0.0),
            ..CameraOffset::ZERO
        },
        CameraOffset::ZERO,
    ]),
};

/// Plays the recipient branches of ROKET.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Roket {
    /// Branch state per recipient, created on the branch's age 0.
    targets: Vec<Option<Target>>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Roket = Roket {
    targets: Vec::new(),
};

/// Stores a recipient branch's saved points and children.
#[derive(Clone, Default)]
struct Target {
    /// Native source point `S`.
    source: IVec3,
    /// Native recipient point `T`.
    target: IVec3,
    /// Live smoke puffs.
    puffs: Vec<Puff>,
    /// Live smoke trails: point, velocity and age.
    trails: Vec<(IVec3, IVec3, i32)>,
    /// Missile point, velocity and age.
    missile: Option<(IVec3, IVec3, i32)>,
    /// Impact age.
    impact: Option<i32>,
    /// Impact intensity `I`.
    intensity: i32,
    /// Ring age.
    ring: Option<i32>,
    /// Live fragments.
    fragments: Vec<Fragment>,
}

/// Stores a smoke puff.
#[derive(Clone)]
struct Puff {
    bank: SpriteAssetId,
    /// Native point.
    point: IVec3,
    /// Native velocity per tick; zero for still puffs.
    velocity: IVec3,
    /// Dimensionless scale.
    scale: f32,
    /// Raw gray at age 0 and its change per tick.
    gray: (i32, i32),
    /// Puff age; the puff draws group `age` and starts drawing at age 0.
    age: i32,
    /// Group count of the bank.
    groups: i32,
    /// Ticks to wait before the first draw.
    delay: i32,
    /// Continuity key of a moving puff; still puffs have none.
    key: Option<u16>,
}

/// Stores a fragment.
#[derive(Clone)]
struct Fragment {
    /// Native point.
    point: Vec3,
    /// Native velocity per tick.
    velocity: Vec3,
    /// `HAHEN1` group.
    group: usize,
    /// Roll in native angle units.
    roll: i32,
    /// Fragment age.
    age: i32,
    /// Continuity key of the fragment sprite.
    key: u16,
}

impl Puff {
    /// Builds a still puff of `bank` at `point`.
    fn still(bank: SpriteAssetId, point: IVec3, scale: f32, groups: i32) -> Self {
        Self {
            bank,
            point,
            velocity: IVec3::ZERO,
            scale,
            gray: (0x80, 0),
            age: 0,
            groups,
            delay: 0,
            key: None,
        }
    }
}

impl Target {
    /// Draws and updates the branch's children for owner age `age` and returns the branch operations.
    fn tick(&mut self, age: u32, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let random = &mut context.random;
        if age < 10 {
            for order in 0..4 {
                let turn = random.random_range(0..0x1000);
                self.puffs.push(Puff {
                    key: Some(PUFF_KEY + 4 * age as u16 + order),
                    velocity: IVec3::new(
                        TRIG.cos(Angle(turn)).mul(80),
                        -random.random_range(0..80),
                        TRIG.sin(Angle(turn)).mul(80),
                    ),
                    ..Puff::still(KEMU11, self.source, 1.5, 16)
                });
            }
        }
        if age == 5 {
            let difference = self.target - self.source;
            let heading =
                Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32)).round()
                    as i32;
            for trail in 0..2 {
                let angle = heading - 300 + trail * 600;
                let velocity = IVec3::new(
                    TRIG.sin(Angle(angle)).mul(150),
                    -random.random_range(0..200) - 200,
                    TRIG.cos(Angle(angle)).mul(150),
                );
                self.trails.push((self.source, velocity, 0));
            }
        }
        if age == 10 {
            // Division truncates toward zero on each native axis.
            let step = (self.target - self.source) / 20;
            self.missile = Some((self.source, IVec3::new(step.x, -300, step.z), 0));
        }
        if age == 30 {
            self.impact = Some(0);
            self.intensity = 8;
            self.ring = Some(0);
            for key in FRAGMENT_KEY..FRAGMENT_KEY + 20 {
                let velocity = fragment_velocity(context);
                let group = context.random.random_range(0..7);
                let roll = context.random.random_range(0..0x1000);
                self.fragments.push(Fragment {
                    point: Vec3::new(self.target.x as f32, 0.0, self.target.z as f32),
                    velocity,
                    group,
                    roll,
                    age: 0,
                    key,
                });
            }
            operations.push(EffectOperation::Camera(IMPACT_CAMERA));
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x176,
                EffectAnchor::recipient(PointSelection::Attachment(0)),
            )));
            // Stage fade 0x1000 over 10 ticks, held until the request at age 59
            // returns it over 10 ticks.
            let samples = (0..30 + FADE_TICKS)
                .map(|tick| {
                    let rise = (tick + 1).min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = 1.0 - tick.saturating_sub(29) as f32 / FADE_TICKS as f32;
                    rise.min(fall)
                })
                .collect();
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: color::flat_rgb(IVec3::new(0x20, 0, 0)),
                },
                target: ArenaTarget::Mix,
            });
        }
        if age == 50 {
            operations.push(EffectOperation::RevealRecipient);
        }
        self.draw_trails();
        operations.extend(self.draw_missile());
        operations.extend(self.draw_impact(context));
        operations.extend(self.draw_fragments());
        operations.extend(self.draw_puffs());
        operations
    }

    /// Moves the trails and starts their puffs.
    fn draw_trails(&mut self) {
        for (point, velocity, age) in &mut self.trails {
            *point = wrap(*point + *velocity);
            velocity.y += 0x28;
            self.puffs.push(Puff::still(KEMU2, *point, 2.0, 16));
            *age += 1;
        }
        self.trails.retain(|(_, _, age)| *age < 10);
    }

    /// Draws and moves the missile.
    fn draw_missile(&mut self) -> Vec<EffectOperation> {
        let Some((point, velocity, age)) = self.missile.as_mut() else {
            return Vec::new();
        };
        let basis = direction_basis(velocity.as_vec3()).unwrap_or(Mat3::ZERO);
        let operations = vec![
            continued(
                MeshDraw {
                    mesh: MISA,
                    point: *point,
                    rotation: from_native_matrix(&basis) * euler_xyz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::ONE,
                    // Flag 0x80 with control 0 keeps full RGB.
                    factor: color::inverse_level(0),
                }
                .operation(),
                MISSILE_KEY,
            ),
            continued(
                SpriteDraw::facing(
                    HUNSYA,
                    PALETTES[HUNSYA.0],
                    (*age % 3) as usize,
                    *point,
                    2.0,
                    1.0,
                )
                .operation(),
                MISSILE_KEY + 1,
            ),
        ];
        self.puffs.push(Puff::still(ENMAKU, *point, 3.0, 6));
        *point = wrap(*point + *velocity);
        velocity.y += 30;
        *age += 1;
        if *age == 20 {
            self.missile = None;
        }
        operations
    }

    /// Draws the impact meshes and the ring, then starts the ground puffs.
    fn draw_impact(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let ground = self.target.with_y(0);
        if let Some(age) = self.ring {
            let scale = Q12(1500 * age).to_f32();
            operations.push(continued(
                MeshDraw {
                    mesh: WA,
                    point: self.target.with_y(-300),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(scale),
                    factor: color::inverse_level(age << 8),
                }
                .operation(),
                RING_KEY,
            ));
            self.ring = (age < 14).then_some(age + 1);
        }
        let Some(age) = self.impact else {
            return operations;
        };
        let rotation = euler_xyz(IVec3::new(0, 32 * age, 0));
        let scale = Vec3::splat(Q12(0x1000 + 400 * age).to_f32());
        for (key, (mesh, factor)) in (IMPACT_KEY..).zip([
            (SINDOM, color::modulation(self.intensity << 4)),
            (BAKU, color::modulation(self.intensity << 4)),
            (
                HIKARI,
                color::inverse_level(0x1000 - 0x200 * self.intensity),
            ),
        ]) {
            operations.push(continued(
                MeshDraw {
                    mesh,
                    point: ground,
                    rotation,
                    scale,
                    factor,
                }
                .operation(),
                key,
            ));
        }
        if age < 22 {
            let radius = 80 * age;
            for _ in 0..4 {
                let turn = context.random.random_range(0..0x1000);
                let point = IVec3::new(
                    self.target.x + (TRIG.cos(Angle(turn)).mul(radius)),
                    -150,
                    self.target.z + (TRIG.sin(Angle(turn)).mul(radius)),
                );
                // Actor-pool children draw from the next tick.
                self.puffs.push(Puff {
                    gray: (64, -4),
                    delay: 1,
                    ..Puff::still(KEMU3, point, 1.5, 8)
                });
            }
        }
        if age > 22 {
            self.intensity -= 1;
        }
        self.impact = (age < 29).then_some(age + 1);
        operations
    }

    /// Draws and moves the fragments.
    fn draw_fragments(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for fragment in &mut self.fragments {
            let intensity = if fragment.age <= 22 {
                8
            } else {
                30 - fragment.age
            };
            let bank = if intensity == 8 { HAHEN_SOLID } else { HAHEN };
            let palette = PALETTES[bank.0];
            operations.push(continued(
                SpriteDraw {
                    // Native view Y reverses, so a native roll turns negative camera-local Z.
                    roll: -Angle(fragment.roll).radians(),
                    ..SpriteDraw::facing(
                        bank,
                        palette,
                        fragment.group,
                        fragment.point.as_ivec3(),
                        2.0,
                        color::modulation(intensity << 4),
                    )
                }
                .operation(),
                fragment.key,
            ));
            fragment.point += fragment.velocity;
            if fragment.point.y > 0.0 {
                fragment.point.y = 0.0;
                fragment.velocity.y = -fragment.velocity.y;
            }
            fragment.velocity.y += 20.0;
            fragment.roll += 0x200;
            fragment.age += 1;
        }
        self.fragments.retain(|fragment| fragment.age < 30);
        operations
    }

    /// Draws and updates the smoke puffs.
    fn draw_puffs(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for puff in &mut self.puffs {
            if puff.delay > 0 {
                puff.delay -= 1;
                continue;
            }
            let gray = puff.gray.0 + puff.gray.1 * puff.age;
            let draw = SpriteDraw::facing(
                puff.bank,
                PALETTES.get(puff.bank.0).cloned().unwrap_or(0),
                puff.age as usize,
                puff.point,
                puff.scale,
                color::modulation(gray),
            )
            .operation();
            operations.push(match puff.key {
                Some(key) => continued(draw, key),
                None => draw,
            });
            puff.point = wrap(puff.point + puff.velocity);
            puff.age += 1;
        }
        self.puffs.retain(|puff| puff.age < puff.groups);
        operations
    }

    /// Reports whether every child ended.
    fn idle(&self) -> bool {
        self.puffs.is_empty()
            && self.trails.is_empty()
            && self.missile.is_none()
            && self.impact.is_none()
            && self.ring.is_none()
            && self.fragments.is_empty()
    }
}

impl EffectBehavior for Roket {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.targets = vec![None; context.recipients];
            let mut root = context.branch(None, 0);
            root.start(world_frame())?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x82,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten())
                    .context("roket requires the acting actor's attachment selector 9")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("roket requires the recipient's attachment selector 0")?;
                if let Some(slot) = self.targets.get_mut(recipient) {
                    *slot = Some(Target {
                        source: native(source),
                        target: native(target),
                        ..Target::default()
                    });
                }
            }
            let Some(mut state) = self.targets.get_mut(recipient).and_then(Option::take) else {
                continue;
            };
            let operations = state.tick(age, context);
            if let Some(slot) = self.targets.get_mut(recipient) {
                *slot = Some(state);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        let idle = self.targets.iter().flatten().all(Target::idle);
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && idle,
        ))
    }
}
