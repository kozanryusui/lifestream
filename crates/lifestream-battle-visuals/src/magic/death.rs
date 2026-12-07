//! Defines Death's reaper model, smoke, arena fade and blade trail.
//!
//! [`Death`] darkens the arena, gathers smoke around a center in front of the
//! target and shows the `DEATHDAT` reaper there. The reaper's blade leaves a
//! trail, and the results reveal at age 70. Two endings exist:
//!
//! | Ending | Selected when | Center | Reaper facing | Blade trail |
//! | --- | --- | --- | --- | --- |
//! | Single | One recipient and not the Limit command | In front of the recipient | Toward the recipient | Edge ribbon along the blade |
//! | Radial | Several recipients or the Limit command | In front of the source, toward the recipients | Away from the source | Radial fan that grows outward |
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the center; starts the arena fade and sound `0x1a5`. |
//! | 1..=16 | Each tick starts four smoke puffs that converge on the center. |
//! | 6..=26 | Each tick starts five smoke puffs that spiral outward and down. |
//! | 21..=95 | Each tick starts four smoke puffs that drift outward. |
//! | 31 | Plays sound `0x1a4`. |
//! | 32 | Shows the reaper; it fades in over 14 ticks. |
//! | 54 | Plays sound `0x1a3`; starts the blade trail. |
//! | 70 | Reveals every result; plays sound `0x1a8` (single ending: only when the attack hits a recipient). |
//! | 87..=101 | Fades the reaper out. |
//! | 103 | The arena fade ends. |
//! | 106 | Returns after the last smoke puff ends. |
//!
//! The game stores smoke records in a shared 144-entry ring and draws four
//! records per outward puff group while it fills up to five. Lifestream gives
//! each puff its own path, so every group draws four fresh puffs.

use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::EffectBlend;

