//! Defines SANDER's marching lightning, ground sparks, smoke and electric hits.
//!
//! Thunder Kiss, Scissor Spark and Swift Bolt play
//! this effect. [`Sander`] darkens the arena and runs a branch for each result
//! recipient, starting four ticks apart. Each branch moves a ground emitter from
//! below the acting enemy toward the recipient in tenths of the distance. Every
//! emitter step strikes a bolt from the source down to the emitter.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points. |
//! | 0..=13 | Strikes a four-tick bolt and a shrinking ground flash at emitter step `age`; even ages also throw a bouncing spark. |
//! | 11 | Fans twelve sparks up from the ground below the recipient. |
//! | 11..=13 | Starts two smoke clouds around the recipient and plays the impact sound. |
//! | 12, 16, 20 | Starts a growing, spinning shock mesh 6 world units from the recipient. |
//! | 28..=34 | Starts an electric sprite and a hit sprite near the recipient each tick. |
//! | 30 | Reveals the recipient's result. |
//! | 60 | Ends the branch; the root returns after the last branch ends. |
//!
//! The arena fades toward black weight `(0x0c00 >> 4) / 255 = 192 / 255` over ten
//! ticks at birth and back over ten ticks after the last branch ends.
//!
//! The spark fan and the electric and hit sprites are actor-pool children of
//! branch ages 10 and 27..=33, so they draw from the following tick.
//!
//! # Lightning
//!
//! The source is the acting enemy's attachment selector 9. The ground emitter
//! starts below the source and moves by `trunc((target - source) / 10)` in
//! native X and Z after each strike. The bolt is a sheet in the native
//! direction basis of the emitter-minus-source vector, turned by Euler Y
//! `-0x400`, so it lies in the vertical plane through both points. Its texel X
//! extent of `248 * 8` native units scales by `trunc(distance * 0x1000 / 2000)`
//! in Q12 and its Y extent by `0x2000`. A bouncing spark starts at the moved
//! emitter with native velocity `(cos a * 100 >> 12, -100 - random % 200,
//! sin a * 100 >> 12)`. After each draw it moves, reflects a positive native
//! Y to zero with a negated Y velocity, then gains 20 native units of Y
//! velocity.
//!
//! # Differences
//!
//! - The game leaves a bouncing spark's roll word uninitialized; the definition
//!   starts it at a random angle. Category: uninitialized values.

use crate::native::{native_vec, velocity_vec, world, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, from_native_matrix, spin_rate};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        MeshTexture, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteSample,
        SpriteScale, SpriteTrack, TextureAssetId, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use crate::{direction_basis, sprite_euler};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2, sync::Arc};

