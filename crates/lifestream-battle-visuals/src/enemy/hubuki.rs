//! Defines HUBUKI's snowstorm: screen snow, a wind cone and ice shards in a darkened, hidden arena.
//!
//! Snowstorm and Cold Breath play [`HUBUKI`](crate::enemy::hubuki::HUBUKI). [`Hubuki`] runs a
//! branch for each result recipient, starting four ticks apart. The root darkens the arena and
//! hides the stage while the first branch runs.
//!
//! # Root timeline
//!
//! | Root age | Operations |
//! | --- | --- |
//! | 0 | Mixes the arena toward black: stage fade `0x1000` over 5 ticks. |
//! | 8..=63 | Hides the stage behind a black backdrop. |
//! | 64 | Shows the stage and returns the stage fade to zero over 10 ticks. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the screen snow for 50 ticks and the `HUBUKI1` wind cone for 30 ticks. |
//! | 8 | Starts the `KEMU1` smoke for 45 ticks and plays sound `0xb0` at the stereo center. |
//! | 15, 20, 25 | Starts a `KOURI4` ice shard for 20 ticks. |
//! | 43..=49 | Starts two `BAKU1` hit sprites each tick near the recipient. |
//! | 45 | Reveals the recipient's result and plays sound `0x95` at the recipient. |
//! | 65 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Screen snow
//!
//! 400 flakes draw as additive gray squares of 2 window pixels in the
//! `640 x 320` bounds: a window pixel is half a logical viewport pixel. The
//! flakes keep their screen positions while the camera moves. All branches
//! use the same flakes:
//!
//! - Each branch start puts every flake at a new random position.
//! - Each branch's renderer draws every flake on its ages `0..50`, then moves
//!   it by 2 window pixels (even flakes) or 4 (odd flakes) in X and Y,
//!   wrapped to the bounds. Renderers run in recipient order, so overlapping
//!   renderers draw each flake at several positions per tick.
//! - The renderers step one intensity `I` that starts at 0: after its draw,
//!   a renderer adds 1 on its ages 0..=7 and subtracts 1 on its ages
//!   43..=49. A draw uses the gray `byte(16 * I) / 255`, so an intensity of
//!   16 or more from overlapping renderers wraps the byte.
//!
//! # Wind cone
//!
//! Each branch start replaces the shared direction basis and heading `h`
//! with those of the vector from the source to its recipient's attachment 0.
//! Existing cones turn with the new basis from that tick.
//!
//! The cone sits at the acting actor's attachment 8, saved on branch age 0.
//! It turns by the shared direction basis, times native Euler
//! `(-0x400, 0x80 * a, 0)` of the `Rx * Ry * Rz` builder. Its Q12 scale is
//! `24000 - 800 * a` in X and Z and `trunc(|d| * 0x1500 / 0xaf0)` in Y for
//! the branch's native distance `|d|` from the source to the recipient. Its
//! control word `6 * a` doubles to the color byte below 128 and selects 255
//! above, so the cone brightens from black to full over 22 ticks.
//!
//! # Ice shards and sprites
//!
//! A shard starts at the recipient's attachment 0, saved on branch age 0,
//! plus native `(-10 v.x, 400, -10 v.z)`, where `v = (sin(h + 0x800), cos(h + 0x800)) * 60 >> 12`
//! for the shared heading `h` on the shard's birth tick. It draws, then
//! moves by `(v.x, 40, v.z)` on each tick. Its uniform Q12 scale is
//! `480 * a`; its control word is 0 through age 12 and
//! `0x1000 - 0x200 * (20 - a)` after, which darkens it by `(word >> 4) / 255`.
//!
//! The smoke draws `KEMU1` group 0 at the camera-local native point
//! `(-100 + 4 a, -100 + 4 a, 2000)` at Q12 scale `0xc00` and gray byte
//! `byte(16 * J)`, which doubles below 128 and selects 255 from 128 on. The smokes of all branches step one
//! intensity `J` as the renderers step `I`, adding on ages 0..=7 and
//! subtracting on ages 38..=44.
//! Hit sprites draw the `BAKU1` groups at the recipient's attachment 0 plus
//! independent native offsets in `[-500, 499]`.
//!
//! # Packed color
//!
//! The shards set a black [packed color](crate#packed-color) before they draw,
//! so the cone darkens by its control byte.
//!
//! # Differences
//!
//! - The order of a branch start relative to the renderers and cones of the
//!   same tick is not fixed by the original's callback pool. The definition
//!   reseeds the flakes and replaces the direction before every draw of that
//!   tick (undetermined order).
//! - The hit sprites are children of the actor pool, which runs them from the
//!   next tick; the definition starts them one tick later than the owner's
//!   ages 42..=48.