use lifestream_battle::authoring::{
    asset::{EffectAsset, ModelSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameReach, FrameRecipe, FrameSlot, ModelAssetId, ModelRecipe, ModelSlot,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample,
        SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
        TrailProfile, TrailRecipe, TrailSource, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

const START_SOUND: u16 = 0x1a5;
const REAPER_SOUND: u16 = 0x1a4;
const BLADE_SOUND: u16 = 0x1a3;
const TOLL_SOUND: u16 = 0x1a8;

/// Declares the reaper package and the smoke sprite bank.
const ASSETS: &[EffectAsset] = &[
    EffectAsset::Model(ModelSource {
        asset: ModelAssetId(0),
        prefix: "ff7/data/battle/deathdat",
    }),
    EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/magic/deth/smoke_1.s",
        SpriteTextures::Single("ff7/data/battle/magic/deth/smoke.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    )),
];

/// Declares the Magic and Item entry, whose ending follows the recipient count.
pub(crate) static DEATH: EffectScript = EffectScript {
    name: "deathdat",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&Death {
        limit: false,
        cursor: 0,
    }),
};

/// Declares the Limit entry, which always plays the radial ending.
pub(crate) static DEATH_LIMIT: EffectScript = EffectScript {
    name: "deathdat-limit",
    assets: ASSETS,
    entries: &EffectScriptEntry::start(&Death {
        limit: true,
        cursor: 0,
    }),
};

/// Plays the reaper, smoke and arena fade, then reveals every result.
#[derive(Clone, Copy)]
struct Death {
    /// Definition-owned choice of the Limit command, which forces the radial ending.
    limit: bool,
    /// Invocation-owned count of smoke records started so far; it sets spiral headings.
    cursor: u32,
}

/// Selects the ending that the recipient count and command choose.
enum Ending {
    /// Centers on the single recipient and trails the blade edge.
    Single,
    /// Centers in front of the source and sweeps a radial fan.
    Radial,
}

/// Identifies the frame that holds the center and its heading.
const FRAME: usize = 0;

/// Identifies the saved center that smoke and sounds use in world axes.
const CENTER: EffectAnchor = EffectAnchor::saved(0);

/// Identifies the reaper's blade joint, native point 6 with the motion root at zero.
const BLADE: PointSelection = PointSelection::Index(6);

/// Selects the attachment point that the center starts from.
const ORIGIN: PointSelection = PointSelection::Attachment(10);

/// Defines the frame in front of the single recipient.
///
/// Native reach is `min(extent + 0xe0, 0x76c)` and Y moves by native `+300`,
/// so the Bevy offsets are `2.24`, `19.0` and `-3.0` world units.
const SINGLE_FRAME: FrameRecipe = FrameRecipe {
    slot: FrameSlot(FRAME),
    origin: EffectAnchor::recipient(ORIGIN),
    axes: Vec3::ONE,
    heading: FrameHeading::Facing,
    offset: Vec3::new(0.0, -300.0 * BATTLE_SCALE, 0.0),
    reach: Some(FrameReach {
        padding: 0xe0 as f32 * BATTLE_SCALE,
        limit: 0x76c as f32 * BATTLE_SCALE,
    }),
    floor: true,
};

/// Defines the frame in front of the source, heading toward the recipients' center.
///
/// Native reach is `min(extent + 0x1c0, 0x76c)`; the Y offset matches [`SINGLE_FRAME`].
const RADIAL_FRAME: FrameRecipe = FrameRecipe {
    slot: FrameSlot(FRAME),
    origin: EffectAnchor::source(ORIGIN),
    axes: Vec3::ONE,
    heading: FrameHeading::Toward(EffectAnchor::INVOCATION),
    offset: Vec3::new(0.0, -300.0 * BATTLE_SCALE, 0.0),
    reach: Some(FrameReach {
        padding: 0x1c0 as f32 * BATTLE_SCALE,
        limit: 0x76c as f32 * BATTLE_SCALE,
    }),
    floor: true,
};

/// Defines the number of display ticks of each smoke puff, one per sprite group.
const SMOKE_TICKS: usize = 12;

/// Defines the smoke RGB of raw gray 48.
const SMOKE_GRAY: f32 = color::modulation(48);

impl Death {
    /// Selects the ending from the recipient count and the command.
    fn ending(&self, context: &EffectContext) -> Ending {
        if context.recipients == 1 && !self.limit {
            Ending::Single
        } else {
            Ending::Radial
        }
    }
}

impl EffectBehavior for Death {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let ending = self.ending(context);
        // The single ending plays sound 0x1a8 only when the attack hits a selected recipient.
        let toll =
            matches!(ending, Ending::Radial) || context.outcomes.iter().any(|outcome| outcome.hit);
        // Single endings read the recipient's actor, so every slot lives in its branch.
        let scope = match ending {
            Ending::Single => Some(0),
            Ending::Radial => None,
        };
        let mut smoke = Vec::new();
        if (1..=16).contains(&age) {
            for _ in 0..4 {
                let offset = Vec3::new(
                    context.random.random_range(-900..900) as f32,
                    -0xa5a as f32,
                    context.random.random_range(-900..900) as f32,
                );
                let scale = Q12(0x12aa).mul(context.random.random_range(0..0x1000) + 0x800);
                smoke.push(puff(
                    drift(offset, 64.0, -1.0),
                    Q12(scale).to_f32(),
                    None,
                    gray(),
                ));
            }
            self.cursor += 4;
        }
        if (6..=26).contains(&age) {
            for index in 0..5 {
                smoke.push(spiral(context, self.cursor + index));
            }
        }
        if (21..=95).contains(&age) {
            for _ in 0..4 {
                let offset = Vec3::new(
                    context.random.random_range(-550..550) as f32,
                    0.0,
                    context.random.random_range(-550..550) as f32,
                );
                let scale = Q12(0x12aa).mul(context.random.random_range(0..0xc00) + 0x700);
                smoke.push(puff(
                    drift(offset, 32.0, 1.0),
                    Q12(scale).to_f32(),
                    None,
                    gray(),
                ));
            }
            // The game fills one more record per tick up to five while drawing four.
            self.cursor += (age - 20).min(5);
        }
        let mut branch = context.branch(scope, 0);
        if age == 0 {
            branch.start(EffectOperation::CaptureFrame(match ending {
                Ending::Single => SINGLE_FRAME,
                Ending::Radial => RADIAL_FRAME,
            }))?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(0),
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
            })?;
            branch.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(103)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
            branch.start(EffectOperation::sound(SoundRecipe::at(START_SOUND, CENTER)))?;
        }
        for recipe in smoke {
            branch.start(EffectOperation::ParticleBurst(recipe))?;
        }
        match age {
            31 => branch.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(REAPER_SOUND),
            })?,
            32 => branch.start(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                // The reaper appears at age 32 and its cleanup hides it at age 101.
                ticks: 70,
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                transform: Transform::from_rotation(match ending {
                    Ending::Single => Quat::from_rotation_y(PI),
                    Ending::Radial => Quat::IDENTITY,
                }),
                vanish: 14,
                ..ModelRecipe::DEFAULT
            }))?,
            54 => {
                branch.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::center(BLADE_SOUND),
                })?;
                if matches!(ending, Ending::Single) {
                    blade(&mut branch)?;
                }
            }
            // The radial trail appends from ending age 25, one tick after the edge trail.
            55 if matches!(ending, Ending::Radial) => fan(&mut branch)?,
            70 => {
                if toll {
                    branch.start(EffectOperation::Sound {
                        voice: SoundVoice::Channel(SoundChannel::Channel2),
                        recipe: SoundRecipe::center(TOLL_SOUND),
                    })?;
                }
                context.reveal_recipients()?;
            }
            _ => {}
        }
        Ok(Flow::until(age >= 106))
    }
}

