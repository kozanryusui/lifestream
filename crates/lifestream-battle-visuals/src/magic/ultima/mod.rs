//! Defines Ultima, whose sparks, light and turning cylinders fill the view while the screen brightens and the arena goes dark.
//!
//! [`Ultima`] plays in camera axes: the sparks, the light and the cylinders
//! use native view coordinates (X right, Y down, Z forward), which convert to
//! Bevy camera-local `(x, -y, -z) * 0.01`. The screen strips draw in logical
//! viewport pixels.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays the sound group `0x136, 0x137` at the center. |
//! | 0, 1, 2 | Starts 24 sparks each. |
//! | 2..=34 | Draws the `LIGHT_1` light. |
//! | 2..=33 | Draws the fill strips. |
//! | 34..=74 | Draws the two `CYLTEST` cylinders. |
//! | 34..=63 | Draws the erase strips. |
//! | 34..=76 | Hides the stage behind black. |
//! | 34..=86 | Darkens the arena toward black: weight one through age 76, then the fade `0x1000 - (age - 76) * 0x199`. |
//! | 80 | Reveals every result. |
//!
//! # Parts
//!
//! - A spark starts at native view `(0, -30, 0x1000)` and draws 15 ages; its
//!   position adds its velocity after each draw. The first sparks take the
//!   executable velocities, X and Y doubled and Z quadrupled. Later sparks
//!   take X and Y velocities `(random & 0x7f) * 2 - 128` and Z velocity
//!   `(vx & 15) * 4 + 40`. Each spark has the Q12 scale
//!   `0x800 + (random & 0xfff)`; scale bit 3 plays its four `SEFFECT1`
//!   frames in reverse order. A frame lasts four ages.
//! - The light sits at native view `(0, -30, 512)` with the Q12 scale
//!   `18 * min(age, 20)`.
//! - The cylinders sit at native view `(0, -40, 750)` with native Euler
//!   `(0, -500 - step * age, 0)` for steps 10 and 4. Control `0x80` through
//!   age 27, then `0x80 - (age - 28) * 10`, mixes toward black by
//!   `1 - 2 * control / 255`.
//! - The original fill strips cover logical X `0..319` and Y `0..180` in 30
//!   rows of 6 pixels with gray `8 * age` of the strip age. Its erase strips
//!   start at logical Y 90 and run up and down in 30 rows of 3 pixels each.
//!   Erase age `e` skips the `e` rows nearest the center; the other rows ramp
//!   from gray 0 at their inner edge by `max(0x24 - 2 * e, 1)` per row, up to
//!   255. The original keeps the rows below 180 under the menu. The scene here
//!   reaches row 240, so the fill covers Y `0..240` and the 30 lower rows are
//!   5 pixels high; the reveal reaches the top and the bottom on the same
//!   ages. All strips draw additively at the view depth of the original's
//!   screen depth 0.2.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! light and the cylinders mix toward black.
//!
//! # Differences
//!
//! - The first sparks start at a velocity table index that no code sets, so
//!   an earlier value can read past the table. Lifestream starts at index
//!   zero (uninitialized value).
//! - The arena fade keeps its value from an earlier cast until age 34.
//!   Lifestream starts from no fade (state left by an earlier cast).

mod data;

use crate::native::world_vec;
use crate::random::rand15;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleRecipe, Polygon, PolygonRecipe, PolygonShape,
        PolygonSpace, PolygonVertex, RadialSample, SoundRecipe, SoundVoice, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, sync::Arc};

/// Declares the light, the cylinder and the spark atlas.
///
/// The light and the cylinder use descriptor flags `0xb1`, which select
/// additive blending, with multipliers 50 and 75. The sparks read the
/// additive stage-host stream `SEFFECT1` with packed palette word `0x7847`.
pub(crate) static ULTIMA: EffectScript = EffectScript {
    name: "altema",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                LIGHT,
                "ff7/data/battle/magic/altema/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 75.0,
            ..MeshSource::new(
                CYLINDER,
                "ff7/data/battle/cyltest.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -32) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 2.56),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(FORWARD),
                    // U is (age >> 2) * 32 on V row 32.
                    frames: &[
                        [0, 32],
                        [0, 32],
                        [0, 32],
                        [0, 32],
                        [32, 32],
                        [32, 32],
                        [32, 32],
                        [32, 32],
                        [64, 32],
                        [64, 32],
                        [64, 32],
                        [64, 32],
                        [96, 32],
                        [96, 32],
                        [96, 32],
                    ],
                },
                AtlasVariant {
                    asset: SpriteAssetId(REVERSE),
                    // U is ((15 - age) >> 2) * 32 on V row 32.
                    frames: &[
                        [96, 32],
                        [96, 32],
                        [96, 32],
                        [96, 32],
                        [64, 32],
                        [64, 32],
                        [64, 32],
                        [64, 32],
                        [32, 32],
                        [32, 32],
                        [32, 32],
                        [32, 32],
                        [0, 32],
                        [0, 32],
                        [0, 32],
                    ],
                },
            ],
            palettes: &[SPARK_ROW],
        }),
    ],
    entries: &EffectScriptEntry::start(&Ultima),
};