/// Declares SANDER's meshes, bolt strip and textures, sprite banks and its dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static SANDER: EffectScript = EffectScript {
    name: "sander",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        // The flash texture lives in the common battle directory.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                FLASH.0,
                "ff7/data/battle/special/sander/geki1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                SHOCK.0,
                "ff7/data/battle/special/sander/baku11.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // A bolt record is 248 by 64 texels, drawn 8 native units per texel, at
        // Y scale 0x2000: 64 * 8 * 2 = 1024 native units high. The span stretches X.
        EffectAsset::Quad(QuadSource {
            asset: BOLT,
            size: Vec2::new(1.0, 1024.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::new(248.0 / 256.0, 64.0 / 256.0),
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        // Packed palette rows 480 give row 0 on both bolt pages.
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/special/sander/thunde00.tex",
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(1),
            texture: "ff7/data/battle/special/sander/thunde01.tex",
            palette: 0,
        }),
        // Packed palette rows 481 give row 1.
        sprite(
            FRAGMENT,
            "ff7/data/battle/special/sander/hahen.s",
            PAGE2,
            20,
            FRAGMENT_PALETTE,
        ),
        // Packed palette rows 484 give row 4.
        sprite(
            SPARK,
            "ff7/data/battle/special/sander/hibana.s",
            PAGE2,
            8,
            SPARK_PALETTE,
        ),
        // Packed palette rows 487 give row 7. The cloud holds its last group.
        EffectAsset::Sprite(SpriteSource {
            palette: SMOKE_PALETTE,
            ..SpriteSource::new(
                SMOKE.0,
                "ff7/data/battle/special/sander/kemu11.s",
                SpriteTextures::Single(PAGE3),
                SpriteFrames::Indices(&[
                    0, 1, 2, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
                ]),
                EffectBlend::Additive,
            )
        }),
        // Packed palette rows 483 give row 3.
        sprite(
            SpriteAssetId(HIT[0].0),
            "ff7/data/battle/special/sander/hit11.s",
            PAGE2,
            8,
            HIT_PALETTE,
        ),
        sprite(
            SpriteAssetId(HIT[1].0),
            "ff7/data/battle/special/sander/hit12.s",
            PAGE2,
            8,
            HIT_PALETTE,
        ),
        // Packed palette rows 485 give row 5.
        sprite(
            SpriteAssetId(ELECTRIC[0].0),
            "ff7/data/battle/special/sander/elec1.s",
            PAGE3,
            8,
            ELECTRIC_PALETTE,
        ),
        sprite(
            SpriteAssetId(ELECTRIC[1].0),
            "ff7/data/battle/special/sander/elec2.s",
            PAGE3,
            8,
            ELECTRIC_PALETTE,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares the sprite table at VFS path `table`, displaying its first `groups` groups in order.
const fn sprite(
    asset: SpriteAssetId,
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

/// Plays the arena fade and recipient-spaced lightning, impacts and result reveals.
#[derive(Clone)]
struct Sander {
    /// Emitter paths of the started branches, keyed by recipient index.
    paths: Vec<(usize, Emitter)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Sander = Sander { paths: Vec::new() };

/// Holds a recipient branch's native source point and emitter step.
#[derive(Clone)]
struct Emitter {
    /// Native source point: the acting enemy's attachment selector 9.
    source: Vec3,
    /// Native X/Z emitter step per tick: `trunc((target - source) / 10)`; Y is zero.
    step: Vec3,
}

impl Emitter {
    /// Returns the native emitter offset from the ground point below the source after `moves` steps.
    fn offset(&self, moves: u32) -> Vec3 {
        self.step * moves as f32
    }
}

/// Identifies the world-aligned frame on the ground below the source.
const GROUND: usize = 0;

/// Identifies the shrinking ground flash mesh.
const FLASH: MeshAssetId = MeshAssetId(0);
/// Identifies the growing shock mesh.
const SHOCK: MeshAssetId = MeshAssetId(1);
/// Identifies the bolt strip.
const BOLT: MeshAssetId = MeshAssetId(2);

/// Identifies the bouncing spark bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(0);
/// Identifies the upward spark fan bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);
/// Identifies the smoke cloud bank.
const SMOKE: SpriteAssetId = SpriteAssetId(2);
/// Identifies the two hit banks.
const HIT: [SpriteAssetId; 2] = [SpriteAssetId(3), SpriteAssetId(4)];
/// Identifies the two electric banks.
const ELECTRIC: [SpriteAssetId; 2] = [SpriteAssetId(5), SpriteAssetId(6)];

/// Selects the bouncing spark palette row.
const FRAGMENT_PALETTE: u8 = 1;
/// Selects the spark fan palette row.
const SPARK_PALETTE: u8 = 4;
/// Selects the smoke palette row.
const SMOKE_PALETTE: u8 = 7;
/// Selects the hit palette row.
const HIT_PALETTE: u8 = 3;
/// Selects the electric palette row.
const ELECTRIC_PALETTE: u8 = 5;

/// Defines the texture page of the sparks and hits.
const PAGE2: &str = "ff7/data/battle/special/sander/thunde02.tex";
/// Defines the texture page of the smoke and electric sprites.
const PAGE3: &str = "ff7/data/battle/thunde03.tex";

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 60;

/// Defines the number of emitter steps, one per tick from branch age zero.
const STEPS: u32 = 14;

/// Defines the duration of a bolt and its ground flash in battle frames.
const STRIKE_TICKS: u16 = 4;

/// Defines the arena fade ramp duration in battle frames.
const FADE_TICKS: u32 = 10;

/// Defines the arena fade's black weight for the Q12 stage fade `0x0c00`.
const FADE_WEIGHT: f32 = color::stage_weight(0x0c00);

/// Defines the ground flash's local pose before the heading turn.
///
/// Native Euler `(0x400, -0x400, 0)` converts to Bevy X `+PI/2` and Y `+PI/2`,
/// applied X first: `Ry(PI/2) * Rx(PI/2) = (0.5, 0.5, -0.5, 0.5)`.
const FLASH_POSE: Quat = Quat::from_xyzw(0.5, 0.5, -0.5, 0.5);

/// Defines the saved recipient anchor slot.
const RECIPIENT: usize = 1;

/// Defines a bouncing spark's draw count.
const FRAGMENT_TICKS: usize = 15;

impl EffectBehavior for Sander {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            // The fade returns ten ticks after the last branch ends.
            let end = 4 * context.recipients.saturating_sub(1) as u32 + BRANCH_TICKS;
            let samples = (0..end + FADE_TICKS)
                .map(|age| {
                    let rise = age.min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = 1.0 - age.saturating_sub(end) as f32 / FADE_TICKS as f32;
                    FADE_WEIGHT * rise.min(fall)
                })
                .collect();
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x119,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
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
                if let Some((source, target)) = source.zip(target) {
                    let (source, target) = (native_vec(source), native_vec(target));
                    let step = ((target - source) / 10.0).trunc() * Vec3::new(1.0, 0.0, 1.0);
                    self.paths.push((recipient, Emitter { source, step }));
                }
            }
            let emitter = self
                .paths
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, emitter)| emitter.clone());
            let fragment = (age < STEPS && age % 2 == 0).then(|| fragment_path(context));
            let smoke = (11..14).contains(&age).then(|| smoke_offsets(context));
            let hits = (28..35).contains(&age).then(|| hit_offsets(context));
            let spokes: Vec<f32> = if age == 11 {
                (0..12)
                    .map(|_| -(context.random.random_range(0..1024) as f32))
                    .collect()
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(GROUND),
                    origin: EffectAnchor::source(PointSelection::Attachment(9))
                        .unshifted()
                        .ground(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                // The recipient uses its target selector.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(RECIPIENT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if let Some(emitter) = emitter.as_ref().filter(|_| age < STEPS) {
                strike(&mut branch, age, emitter)?;
                if let Some(path) = fragment {
                    branch.start(path.operation(emitter.offset(age + 1)))?;
                }
            }
            for (index, theta) in spokes.into_iter().enumerate() {
                branch.start(spoke(index, theta))?;
            }
            if let Some(smoke) = smoke {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x7c,
                    EffectAnchor::saved(RECIPIENT),
                )))?;
                for offset in smoke {
                    branch.start(smoke_cloud(offset))?;
                }
            }
            if matches!(age, 12 | 16 | 20) {
                branch.start(shock((age - 12) / 4))?;
            }
            if let Some([electric, hit]) = hits {
                branch.start(hit_sprite(electric, &ELECTRIC, ELECTRIC_PALETTE))?;
                branch.start(hit_sprite(hit, &HIT, HIT_PALETTE))?;
            }
            if age == 30 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Samples two smoke offsets in Bevy world units from the ground below the recipient.