use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        Polygon, PolygonBlend, PolygonRecipe, PolygonShape, PolygonSpace, PolygonVertex,
        RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use super::super::direction_basis;
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const SMOKE_SOUND: u16 = 0xb0;

/// Declares HUBUKI's meshes, sprite banks and dispatch entry.
pub(crate) static HUBUKI: EffectScript = EffectScript {
    name: "hubuki",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                WIND.0,
                "ff7/data/battle/special/hubuki/hubuki1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The bundle names `KOURI4`, which only the battle root holds.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                SHARD.0,
                "ff7/data/battle/kouri4.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/special/hubuki/kemu1.s",
            SpriteTextures::Single("ff7/data/battle/special/hubuki/kemu1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/hubuki/baku1.s",
            SpriteTextures::Single("ff7/data/battle/special/hubuki/baku1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&OWNER),
};

/// Starts the behavior with no saved directions.
static OWNER: Hubuki = Hubuki {
    directions: Vec::new(),
};

/// Identifies the `HUBUKI1` wind cone.
const WIND: MeshAssetId = MeshAssetId(0);
/// Identifies the `KOURI4` ice shard.
const SHARD: MeshAssetId = MeshAssetId(1);
/// Identifies the `KEMU1` smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `BAKU1` hit bank.
const HIT: SpriteAssetId = SpriteAssetId(3);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 65;

/// Defines the root age at which the stage hides.
const HIDE_AGE: u32 = 8;

/// Defines the root age at which the stage shows and the fade returns.
const SHOW_AGE: u32 = 64;

/// Defines the number of snow flakes.
const FLAKES: usize = 400;

/// Defines the snow duration in battle frames.
const SNOW_TICKS: i32 = 50;

/// Defines the snow bounds in window pixels, two per logical viewport pixel.
const SNOW_BOUNDS: IVec2 = IVec2::new(640, 320);

/// Defines the smoke duration in battle frames.
const SMOKE_TICKS: i32 = 45;

/// Defines the branch age at which the smoke starts.
const SMOKE_AGE: i32 = 8;

/// Defines the wind cone duration in battle frames.
const WIND_TICKS: i32 = 30;

/// Defines the branch interval in battle frames, matching [`SPACING`].
const INTERVAL: i32 = 4;

/// Identifies the captured source point of a branch.
const SOURCE_SLOT: AnchorSlot = AnchorSlot(0);

/// Identifies the captured recipient point of a branch.
const TARGET_SLOT: AnchorSlot = AnchorSlot(1);

/// Limits the polygons of a snow pool operation.
const POOL_POLYGONS: usize = 2048;

/// Plays recipient-spaced snowstorms in a darkened arena.
///
/// Action bindings must supply the acting actor's attachment 8 and each
/// recipient's attachment 0.
#[derive(Clone)]
struct Hubuki {
    /// Directions saved on the branch age 0 of each started branch, in recipient order.
    directions: Vec<Direction>,
}

/// Holds the source-to-recipient direction that a branch saves on its age 0.
#[derive(Clone)]
struct Direction {
    /// Native direction basis of the vector from the source to the recipient.
    basis: Mat3,
    /// Native heading from the source toward the recipient, in `0x1000` units per turn.
    heading: i32,
    /// Native distance from the source to the recipient, truncated to an integer.
    length: i32,
}

impl EffectBehavior for Hubuki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut root = Vec::new();
        if age == 0 {
            root.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, 5, SHOW_AGE, 10, RampTop::Peak)
                            .weights(SHOW_AGE + 11),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
            root.extend(snow(context));
        }
        if age == HIDE_AGE {
            root.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![1.0; (SHOW_AGE - HIDE_AGE) as usize]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Backdrop {
                    extent: ArenaTarget::VIEWPORT,
                    depth: None,
                },
            });
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(root)?;
        let ages = context.recipient_ages(&SPACING)?;
        // A branch that starts on this tick replaces the shared direction for every branch.
        let rebase = ages.iter().any(|(_, age)| *age == 0);
        for (recipient, age) in &ages {
            if *age == 0 {
                let direction = direction(context, *recipient)?;
                self.directions.push(direction);
            }
        }
        let shared = self
            .directions
            .last()
            .cloned()
            .context("hubuki requires a started branch")?;
        // Wind segments end where the next branch replaces the shared direction.
        let until = if self.directions.len() < context.recipients {
            INTERVAL
        } else {
            WIND_TICKS
        };
        let smoke_bytes = shared_bytes(context.recipients, SMOKE_TICKS, 37);
        for (recipient, age) in ages {
            let own = self
                .directions
                .get(recipient)
                .cloned()
                .context("hubuki requires the branch's saved direction")?;
            let age = age as i32;
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: SOURCE_SLOT,
                    anchor: EffectAnchor::source(PointSelection::Attachment(8)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: TARGET_SLOT,
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            if rebase && age < WIND_TICKS {
                operations.push(wind(&shared.basis, own.length, age, until));
            }
            match age {
                SMOKE_AGE => {
                    let bytes = smoke_bytes
                        .get(recipient)
                        .context("hubuki requires the branch's smoke intensity")?;
                    operations.push(smoke(bytes));
                    operations.push(EffectOperation::sound(SoundRecipe::center(SMOKE_SOUND)));
                }
                15 | 20 | 25 => operations.push(shard(shared.heading)),
                45 => {
                    operations.push(EffectOperation::RevealRecipient);
                    operations.push(EffectOperation::sound(SoundRecipe::at(
                        0x95,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )));
                }
                _ => {}
            }
            if (43..50).contains(&age) {
                operations.push(hit());
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns each branch's draw bytes of an intensity counter that all branches step.
///
/// The worker of branch `k` draws on its ages `0..ticks` and starts `4k`
/// ticks after the first worker. Workers run in recipient order within a tick. A
/// worker draws the low byte of `16 * I`, then adds 1 on its ages below 8 and
/// subtracts 1 on its ages above `fall`. The counter starts at zero, so
/// overlapping workers raise it past 15 and the byte wraps.
fn shared_bytes(branches: usize, ticks: i32, fall: i32) -> Vec<Vec<u8>> {
    let mut bytes = vec![Vec::with_capacity(ticks as usize); branches];
    let mut intensity: i32 = 0;
    // The recipient count is bounded by 4096, so branch starts fit in i32.
    let end = (branches as i32 - 1) * INTERVAL + ticks;
    for tick in 0..end {
        for (branch, draws) in bytes.iter_mut().enumerate() {
            let age = tick - branch as i32 * INTERVAL;
            if !(0..ticks).contains(&age) {
                continue;
            }
            draws.push((intensity * 16) as u8);
            if age < 8 {
                intensity += 1;
            }
            if age > fall {
                intensity -= 1;
            }
        }
    }
    bytes
}

/// Builds the screen snow of every branch as pools of unwrapped flake runs.
///
/// The 400 flakes are common to all branches. Each branch start reseeds them,
/// and each branch's renderer draws every flake on its ages `0..50` and then
/// moves it, so overlapping renderers draw the flakes at several positions
/// and move them more than once per tick.
fn snow(context: &mut EffectContext) -> Vec<EffectOperation> {
    let branches = context.recipients;
    let bytes = shared_bytes(branches, SNOW_TICKS, 42);
    let mut flakes = vec![IVec2::ZERO; FLAKES];
    // Open runs per branch renderer and flake: start tick, frames and last position.
    let mut runs: Vec<Vec<Option<(u16, Vec<PolygonShape>, IVec2)>>> =
        vec![vec![None; FLAKES]; branches];
    let mut polygons = Vec::new();
    let mut close = |run: &mut Option<(u16, Vec<PolygonShape>, IVec2)>| {
        if let Some((delay, frames, _)) = run.take() {
            polygons.push(Polygon {
                delay,
                frames: frames.into(),
            });
        }
    };
    // The recipient count is bounded by 4096, so branch starts fit in i32.
    let end = (branches as i32 - 1) * INTERVAL + SNOW_TICKS;
    for tick in 0..end {
        if tick % INTERVAL == 0 && ((tick / INTERVAL) as usize) < branches {
            for flake in flakes.iter_mut() {
                *flake = IVec2::new(
                    context.random.random_range(0..SNOW_BOUNDS.x),
                    context.random.random_range(0..SNOW_BOUNDS.y),
                );
            }
            runs.iter_mut().flatten().for_each(&mut close);
        }
        for (branch, (renderer, draws)) in runs.iter_mut().zip(&bytes).enumerate() {
            let age = tick - branch as i32 * INTERVAL;
            let Some(byte) = usize::try_from(age).ok().and_then(|age| draws.get(age)) else {
                renderer.iter_mut().for_each(&mut close);
                continue;
            };
            let gray = Vec3::splat(color::flat(i32::from(*byte)));
            for (index, (flake, run)) in flakes.iter_mut().zip(renderer.iter_mut()).enumerate() {
                // A wrapped flake starts a new run, so it does not slide across the screen.
                if run
                    .as_ref()
                    .is_some_and(|(_, _, last)| flake.cmplt(*last).any())
                {
                    close(run);
                }
                let (_, frames, last) =
                    run.get_or_insert_with(|| (tick as u16, Vec::new(), *flake));
                frames.push(flake_quad(*flake, gray));
                *last = *flake;
                let speed = if index % 2 == 0 { 2 } else { 4 };
                *flake = (*flake + IVec2::splat(speed)) % SNOW_BOUNDS;
            }
        }
    }
    runs.iter_mut().flatten().for_each(&mut close);
    polygons
        .chunks(POOL_POLYGONS)
        .map(|chunk| {
            EffectOperation::Polygons(PolygonRecipe {
                space: PolygonSpace::View,
                polygons: chunk.to_vec().into(),
                blend: PolygonBlend::Additive,
                depth: ModelDepth::Overlay,
                distance: None,
            })
        })
        .collect()
}

/// Builds a flake square at window pixel `position`.
///
/// Window pixels halve to logical viewport pixels, measured from the
/// viewport center `(160, 120)`; the corners sit on the view axis 1 world
/// unit in front of the camera.
fn flake_quad(position: IVec2, color: Vec3) -> PolygonShape {
    let corner = |x: i32, y: i32| PolygonVertex {
        position: Vec3::new(0.0, 0.0, -1.0),
        offset: Vec2::new(x as f32 / 2.0 - 160.0, y as f32 / 2.0 - 120.0),
        color,
    };
    PolygonShape::Quad([
        corner(position.x, position.y),
        corner(position.x + 2, position.y),
        corner(position.x, position.y + 2),
        corner(position.x + 2, position.y + 2),
    ])
}

/// Returns the direction from the acting actor's attachment 8 to the recipient's attachment 0.
fn direction(context: &EffectContext, recipient: usize) -> Result<Direction> {
    let source = context
        .source
        .as_ref()
        .and_then(|source| source.attachments[8])
        .context("hubuki requires the acting actor's attachment 8")?;
    let target = context
        .recipient_points
        .get(recipient)
        .cloned()
        .flatten()
        .and_then(|target| target.attachments[0])
        .context("hubuki requires the recipient's attachment 0")?;
    let difference = native(target) - native(source);
    let basis = direction_basis(difference.as_vec3())
        .context("hubuki requires a non-vertical source-to-recipient direction")?;
    Ok(Direction {
        basis,
        heading: Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32)).round()
            as i32,
        length: difference.as_vec3().length().floor() as i32,
    })
}

/// Builds the wind cone segment of cone ages `from..from + ticks`, capped at the cone's end.
///
/// `basis` is the shared direction basis and `length` the branch's own
/// native source-to-recipient distance.
fn wind(basis: &Mat3, length: i32, from: i32, ticks: i32) -> EffectOperation {
    let height = Q12(length * 0x1500 / 0xaf0).to_f32();
    let samples: Vec<MeshSample> = (from..(from + ticks).min(WIND_TICKS))
        .map(|age| {
            let width = Q12(24000 - 800 * age).to_f32();
            MeshSample {
                transform: Transform {
                    rotation: from_native_matrix(basis)
                        * euler_xyz(IVec3::new(-0x400, 0x80 * age, 0)),
                    scale: Vec3::new(width, height, width),
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::modulation(6 * age)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(SOURCE_SLOT.0),
        mesh: WIND,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds an ice shard that drifts from behind the saved recipient point toward the source.
///
/// `heading` is the shared native heading in `0x1000` units per turn.
fn shard(heading: i32) -> EffectOperation {
    let step = IVec3::new(
        Trig::F64RoundMasked.sin(Angle(heading + 0x800)).mul(60),
        40,
        Trig::F64RoundMasked.cos(Angle(heading + 0x800)).mul(60),
    );
    let start = IVec3::new(-10 * step.x, 400, -10 * step.z);
    let samples: Vec<MeshSample> = (0..20)
        .map(|age: i32| {
            let control = if age <= 12 {
                0
            } else {
                0x1000 - 0x200 * (20 - age)
            };
            MeshSample {
                transform: Transform {
                    translation: world(start + step * age),
                    scale: Vec3::splat(Q12(480 * age).to_f32()),
                    ..Transform::IDENTITY
                },
                // Control byte `255 - (word >> 4)` scales the mesh colors.
                display_mix: color::keep(color::inverse_level(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(TARGET_SLOT.0),
        mesh: SHARD,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the camera-local smoke sprite with its draw bytes of the shared smoke intensity.
fn smoke(bytes: &[u8]) -> EffectOperation {
    // Native camera-local (x, y, z) is Bevy camera-local (x, -y, -z) * 0.01.
    let samples: Vec<SpriteSample> = (0..SMOKE_TICKS)
        .map(|age| SpriteSample {
            offset: Vec2::new(0.04 * age as f32, -0.04 * age as f32),
            scale: Vec2::ONE,
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    let colors: Vec<Vec4> = bytes
        .iter()
        .map(|byte| {
            let gray = color::modulation(i32::from(*byte));
            Vec4::new(gray, gray, gray, 1.0)
        })
        .collect();
    EffectOperation::Sprite(SpriteRecipe {
        anchor: EffectAnchor::view(Vec3::new(-1.0, 1.0, -20.0)),
        assets: SpriteChoice::Fixed(SMOKE),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: SMOKE_TICKS as u16,
        },
        color: SpriteColor::Track(colors.into()),
        // Native Q12 scale 0xc00 is 0.75.
        scale: SpriteScale::uniform(0.75),
        track: Some(Arc::new(SpriteTrack {
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
            plane: TrackPlane::Camera,
        })),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds two hit sprites near the recipient.
fn hit() -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(HIT),
            ..SpriteRecipe::DEFAULT
        },
        count: 2,
        distribution: ParticleDistribution::Independent {
            // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-5.0, -4.99, -4.99),
                max: Vec3::new(4.99, 5.0, 5.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