/// Identifies the `LIGHT_1` mesh.
const LIGHT: usize = 0;

/// Identifies the `CYLTEST` mesh.
const CYLINDER: usize = 1;

/// Identifies the spark bank with forward frames.
const FORWARD: usize = 0;

/// Identifies the spark bank with reverse frames.
const REVERSE: usize = 1;

/// Defines the spark palette row.
const SPARK_ROW: u8 = palette_row(0x7847);

/// Defines the number of spark draws.
const SPARK_TICKS: i32 = 15;

/// Defines the age that starts the light and the screen strips.
const SCREEN_AGE: u32 = 2;

/// Defines the strip age that starts the cylinders, hides the stage and darkens the arena.
const DARK_AGE: u32 = 32;

/// Defines the strip age that reveals the results.
const REVEAL_AGE: u32 = 78;

/// Defines the strip age that ends the effect.
const END_AGE: u32 = 84;

/// Defines the view distance of the strips in Bevy units.
///
/// The original draws them at screen depth 0.2 of the battle projection with
/// near plane 250 and far plane 64000. That depth is at view distance
/// `250 / (1 - 0.2 * (64000 - 250) / 64000) = 312.2` native units.
const STRIP_DISTANCE: f32 = 3.122;

/// Defines the height in logical rows of each of the 30 strips below the center row 90.
///
/// The original draws 30 rows of 3 pixels each way from row 90, which ends at
/// row 180 under the menu. The scene here reaches row 240, so the lower rows
/// stretch to `(240 - 90) / 30 = 5` rows and reach the top and the bottom on
/// the same ages.
const LOWER_ROW_HEIGHT: i32 = (240 - 90) / 30;

/// Plays Ultima and reveals every result at age 80.
#[derive(Clone, Copy)]
struct Ultima;