///
/// Native X/Z use `random % 1600 - 800` and native Y uses `-(random % 500)`,
/// converted at 0.01 with Y upward.
fn smoke_offsets(context: &mut EffectContext) -> [Vec3; 2] {
    [0, 1].map(|_| {
        let x = context.random.random_range(0..1600) - 800;
        let y = context.random.random_range(0..500);
        let z = context.random.random_range(0..1600) - 800;
        world(IVec3::new(x, -y, z))
    })
}

/// Samples the electric and hit sprite offsets and bank indices for a tick.
///
/// Native X/Z use `random % 1200 - 600` and native Y adds `-200 - random % 500`
/// to the recipient point, converted at 0.01 with Y upward.
fn hit_offsets(context: &mut EffectContext) -> [(Vec3, usize); 2] {
    [0, 1].map(|_| {
        let x = context.random.random_range(0..1200) - 600;
        let y = 200 + context.random.random_range(0..500);
        let z = context.random.random_range(0..1200) - 600;
        let bank = context.random.random_range(0..2);
        (world(IVec3::new(x, -y, z)), bank)
    })
}

/// Starts the bolt and ground flash of emitter step `step`.
///
/// The emitter sits on the ground `step` native steps from the point below the
/// source, so steps 11..=13 pass beyond the recipient.
fn strike(branch: &mut Branch<'_>, step: u32, emitter: &Emitter) -> Result<()> {
    let offset = emitter.offset(step);
    // Groups 3..=6 cycle with the step: group 3 is the last band of the first
    // page, groups 4..=6 the first three bands of the second page.
    let group = 3 + step % 4;
    let (texture, band) = if group == 3 { (0, 3) } else { (1, group - 4) };
    // The bolt direction joins the source to the emitter on the ground, narrowed to 16-bit words.
    let ground = Vec3::new(emitter.source.x, 0.0, emitter.source.z) + offset;
    let difference = (ground - emitter.source).as_ivec3().as_i16vec3().as_vec3();
    if let Some(basis) = direction_basis(difference) {
        let distance = difference.length().floor();
        // The texel X extent 248 * 8 = 1984 native units scales by trunc(distance * 0x1000 / 2000) / 0x1000.
        let length = 1984.0 * (distance * 4096.0 / 2000.0).trunc() / 4096.0 * BATTLE_SCALE;
        // The native sheet turns by Euler Y -0x400 in the basis; the turn reverses in Bevy axes.
        let rotation = from_native_matrix(&basis) * Quat::from_rotation_y(FRAC_PI_2);
        let scale = Vec3::new(length, 1.0, 1.0);
        // Native RGB `128 - 32 * age` modulates the bolt texture.
        let samples: Arc<[MeshSample]> = (0..STRIKE_TICKS)
            .map(|age| MeshSample {
                transform: Transform {
                    // The quad spans local X -0.5..0.5; the sheet starts at the source.
                    translation: rotation * (scale * Vec3::new(0.5, 0.0, 0.0)),
                    rotation,
                    scale,
                },
                display_mix: color::keep(color::modulation(128 - 32 * i32::from(age))),
                texture_offset: Vec2::new(0.0, band as f32 * 64.0 / 256.0),
                ..MeshSample::IDENTITY
            })
            .collect();
        branch.start(EffectOperation::Mesh(MeshRecipe {
            texture: MeshTexture::Image(TextureAssetId(texture)),
            anchor: EffectAnchor::source(PointSelection::Attachment(9)).unshifted(),
            mesh: BOLT,
            animation: MeshAnimation::Samples(samples),
            ..MeshRecipe::DEFAULT
        }))?;
    }
    // The flash faces along the emitter's X/Z step; Bevy negates native Z.
    let heading = Vec3::new(emitter.step.x, 0.0, -emitter.step.z)
        .try_normalize()
        .map_or(Quat::IDENTITY, |direction| {
            Quat::from_rotation_arc(Vec3::NEG_Z, direction)
        });
    // Native Q12 scale 0x1000 - 0x200 * age and control 96 - 24 * age.
    let flash = |scale: f32, control: i32| MeshSample {
        transform: Transform {
            rotation: heading * FLASH_POSE,
            scale: Vec3::splat(scale),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::modulation(control)),
        ..MeshSample::IDENTITY
    };
    branch.start(EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(GROUND, world_vec(offset)).unshifted(),
        mesh: FLASH,
        animation: MeshAnimation::Tween {
            ticks: STRIKE_TICKS,
            from: flash(1.0, 96),
            to: flash(0.625, 24),
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    }))
}

