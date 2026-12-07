//! Defines B_2, a charged blast from the acting enemy that explodes on each recipient.
//!
//! Blaster plays [`B_2`](crate::enemy::b2::B_2) (enemy effect `0x26`). [`Blaster`] runs a branch
//! for each result recipient, starting four ticks apart. The behavior draws every part as a
//! one-tick mesh or sprite from native positions. `S` is the attacker's attachment selector 9, `T`
//! the recipient's first attachment, `B` the direction basis from `S` to `T` and `L` the signed
//! 16-bit 3D distance, all saved on branch age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0, 4, 8 | Starts a 20-tick `WA` ring at `S`. |
//! | 0 | Starts the 30-tick `ENE` energy at `S`. |
//! | 30 | Starts the 10-tick `HONOU` fire, the 10-tick ball, the 20-tick `SENKOU` flash and a gray screen flash. |
//! | 36 | Starts the 40-tick core at `T`; starts the red arena tint. |
//! | 51..=65 | Starts two rising `BAKU2` sprites around `T`. |
//! | 69 | Draws the `HIKARI1` and `HIKARI2` flash at `T`. |
//! | 70 | Adds a gray screen flash. |
//! | 72 | Reveals the recipient's result, plays sound `0xfa` at the recipient and starts four `BAKU1` sprites near `T`. |
//! | 79 | Starts the arena tint's ten-tick fade back. |
//! | 80 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x78` at the acting enemy.
//!
//! # Meshes
//!
//! `w` is a part's own age. Rotations are native Euler `Ry * Rx * Rz` angles;
//! scales are Q12. `F(c)` is the control map `255 - (c >> 4)`, kept to its low
//! byte, or 0 for `c >> 4` of 256 and above; `G(c)` is `min(2c, 255)`. A part
//! keeps `F` or `G` of 255 of its source colors under a black packed color.
//!
//! | Part | Placement | Rotation | Scale | Color |
//! | --- | --- | --- | --- | --- |
//! | `WA` | `S` | None | `0x4000 - 800w` | `G(6w)` |
//! | `ENE` | `S` | None | `e` | `F(0x1000 - 0x200 * E)` |
//! | `ENESOTO` | `S` | `(256w, 512w, 0)` | `e` | `F(0x1000 - 0x200 * E)` |
//! | `HONOU1` | `S` | `B * Rx(-0x400)` | `(0x4000 - 0x400k, y, 0x4000 - 0x400k)`, then `(0x2000 - 0x200k, y, 0x2000 - 0x200k)` | `F(0x1000 - 0x80 * H)` |
//! | `TAMA1`, `TAMA2`, `MOTO` | `S + B * (0, 0, trunc(L * k / 6))` | `B * Rx(-0x400)` | `0x3000` | `F(0x1000 - 0x200 * M)` |
//! | `SOTO` | Ball point at its birth, drawn on ages 2..=9 | `B * Rx(-0x400)` | `0x2000 - 800w` | `F(400w)` |
//! | `SENKOU1` | `S` | `B * Rx(-0x400)` | `1500w` | `F(256w)` |
//! | `NETU1` and `UCHI(1 + w % 8)` | `T` | None | `sin(51w) * 0x3000 >> 12` | Full |
//! | `HIKARI1`, `HIKARI2` | `T`, camera axes | None | `0x2000` | Full |
//!
//! With `k = min(w, 6)` and `y = trunc(trunc(L * 0x1200 / 3000) * k / 6)`.
//! The ball starts a `SOTO` at its point on its ages 0..=4.
//!
//! The energy scale `e` starts at 0, rises by 500 after draws 0..=22 and
//! falls by `0x514` after draws 23..=29. Its intensity `E` starts at 0, rises
//! by 1 after draws 0..=8 and falls by 1 after draws 23..=29. The fire and
//! ball intensities `H` and `M` start at 8 and fall by 2 after draws 7..=9.
//!
//! # Sprites
//!
//! | Sprite | Placement | Q12 scale | Motion |
//! | --- | --- | --- | --- |
//! | `BAKU2` on branch age `a` | `T + (sin(h) * 800 >> 12, random % 800, cos(h) * 800 >> 12)` with `h = a * 0x200` | `0x4000` | Moves by a quarter of its X/Z offset and by native Y `-100` per tick |
//! | `BAKU1` | `T` plus `[-600, 599]` per axis | `0x5000` | None |
//!
//! Both play their groups once at gray 128.
//!
//! # Screen flashes and arena tint
//!
//! A screen flash adds gray 128 of 255 to the screen for one tick. The stage
//! color is `(0x20, 0, 0)`. Each branch raises the stage fade to `0x1000` over
//! ten ticks from its age 36 and lowers it to zero over ten ticks from its
//! age 79; each start computes its step from the current value.
//!
//! # Packed color
//!
//! The other workers of this effect set a black
//! [packed color](crate#packed-color) before they draw, so the `WA` ring, which
//! sets no color, also draws under black.
//!
//! # Differences
//!
//! - The original names `KOU` and `BAKU` sprites for the energy, the ball and
//!   the core, but their requests hold no sprite table, so it draws nothing
//!   for them. Lifestream draws nothing either.
//! - The original shares `B` and the intensities `E`, `H` and `M` between the
//!   branches: a later branch replaces the direction of earlier parts, and
//!   each part changes the same intensity. Lifestream gives each branch its
//!   own basis and intensities (shared branch state).
//! - The original keeps `E`, `H` and `M` between casts, so a cast leaves `E`
//!   two higher and `H` and `M` six lower. Lifestream starts every cast at the
//!   initial values (shared-state side effect between casts).