/// Darkens the stage by `0xcc` per frame for ten frames, holds Q12 `0x800` and lightens it from age 95 by `0x100` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0xcc << 16,
    rise_frames: 10,
    hold: 0x800,
    fall_age: 95,
    fall_from: 0x800 << 16,
    fall_step: 0x100 << 16,
};

/// Returns the fixed smoke color of converging and outward puffs.
fn gray() -> SpriteColor {
    SpriteColor::gray(SMOKE_GRAY)
}

/// Returns the per-tick world offsets of a puff that moves along its center ray.
///
/// `offset` is the native start offset from the center. Each tick moves the
/// puff by `floor(distance / divisor)` native units before it draws; `sign`
/// selects outward (`1`) or inward (`-1`) movement.
fn drift(offset: Vec3, divisor: f32, sign: f32) -> Vec<Vec3> {
    let mut point = offset;
    (0..SMOKE_TICKS)
        .map(|_| {
            let step = (point.length() / divisor).floor();
            point += point.normalize_or_zero() * step * sign;
            world_vec(point)
        })
        .collect()
}

/// Returns a spiral puff that turns, widens, falls and grows before each draw.
///
/// `heading` is the smoke record count that seeds the start angle in steps of
/// `64 / 4096` turn. Native start values: Y `-0x9f6` above the center, radius
/// `28..58`, yaw step `-(32..60)`, radius step `20..35`, Y step `220..280` and
/// Q12 scale `((random & 0x7ff) + 0x700) * 0x12aa >> 12`, which grows by
/// `scale >> 8` per tick.
fn spiral(context: &mut EffectContext, heading: u32) -> ParticleRecipe {
    let random = &mut context.random;
    let mut yaw = ((heading * 64) & 0xfff) as i32;
    let turn = random.random_range(32..60);
    let mut scale: i32 = Q12(0x12aa).mul(random.random_range(0..0x800) + 0x700);
    let mut radius = random.random_range(28..58);
    let growth = random.random_range(20..35);
    let mut height = -0x9f6;
    let fall = random.random_range(220..280);
    let first = Q12(scale).to_f32();
    let mut path = Vec::with_capacity(SMOKE_TICKS);
    let mut samples = Vec::with_capacity(SMOKE_TICKS);
    for _ in 0..SMOKE_TICKS {
        let angle = Angle(yaw).radians();
        // Native yaw rotates the local X offset to (r cos, 0, -r sin).
        path.push(world_vec(Vec3::new(
            radius as f32 * angle.cos(),
            height as f32,
            -(radius as f32) * angle.sin(),
        )));
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(Q12(scale).to_f32() / first),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        });
        height += fall;
        yaw -= turn;
        scale += scale >> 8;
        radius += growth;
    }
    puff(
        path,
        first,
        Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        // Raw RGB falls as 48 - 4 * age to 4 at age 11.
        SpriteColor::Fade {
            from: Vec3::splat(SMOKE_GRAY).extend(1.0),
            to: Vec3::splat(color::modulation(4)).extend(1.0),
            start: 0,
            end: 11,
        },
    )
}