/// Holds a bouncing spark's native path and its fixed group.
struct FragmentPath {
    /// Native offsets from the birth point, one per draw.
    points: Vec<Vec3>,
    /// Fixed sprite group in `4..20`.
    group: usize,
}

/// Samples a bouncing spark's launch and integrates its native path.
///
/// After each draw the spark moves, reflects a positive native Y to zero with a
/// negated Y velocity, then gains 20 native units of Y velocity.
fn fragment_path(context: &mut EffectContext) -> FragmentPath {
    let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    // Q12 products shift right by 12, which rounds toward negative infinity.
    let mut velocity = Vec3::new(
        (angle.cos() * 100.0).floor(),
        -100.0 - context.random.random_range(0..200) as f32,
        (angle.sin() * 100.0).floor(),
    );
    let group = 4 + context.random.random_range(0..16);
    let mut position = Vec3::ZERO;
    let mut points = Vec::with_capacity(FRAGMENT_TICKS);
    for _ in 0..FRAGMENT_TICKS {
        points.push(position);
        position += velocity;
        if position.y > 0.0 {
            position.y = 0.0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20.0;
    }
    FragmentPath { points, group }
}

impl FragmentPath {
    /// Builds the spark at native emitter offset `offset` from the ground point below the source.
    fn operation(&self, offset: Vec3) -> EffectOperation {
        let path: Arc<[Vec3]> = self.points.iter().map(|point| world_vec(*point)).collect();
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::frame(GROUND, world_vec(offset)).unshifted(),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(self.group),
                    ticks: FRAGMENT_TICKS as u16,
                },
                // Native Q12 scale 0x2000 is 2.0.
                scale: SpriteScale::uniform(2.0),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Random,
                    // Native view Y reverses, so roll +0x200 per tick turns negative.
                    speed: -angular_rate(0x200 as f32),
                },
                // Native RGB 128 through age 7, then (15 - age) * 16 to 16 at age 14.
                color: SpriteColor::Fade {
                    from: Vec4::ONE,
                    to: Vec3::splat(color::modulation(16)).extend(1.0),
                    start: 7,
                    end: 14,
                },
                assets: SpriteChoice::Fixed(FRAGMENT),
                palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
                ..SpriteRecipe::DEFAULT
            },
            count: 1,
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path),
            ..ParticleRecipe::DEFAULT
        })
    }
}