use super::frames::continued;
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares a mesh at native descriptor multiplier `scale`.
///
/// Textures missing in the effect directory resolve beside the descriptor.
const fn mesh(asset: &MeshAssetId, descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        texture_directory: Some("ff7/data/battle/special/b_2"),
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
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

/// Declares B_2's meshes, sprite banks, screen flash quad and its dispatch entry.
///
/// `ENE`, `ENESOTO`, `HONOU1` and `HIKARI2` and the sprite textures load from
/// the battle directory. Packed palettes `0x7848` and `0x7948` shift to rows
/// 481 and 485; minus the palette origin 480 they give rows 1 and 5.
pub(crate) static B_2: EffectScript = EffectScript {
    name: "b_2",
    assets: &[
        mesh(&WA, "ff7/data/battle/special/b_2/wa.rsd", 25.0),
        mesh(&SENKOU, "ff7/data/battle/special/b_2/senkou1.rsd", 25.0),
        mesh(&ENE, "ff7/data/battle/ene.rsd", 20.0),
        mesh(&ENESOTO, "ff7/data/battle/enesoto.rsd", 25.0),
        mesh(&BALL[0], "ff7/data/battle/special/b_2/tama1.rsd", 25.0),
        mesh(&BALL[1], "ff7/data/battle/special/b_2/tama2.rsd", 25.0),
        mesh(&BALL[2], "ff7/data/battle/special/b_2/moto.rsd", 25.0),
        mesh(&SOTO, "ff7/data/battle/special/b_2/soto.rsd", 25.0),
        mesh(&NETU, "ff7/data/battle/special/b_2/netu1.rsd", 25.0),
        mesh(&HONOU, "ff7/data/battle/honou1.rsd", 25.0),
        mesh(&UCHI[0], "ff7/data/battle/special/b_2/uchi1.rsd", 25.0),
        mesh(&UCHI[1], "ff7/data/battle/special/b_2/uchi2.rsd", 25.0),
        mesh(&UCHI[2], "ff7/data/battle/special/b_2/uchi3.rsd", 25.0),
        mesh(&UCHI[3], "ff7/data/battle/special/b_2/uchi4.rsd", 25.0),
        mesh(&UCHI[4], "ff7/data/battle/special/b_2/uchi5.rsd", 25.0),
        mesh(&UCHI[5], "ff7/data/battle/special/b_2/uchi6.rsd", 25.0),
        mesh(&UCHI[6], "ff7/data/battle/special/b_2/uchi7.rsd", 25.0),
        mesh(&UCHI[7], "ff7/data/battle/special/b_2/uchi8.rsd", 25.0),
        mesh(&FLASH[0], "ff7/data/battle/special/b_2/hikari1.rsd", 25.0),
        mesh(&FLASH[1], "ff7/data/battle/hikari2.rsd", 25.0),
        sprite(
            &RISING,
            "ff7/data/battle/special/b_2/baku2.s",
            "ff7/data/battle/blaste03.tex",
            8,
            RISING_PALETTE,
        ),
        sprite(
            &BURST,
            "ff7/data/battle/special/b_2/baku1.s",
            "ff7/data/battle/blaste02.tex",
            16,
            BURST_PALETTE,
        ),
        EffectAsset::Quad(QuadSource::viewport(SCREEN, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `WA` ring mesh.
const WA: MeshAssetId = MeshAssetId(0);
/// Selects the `SENKOU1` flash mesh.
const SENKOU: MeshAssetId = MeshAssetId(1);
/// Selects the `ENE` energy mesh.
const ENE: MeshAssetId = MeshAssetId(2);
/// Selects the `ENESOTO` energy shell mesh.
const ENESOTO: MeshAssetId = MeshAssetId(3);
/// Selects the `TAMA1`, `TAMA2` and `MOTO` ball meshes in draw order.
const BALL: [MeshAssetId; 3] = [MeshAssetId(4), MeshAssetId(5), MeshAssetId(6)];

/// Defines the continuity keys per recipient branch, one per drawn part.
const BRANCH_KEYS: u16 = 16;
/// Defines the first continuity key of the rising sprites, above every branch key.
const RISER_KEY: u16 = 0x400;
/// Selects the `SOTO` mesh.
const SOTO: MeshAssetId = MeshAssetId(7);
/// Selects the `NETU1` core mesh.
const NETU: MeshAssetId = MeshAssetId(8);
/// Selects the `HONOU1` fire mesh.
const HONOU: MeshAssetId = MeshAssetId(9);
/// Selects the `UCHI1..8` core meshes.
const UCHI: [MeshAssetId; 8] = [
    MeshAssetId(10),
    MeshAssetId(11),
    MeshAssetId(12),
    MeshAssetId(13),
    MeshAssetId(14),
    MeshAssetId(15),
    MeshAssetId(16),
    MeshAssetId(17),
];
/// Selects the `HIKARI1` and `HIKARI2` flash meshes in draw order.
const FLASH: [MeshAssetId; 2] = [MeshAssetId(18), MeshAssetId(19)];
/// Selects the screen flash quad.
const SCREEN: MeshAssetId = MeshAssetId(20);
/// Selects the `BAKU2` rising sprite bank.
const RISING: SpriteAssetId = SpriteAssetId(0);
/// Selects the `BAKU1` burst sprite bank.
const BURST: SpriteAssetId = SpriteAssetId(1);
/// Defines the `BAKU2` palette row.
const RISING_PALETTE: u8 = 5;
/// Defines the `BAKU1` palette row.
const BURST_PALETTE: u8 = 1;

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 80;

/// Holds the saved inputs and intensities of a recipient branch.
#[derive(Clone)]
struct Line {
    /// Native attacker point `S`.
    source: IVec3,
    /// Native recipient point `T`.
    target: IVec3,
    /// Native direction basis `B`.
    basis: Mat3,
    /// Signed 16-bit native 3D distance `L`.
    distance: i32,
    /// Energy Q12 scale `e`.
    energy: i32,
    /// Energy intensity `E`.
    glow: i32,
    /// Fire intensity `H`.
    fire: i32,
    /// Ball intensity `M`.
    ball: i32,
}

/// Holds a `SOTO` mesh.
#[derive(Clone)]
struct Soto {
    /// Recipient index of the branch.
    recipient: usize,
    /// Native birth point.
    position: IVec3,
    /// Number of updates.
    age: i32,
}

/// Holds a rising `BAKU2` sprite.
#[derive(Clone)]
struct Riser {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Number of draws.
    age: usize,
    /// Continuity key of the sprite.
    key: u16,
}

/// Plays the recipient branches, the arena tint and the result reveals.
#[derive(Clone)]
struct Blaster {
    /// Saved inputs per recipient, set on branch age 0.
    lines: Vec<Option<Line>>,
    /// Live `SOTO` meshes in birth order.
    sotos: Vec<Soto>,
    /// Live rising sprites in birth order.
    risers: Vec<Riser>,
    /// Continuity key of the next started rising sprite.
    keys: u16,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: Blaster = Blaster {
    lines: Vec::new(),
    sotos: Vec::new(),
    risers: Vec::new(),
    keys: RISER_KEY,
};

/// Returns the share of source colors that a Q12 control `c` keeps: `F(c)`.
fn inverse(control: i32) -> i32 {
    let fade = control >> 4;
    if fade < 256 {
        (255 - fade) & 255
    } else {
        0
    }
}

/// Returns the share of source colors that a byte control `c` keeps: `G(c)`.
fn direct(control: i32) -> i32 {
    (2 * control).clamp(0, 255)
}

/// Builds a one-tick mesh at a native world position, or nothing for a zero scale.
///
/// `scale` holds Q12 words per local axis and `kept` is the kept share of
/// the source colors out of 255.
fn part(
    asset: &MeshAssetId,
    position: IVec3,
    rotation: Quat,
    scale: IVec3,
    kept: i32,
) -> Option<EffectOperation> {
    // A zero Q12 scale collapses the mesh to nothing visible.
    if scale.cmpeq(IVec3::ZERO).any() {
        return None;
    }
    Some(EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(position)),
        mesh: *asset,
        animation: MeshAnimation::Samples(Arc::from([MeshSample {
            transform: Transform {
                rotation,
                scale: Q12Vec3(scale).to_vec3(),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(kept as f32 / 255.0),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    }))
}

/// Builds the one-tick `HIKARI` flash `asset` at the recipient point in camera axes.
fn flash(asset: &MeshAssetId, target: IVec3) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(target)),
        mesh: *asset,
        // Native Q12 scale 0x2000 is 2.0.
        animation: MeshAnimation::Samples(Arc::from([MeshSample::scaled(2.0)])),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the one-tick additive gray 128 screen flash.
fn screen() -> EffectOperation {
    let value = color::flat(0x80);
    EffectOperation::Mesh(MeshRecipe {
        mesh: SCREEN,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            display_mix: Vec4::new(value, value, value, 1.0),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a camera-facing sprite of `bank` at a native world position with gray 128.
///
/// `scale` is the Q12 scale over `0x1000`; `playback` selects the groups.
fn sprite_at(
    bank: SpriteAssetId,
    palette: u8,
    position: IVec3,
    scale: i32,
    playback: SpritePlayback,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(position)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::Fixed { color: Vec4::ONE },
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

/// Returns the arena tint weight for each tick from age 0.
///
/// The stage fade is a Q16 accumulator. Branch `n` starts a rise to `0x1000`
/// over 10 ticks at age `4n + 36` and a fall to zero over 10 ticks at age
/// `4n + 79`. Each start computes its per-tick step from the current value. A
/// stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn stage_fade(recipients: usize) -> Vec<f32> {
    let recipients = recipients.max(1) as i64;
    let last = 4 * (recipients - 1) + 79;
    let mut fade: i64 = 0;
    let mut step: i64 = 0;
    let mut remaining: i64 = 0;
    (0..=last + 10)
        .map(|age| {
            if age >= 36 && (age - 36) % 4 == 0 && (age - 36) / 4 < recipients {
                step = (0x1000_0000 - fade) / 10;
                remaining = 10;
            }
            if age >= 79 && (age - 79) % 4 == 0 && age <= last {
                step = -fade / 10;
                remaining = 10;
            }
            // The Q16 accumulator stays in 0..=0x1000_0000, so its Q12 word fits i32.
            let weight = color::stage_weight((fade >> 16) as i32);
            if remaining > 0 {
                fade += step;
                remaining -= 1;
            }
            weight
        })
        .collect()
}

impl Blaster {
    /// Draws the parts of branch `recipient` on its age and advances its intensities.
    fn draw(
        &mut self,
        context: &mut EffectContext,
        recipient: usize,
        age: i32,
        root: &mut Vec<EffectOperation>,
    ) {
        let Some(Some(mut line)) = self.lines.get(recipient).cloned() else {
            return;
        };
        let tilted = from_native_matrix(&line.basis) * euler_yxz(IVec3::new(-0x400, 0, 0));
        // Each part continues its draw of the previous tick in the root.
        let key = |part: u16| BRANCH_KEYS * recipient as u16 + part;
        let keyed = |operation: Option<EffectOperation>, part: u16| {
            operation.map(|operation| continued(operation, key(part)))
        };
        for (part_key, birth) in [(0, 0), (1, 4), (2, 8)] {
            let worker = age - birth;
            if (0..20).contains(&worker) {
                root.extend(keyed(
                    part(
                        &WA,
                        line.source,
                        Quat::IDENTITY,
                        IVec3::splat(0x4000 - 800 * worker),
                        direct(6 * worker),
                    ),
                    part_key,
                ));
            }
        }
        if (0..30).contains(&age) {
            let kept = inverse(0x1000 - 0x200 * line.glow);
            let scale = IVec3::splat(line.energy);
            root.extend(keyed(
                part(&ENE, line.source, Quat::IDENTITY, scale, kept),
                3,
            ));
            let spin = euler_yxz(IVec3::new(256 * age, 512 * age, 0));
            root.extend(keyed(part(&ENESOTO, line.source, spin, scale, kept), 4));
            if age < 9 {
                line.glow += 1;
            }
            if age < 23 {
                line.energy += 500;
            } else {
                line.glow -= 1;
                line.energy -= 0x514;
            }
        }
        let worker = age - 30;
        if (0..10).contains(&worker) {
            let k = worker.min(6);
            // The fire's Q12 length seed is trunc(L * 0x1200 / 3000), saved as a signed 16-bit word.
            let seed = word((line.distance * 0x1200) / 3000);
            let height = seed * k / 6;
            let kept = inverse(0x1000 - 0x80 * line.fire);
            for (part_key, outer, step) in [(5, 0x4000, 0x400), (6, 0x2000, 0x200)] {
                let width = outer - step * k;
                root.extend(keyed(
                    part(
                        &HONOU,
                        line.source,
                        tilted,
                        IVec3::new(width, height, width),
                        kept,
                    ),
                    part_key,
                ));
            }
            // The ball travels along the basis Z axis by trunc(L * k / 6) native units.
            let reach = Vec3::new(0.0, 0.0, (line.distance * k / 6) as f32);
            let ball = line.source + (line.basis * reach).trunc().as_ivec3();
            let kept = inverse(0x1000 - 0x200 * line.ball);
            for (part_key, mesh) in (7..).zip(&BALL) {
                root.extend(keyed(
                    part(mesh, ball, tilted, IVec3::splat(0x3000), kept),
                    part_key,
                ));
            }
            if worker < 5 {
                self.sotos.push(Soto {
                    recipient,
                    position: ball,
                    age: 0,
                });
            }
            if worker > 6 {
                line.fire -= 2;
                line.ball -= 2;
            }
        }
        if (0..20).contains(&worker) {
            root.extend(keyed(
                part(
                    &SENKOU,
                    line.source,
                    tilted,
                    IVec3::splat(1500 * worker),
                    inverse(256 * worker),
                ),
                10,
            ));
        }
        if worker == 0 {
            root.push(screen());
        }
        let worker = age - 36;
        if (0..40).contains(&worker) {
            let scale = IVec3::splat(TRIG.sin(Angle(worker * 51)).mul(0x3000));
            let uchi = UCHI
                .get((worker % 8) as usize)
                .cloned()
                .unwrap_or(MeshAssetId(10));
            for (part_key, mesh) in [(11, &NETU), (12, &uchi)] {
                root.extend(keyed(
                    part(mesh, line.target, Quat::IDENTITY, scale, 255),
                    part_key,
                ));
            }
        }
        if (51..66).contains(&age) {
            // The heading word is a * 0x200, saved as a signed 16-bit word.
            let heading = word(age << 9);
            let x = TRIG.sin(Angle(heading)).mul(800);
            let z = TRIG.cos(Angle(heading)).mul(800);
            for _ in 0..2 {
                let drop = context.random.random_range(0..800);
                self.risers.push(Riser {
                    position: line.target + IVec3::new(x, drop, z),
                    velocity: IVec3::new(x >> 2, -100, z >> 2),
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if age == 69 {
            for mesh in &FLASH {
                root.push(flash(mesh, line.target));
            }
        }
        if age == 70 {
            root.push(screen());
        }
        if age == 72 {
            for _ in 0..4 {
                let offset = IVec3::new(
                    context.random.random_range(-600..600),
                    context.random.random_range(-600..600),
                    context.random.random_range(-600..600),
                );
                // Native Q12 scale 0x5000.
                root.push(sprite_at(
                    BURST,
                    BURST_PALETTE,
                    line.target + offset,
                    0x5000,
                    SpritePlayback::Bank,
                ));
            }
        }
        if let Some(slot) = self.lines.get_mut(recipient) {
            *slot = Some(line);
        }
    }
}

impl EffectBehavior for Blaster {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.lines = vec![None; context.recipients];
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            root.push(EffectOperation::sound(SoundRecipe::at(
                0x78,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            root.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(stage_fade(context.recipients)),
                    color: color::flat_rgb(IVec3::new(0x20, 0, 0)),
                },
                target: ArenaTarget::Modulate,
            });
        }
        let mut branches: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(slot) = self.lines.get_mut(recipient) {
                    *slot = source.zip(target).map(|(source, target)| {
                        let source = native(source);
                        let target = native(target);
                        let difference = (target - source).as_vec3();
                        Line {
                            source,
                            target,
                            // A vertical or zero direction collapses the parts, as the original's zero basis does.
                            basis: direction_basis(difference).unwrap_or(Mat3::ZERO),
                            distance: word(difference.length() as i32),
                            energy: 0,
                            glow: 0,
                            fire: 8,
                            ball: 8,
                        }
                    });
                }
            }
            if age == 72 {
                branches.push((recipient, EffectOperation::RevealRecipient));
                branches.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0xfa,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            self.draw(context, recipient, age as i32, &mut root);
        }
        for soto in &mut self.sotos {
            let Some(Some(line)) = self.lines.get(soto.recipient) else {
                continue;
            };
            if soto.age >= 2 {
                let tilted = from_native_matrix(&line.basis) * euler_yxz(IVec3::new(-0x400, 0, 0));
                root.extend(part(
                    &SOTO,
                    soto.position,
                    tilted,
                    IVec3::splat(0x2000 - 800 * soto.age),
                    inverse(400 * soto.age),
                ));
            }
            soto.age += 1;
        }
        self.sotos.retain(|soto| soto.age < 10);
        for riser in &mut self.risers {
            root.push(continued(
                sprite_at(
                    RISING,
                    RISING_PALETTE,
                    riser.position,
                    0x4000,
                    SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(riser.age),
                        ticks: 1,
                    },
                ),
                riser.key,
            ));
            riser.position += riser.velocity;
            riser.age += 1;
        }
        // The rising sprites end after the 8 `BAKU2` groups.
        self.risers.retain(|riser| riser.age < 8);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operation) in branches {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?
                && self.sotos.is_empty()
                && self.risers.is_empty(),
        ))
    }
}