/// Defines a smoke puff that follows `path` around the saved center.
///
/// `path` holds world offsets from the center, one per display tick. `scale`
/// is the dimensionless birth scale; `track` scales it per tick.
fn puff(
    path: Vec<Vec3>,
    scale: f32,
    track: Option<Arc<SpriteTrack>>,
    color: SpriteColor,
) -> ParticleRecipe {
    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            playback: SpritePlayback::Bank,
            color,
            anchor: CENTER,
            scale: SpriteScale::uniform(scale),
            track,
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: start },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    }
}

/// Starts the single ending's ribbon between the blade root and its tip.
///
/// The native blade-local tip `(0, 50, -470)` converts to the joint frame's Bevy
/// `(x, -y, -z) * 0.01`.
/// Seven appends and seven ticks of history fade the color from RGB 16 at the
/// tail to `(104, 40, 40)` at the head.
fn blade(branch: &mut Branch<'_>) -> Result<()> {
    branch.start(EffectOperation::Trail(TrailRecipe {
        profile: TrailProfile {
            width: Vec2::ONE,
            tail: Vec3::splat(color::flat(16)).extend(1.0),
            head: color::flat_rgb(IVec3::new(104, 40, 40)).extend(1.0),
        },
        depth: ModelDepth::Automatic,
        ..TrailRecipe::new(
            7,
            7,
            TrailSource::Edges {
                left: EffectAnchor::model(0, BLADE),
                right: EffectAnchor::model_local(
                    0,
                    BLADE,
                    Vec3::new(0.0, -50.0, 470.0) * BATTLE_SCALE,
                ),
            },
        )
    }))
}

/// Starts the radial ending's fan, which points from the center toward the blade.
///
/// Native radii `300` and `0x1130` sit `700` above the center; older sections
/// move outward by `800` and `1600` per tick. Six appends and six ticks of
/// history fade the color from RGB 16 to `(120, 26, 26)`.
fn fan(branch: &mut Branch<'_>) -> Result<()> {
    branch.start(EffectOperation::Trail(TrailRecipe {
        subdivision: 8,
        profile: TrailProfile {
            width: Vec2::ONE,
            tail: Vec3::splat(color::flat(16)).extend(1.0),
            head: color::flat_rgb(IVec3::new(120, 26, 26)).extend(1.0),
        },
        ..TrailRecipe::new(
            6,
            6,
            TrailSource::Radial {
                center: CENTER,
                toward: EffectAnchor::model(0, BLADE),
                radii: Vec2::new(300.0, 0x1130 as f32) * BATTLE_SCALE,
                height: 700.0 * BATTLE_SCALE,
                growth: Vec2::new(800.0, 1600.0) * BATTLE_SCALE,
            },
        )
    }))
}