/// Defines the upward spark `index` of the fan below the recipient.
///
/// `theta` is the native launch angle in `-1023..=0` of 4096 per turn. The
/// native local velocity `(cos * 160, sin * 160, 0)` turns by `index * 0x100`
/// about native Y; Bevy negates Y and Z at 0.01 * 30 world units/s.
fn spoke(index: usize, theta: f32) -> EffectOperation {
    let angle = theta * Angle::RADIANS_PER_UNIT;
    let turn = index as f32 * 256.0 * Angle::RADIANS_PER_UNIT;
    let horizontal = angle.cos() * 160.0;
    let native = Vec3::new(
        horizontal * turn.cos(),
        angle.sin() * 160.0,
        -horizontal * turn.sin(),
    );
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT).ground().unshifted(),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 8,
            },
            // Native Q12 scale 0x6000 is 6.0.
            scale: SpriteScale::uniform(6.0),
            // The native sheet turns by Euler (0, index * 0x100, theta + 0x400) in world axes,
            // so the texture top points along the launch velocity.
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                angles: VectorSpread::Fixed {
                    value: sprite_euler(Vec3::new(0.0, index as f32 * 256.0, theta + 1024.0)),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            // Native RGB 128 - 16 * age ends at 16 on age 7.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 0,
                end: 7,
            },
            assets: SpriteChoice::Fixed(SPARK),
            palettes: SpriteChoice::Fixed(SPARK_PALETTE),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed {
                value: velocity_vec(native),
            },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Defines a growing smoke cloud at `offset` world units from the ground below the recipient.
fn smoke_cloud(offset: Vec3) -> EffectOperation {
    // Native Q12 scale 0x2000 + 0xc0 * age: 1 + age * 192 / 8192 times the birth scale.
    let samples: Arc<[SpriteSample]> = (0..24)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(1.0 + age as f32 * 192.0 / 8192.0),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT).ground().unshifted(),
            scale: SpriteScale::uniform(2.0),
            // Native RGB 96 - 4 * age ends at 4 on age 23.
            color: SpriteColor::Fade {
                from: Vec3::splat(color::modulation(96)).extend(1.0),
                to: Vec3::splat(color::modulation(4)).extend(1.0),
                start: 0,
                end: 23,
            },
            assets: SpriteChoice::Fixed(SMOKE),
            palettes: SpriteChoice::Fixed(SMOKE_PALETTE),
            track: Some(Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                samples,
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            })),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Defines shock mesh `index` of three on a 600-unit native circle around the recipient.
///
/// Native angles `0`, `1365` and `2730` of 4096 per turn place the meshes at
/// the native offset `(sin * 600 >> 12, 0, cos * 600 >> 12)` on the ground;
/// Bevy negates native Z at 0.01 world units per native unit.
fn shock(index: u32) -> EffectOperation {
    let angle = (index * 1365) as f32 * Angle::RADIANS_PER_UNIT;
    let offset = world_vec(Vec3::new(
        (angle.sin() * 600.0).floor(),
        0.0,
        (angle.cos() * 600.0).floor(),
    ));
    // Native X/Z scale 0x3000 + 0x100 * age, Y scale 0x2000 + 0x100 * age and
    // control 128 - 4 * age, ending at age 29.
    let pose = |age: f32| MeshSample {
        transform: Transform {
            translation: offset,
            scale: Vec3::new(3.0, 2.0, 3.0) + Vec3::splat(age * Q12(256).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::modulation(128 - 4 * age as i32)),
        ..MeshSample::IDENTITY
    };
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(RECIPIENT).ground(),
        // Native Y turns by 64 per tick.
        spin: spin_rate(IVec3::new(0, 64, 0)),
        mesh: SHOCK,
        animation: MeshAnimation::Tween {
            ticks: 30,
            from: pose(0.0),
            to: pose(29.0),
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    })
}

/// Defines a sprite of `banks[bank]` at `offset` world units from the recipient point.
fn hit_sprite(
    (offset, bank): (Vec3, usize),
    banks: &[SpriteAssetId; 2],
    palette: u8,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(RECIPIENT).unshifted(),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            assets: SpriteChoice::Fixed(banks[bank % 2]),
            palettes: SpriteChoice::Fixed(palette),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