/// Builds a spark with a native view velocity per battle frame and a random scale.
fn spark(velocity: IVec3, random: &mut SmallRng) -> EffectOperation {
    let scale = (rand15(random) & 0xfff) + 0x800;
    let start = Vec3::new(0.0, -30.0, 4096.0);
    let birth = world_vec(start);
    // The track places each draw at its camera-plane offset and moves it along the
    // view axis by the depth change, which keeps the native view position.
    let samples: Arc<[SpriteSample]> = (0..SPARK_TICKS)
        .map(|age| {
            let moved = velocity.as_vec3() * age as f32;
            SpriteSample {
                offset: Vec2::new(moved.x, -moved.y) * BATTLE_SCALE,
                scale: Vec2::ONE,
                roll: 0.0,
                radial: RadialSample::Forward {
                    distance: moved.z * BATTLE_SCALE,
                },
            }
        })
        .collect();
    let asset = if (scale >> 3) & 1 != 0 {
        REVERSE
    } else {
        FORWARD
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            palettes: SpriteChoice::Fixed(SPARK_ROW),
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor::view(birth),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            track: Some(Arc::new(SpriteTrack {
                samples,
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the light in camera axes.
fn light() -> EffectOperation {
    let samples = (0..33)
        .map(|age: i32| MeshSample {
            transform: Transform {
                translation: world_vec(Vec3::new(0.0, -30.0, 512.0)),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(Q12(18 * age.min(20)).to_f32()),
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(LIGHT),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Eye),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a cylinder in camera axes that turns by `step` native angle units per age.
fn cylinder(step: i32) -> EffectOperation {
    let samples = (0..41)
        .map(|age: i32| {
            let control = if age < 28 {
                0x80
            } else {
                0x80 - (age - 28) * 10
            };
            MeshSample {
                transform: Transform {
                    translation: world_vec(Vec3::new(0.0, -40.0, 750.0)),
                    rotation: euler_yxz(IVec3::new(0, -500 - step * age, 0)),
                    scale: Vec3::ONE,
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(CYLINDER),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Eye),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns a strip from logical row `top` to row `bottom` with the gray of each edge.
fn strip(top: i32, bottom: i32, top_gray: i32, bottom_gray: i32) -> Polygon {
    // View-space offsets are logical viewport pixels from the viewport center (160, 120).
    let corner = |x: i32, y: i32, gray: i32| PolygonVertex {
        position: Vec3::new(0.0, 0.0, -STRIP_DISTANCE),
        offset: Vec2::new((x - 160) as f32, (y - 120) as f32),
        color: Vec3::splat(color::flat(gray)),
    };
    Polygon {
        delay: 0,
        frames: Arc::from([PolygonShape::Quad([
            corner(0, top, top_gray),
            corner(319, top, top_gray),
            corner(0, bottom, bottom_gray),
            corner(319, bottom, bottom_gray),
        ])]),
    }
}

/// Returns the strips of screen age `age`, or none when every row is erased.
fn strips(age: u32) -> Vec<Polygon> {
    let age = age as i32;
    let mut polygons = Vec::new();
    if age < DARK_AGE as i32 {
        // The fill gray rises by 8 per update from 0.
        let gray = 8 * age;
        polygons.push(strip(0, 90, gray, gray));
        polygons.push(strip(90, 90 + 30 * LOWER_ROW_HEIGHT, gray, gray));
        return polygons;
    }
    let erase = age - DARK_AGE as i32;
    // The ramp step starts at 0x24 and falls by 2 per update, at least 1.
    let step = (0x24 - 2 * erase).max(1);
    for (index, row) in (erase..30).enumerate() {
        let inner = step * index as i32;
        let outer = step * (index as i32 + 1);
        let center = 90 - 3 * row;
        polygons.push(strip(center - 3, center, outer, inner));
        let center = 90 + LOWER_ROW_HEIGHT * row;
        polygons.push(strip(center, center + LOWER_ROW_HEIGHT, inner, outer));
    }
    polygons
}

/// Holds the stage fade at Q12 `0x1000` and lowers it from age 74 by `0x199` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0 << 16,
    rise_frames: 0,
    hold: 0x1000,
    fall_age: 74,
    fall_from: 0x1000 << 16,
    fall_step: 0x199 << 16,
};

impl EffectBehavior for Ultima {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            // Group mode 0x21 plays group zero, which lists sounds 0x136 and 0x137.
            for sound in [0x136, 0x137] {
                operations.push(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe::center(sound),
                });
            }
            for index in 0..24 {
                let component = |list: usize| -> Result<i32> {
                    let [value] = data::VELOCITIES
                        .get(list)
                        .and_then(|values| values.get(index))
                        .context("Ultima velocity is absent")?;
                    Ok(i32::from(*value))
                };
                let velocity = IVec3::new(component(0)? * 2, component(1)? * 2, component(2)? * 4);
                operations.push(spark(velocity, &mut context.random));
            }
        }
        if (1..=2).contains(&age) {
            for _ in 0..24 {
                let x = (rand15(&mut context.random) & 0x7f) * 2 - 0x80;
                let y = (rand15(&mut context.random) & 0x7f) * 2 - 0x80;
                let velocity = IVec3::new(x, y, (x & 15) * 4 + 40);
                operations.push(spark(velocity, &mut context.random));
            }
        }
        if age == SCREEN_AGE {
            operations.push(light());
        }
        if let Some(screen) = age.checked_sub(SCREEN_AGE) {
            let polygons = strips(screen);
            if !polygons.is_empty() {
                operations.push(EffectOperation::Polygons(PolygonRecipe {
                    space: PolygonSpace::View,
                    distance: Some(STRIP_DISTANCE),
                    ..PolygonRecipe::new(EffectAnchor::INVOCATION, polygons.into())
                }));
            }
            if screen == DARK_AGE {
                operations.push(cylinder(10));
                operations.push(cylinder(4));
                // The stage passes stay off on screen ages 32 through 74.
                operations.push(EffectOperation::hidden_stage(43));
                operations.push(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(
                            (DARK_AGE..=END_AGE)
                                .map(|age| DARKNESS.weight(age))
                                .collect(),
                        ),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                });
            }
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if age == SCREEN_AGE + REVEAL_AGE {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(age >= SCREEN_AGE + END_AGE))
    }
}
