//! Defines the `BLUE/KAENN` flame variants: bursts of flames from the acting enemy toward the recipients.
//!
//! [`BlueFlame`] plays six enemy effects. The recipient and sweep variants
//! start four flames per emission on owner ages `0..=17`, reveal every
//! result on age 30 and return on age 41, when the last flame born on age 17
//! ends. Rolling Fire emits on ages `0..=57`, reveals on age 50 and returns on
//! age 78.
//!
//! | Selector | Attacks | Emitter | Palette row | Sound |
//! | --- | --- | --- | --- | --- |
//! | `0x60` | Frozen Beam, Red Dragon Breath, Viper Breath, Knee Blend, Blue Flame | Each recipient: acting attachment selector 8 toward the recipient's first attachment | 1 | `0x1fa` |
//! | `0x83` | Left Breath | Each recipient: acting attachment selector 9 toward the recipient's first attachment | 1 | `0x1fa` |
//! | `0x61` | Double Breath | Sweep from acting attachment selectors 8 and 9 | Alternates 0 and 1 per emission | Sound group 0 (`0x1de` and `0x1fa` as preloaded voices) |
//! | `0x8b` | Fire Fang | Sweep from acting attachment selectors 8 and 9 | 0 | `0x1de` |
//! | `0x47` | Twin Burner | Sweep from two points of the acting model point 2 frame | 0 | `0x1de` |
//! | `0x46` | Rolling Fire | Four points of the acting model point 2 frame, 0x46 flames | 0 | `0x88` without pan; stopped on age 78 |
//!
//! # Recipient emitters
//!
//! Each recipient owner saves the acting point on age 0 and the native vector
//! from it to the recipient's first attachment. On every age `0..=17` it
//! starts four flames that swing along that vector.
//!
//! # Sweep emitters
//!
//! On age 0 the sweep saves the native vector from the acting enemy's first
//! attachment to the target-mask center with native Y replaced by `-500`. On
//! age `k` in `0..=17` the angle is `a = 0x200 - 0x38 * k` (`0x1000` units per
//! turn). Attachment selector 8 emits four flames along the vector turned by
//! `+a` about native Y, then selector 9 emits four flames along the vector
//! turned by `-a`. The turn is the right-handed `x' = (c * x + s * z) >> 12`,
//! `z' = (c * z - s * x) >> 12`. Both acting points are read on the emission
//! age, so the flames follow the enemy's motion between births.
//!
//! # Model point 2 emitters
//!
//! Twin Burner emits like the sweep, but the first emitting point is the
//! acting enemy's model point 2 frame applied to native `(-300, -400, -1061)`
//! and the second the frame applied to `(300, -400, -1061)`, read on every
//! emission age.
//!
//! Rolling Fire applies the model point 2 frame to the native points
//! `(-300, 150, 0)`, `(-50, 300, 0)`, `(50, 300, 0)` and `(300, 150, 0)` on
//! every age `0..=57`. Each point `(x, y, 0)` emits two 0x46 flames along the
//! frame's turn and scale of `(8x, 8y, 0x960)`.
//!
//! # Flames
//!
//! A flame starts at the emitting point plus independent native offsets in
//! `[-100, 99]` per axis. Its displacement is the emitter vector times the Q12
//! factor `0xe00 + (sin(age * 0x1000 / 6) >> 2) + (random & 0x3ff)`, where `age`
//! is the owner age. With a lifetime `L = 10..=24` frames and a phase speed
//! `p = 0x440..=0x5bf`, the flame on its frame `k` draws at
//! `origin + (displacement * sin(p * k / 20) >> 12)`, plus a native Y offset
//! that starts at 0 with velocity `0x4b` and gains a random acceleration of
//! `-19..=-5` per frame. Products shift right arithmetically. The sprite draws
//! `KAENN` group `k * 10 / L` at Q12 scale `0x1800`, moved native 384 units
//! toward the camera along its view ray, with `FLAME00` as page 44 and
//! `FLAME01` as page 45. The palette word `0x40` selects palette row 1. Sines
//! are the Q12 sine of an angle with `0x1000` units per turn, truncated toward
//! zero.
//!
//! 0x46 flames start within `[-50, 49]` per axis, use `p = 0x400..=0x47f`
//! and an acceleration of `-9..=-5`. A frame whose native Y is positive draws
//! at native Y `-(r % 100)` for a new random `r` instead.
//!
//! # Differences
//!
//! - Every recipient owner clears the shared flame pool on its age 0 and adds a
//!   renderer that draws and ages every flame of the pool. With several
//!   recipients, the flames draw several times per frame and age faster.
//!   Lifestream gives each recipient its own flames, which age once per frame
//!   (shared-state side effect between owners).
//! - The alternating palette word of `0x61` is a global that no cast resets,
//!   so its first emission can use either row. Lifestream starts every cast
//!   with row 0 (shared-state side effect between casts).
//! - Rolling Fire draws the replacement height of a frame above the ground
//!   from a random value of each draw; Lifestream samples these values at the
//!   flame's birth (randomness details).
//! - The flame pools hold 200 records; Lifestream has no such limit
//!   (capacity).

use super::frames::{world_frame, WORLD};
use crate::native::{native, native_trunc, world_float, wrap};
use lifestream_fixed::{vector, Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;

const RECIPIENT_FLAME_SOUND: u16 = 0x1fa;
const SWEEP_FLAME_SOUND: u16 = 0x1de;
const ROLLING_FIRE_SOUND: u16 = 0x88;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::DegreesTruncShifted;

/// Declares the 15 flame banks of a palette row, one per flame lifetime.
macro_rules! banks {
    ($($palette:literal),+) => {
        &[$(
            bank($palette, 0, &groups::<10>()),
            bank($palette, 1, &groups::<11>()),
            bank($palette, 2, &groups::<12>()),
            bank($palette, 3, &groups::<13>()),
            bank($palette, 4, &groups::<14>()),
            bank($palette, 5, &groups::<15>()),
            bank($palette, 6, &groups::<16>()),
            bank($palette, 7, &groups::<17>()),
            bank($palette, 8, &groups::<18>()),
            bank($palette, 9, &groups::<19>()),
            bank($palette, 10, &groups::<20>()),
            bank($palette, 11, &groups::<21>()),
            bank($palette, 12, &groups::<22>()),
            bank($palette, 13, &groups::<23>()),
            bank($palette, 14, &groups::<24>()),
        )+]
    };
}

/// Declares enemy effect `0x60`: recipient emitters at acting selector 8 with palette row 1.
pub(crate) static BLUE_FLAME: EffectScript = EffectScript {
    name: "blue flame",
    assets: banks!(1),
    entries: &EffectScriptEntry::start(&BlueFlame::recipients(
        8,
        Sound::Single(RECIPIENT_FLAME_SOUND),
        Palette::Row(1),
    )),
};

/// Declares enemy effect `0x83`: recipient emitters at acting selector 9 with palette row 1.
pub(crate) static LEFT_BREATH: EffectScript = EffectScript {
    name: "left breath",
    assets: banks!(1),
    entries: &EffectScriptEntry::start(&BlueFlame::recipients(
        9,
        Sound::Single(RECIPIENT_FLAME_SOUND),
        Palette::Row(1),
    )),
};

/// Declares enemy effect `0x61`: the sweep with alternating palette rows and sound group 0.
pub(crate) static DOUBLE_BREATH: EffectScript = EffectScript {
    name: "double breath",
    assets: banks!(0, 1),
    entries: &EffectScriptEntry::start(&BlueFlame::sweep(Sound::Group, Palette::Alternate)),
};

/// Declares enemy effect `0x47`: the model point 2 sweep with palette row 0 and sound `0x1de`.
pub(crate) static TWIN_BURNER: EffectScript = EffectScript {
    name: "twin burner",
    assets: banks!(0),
    entries: &EffectScriptEntry::start(&BlueFlame {
        emitter: Emitter::Twin {
            vector: IVec3::ZERO,
        },
        sound: Sound::Single(SWEEP_FLAME_SOUND),
        palette: Palette::Row(0),
        alternate: 0,
    }),
};

/// Declares enemy effect `0x46`: the four-point model point 2 emitter with palette row 0 and sound `0x88`.
pub(crate) static ROLLING_FIRE: EffectScript = EffectScript {
    name: "rolling fire",
    assets: banks!(0),
    entries: &EffectScriptEntry::start(&BlueFlame {
        emitter: Emitter::Rolling,
        sound: Sound::Center(ROLLING_FIRE_SOUND),
        palette: Palette::Row(0),
        alternate: 0,
    }),
};

/// Declares enemy effect `0x8b`: the sweep with palette row 0 and sound `0x1de`.
pub(crate) static FIRE_FANG: EffectScript = EffectScript {
    name: "fire fang",
    assets: banks!(0),
    entries: &EffectScriptEntry::start(&BlueFlame::sweep(
        Sound::Single(SWEEP_FLAME_SOUND),
        Palette::Row(0),
    )),
};

/// Selects the start sound of a variant.
#[derive(Clone)]
enum Sound {
    /// Plays a sound on channel 1 at the recipients.
    Single(u16),
    /// Plays sound group 0 of the effect: `0x1de` and `0x1fa` as preloaded voices at the recipients.
    Group,
    /// Plays a sound on channel 1 without pan and stops channel 1 when the owner retires.
    Center(u16),
}

/// Selects the palette row of the flames.
#[derive(Clone)]
enum Palette {
    /// Uses a fixed palette row.
    Row(u8),
    /// Alternates rows 0 and 1 after every four-flame emission, starting with row 0.
    Alternate,
}

/// Selects the emitters of a variant.
#[derive(Clone)]
enum Emitter {
    /// Emits from an acting attachment selector toward each recipient's first attachment.
    Recipients {
        /// Acting attachment selector of the emitting point.
        selector: usize,
        /// Native vector from the acting point to each recipient, captured on age 0.
        ///
        /// The original targets at most ten actors, one owner each.
        vectors: [Option<IVec3>; 10],
    },
    /// Emits from acting selectors 8 and 9 along a vector turned about native Y.
    Sweep {
        /// Native vector from the acting first attachment to the target-mask center with Y `-500`, captured on age 0.
        vector: IVec3,
    },
    /// Emits the sweep from two points of the acting model point 2 frame.
    Twin {
        /// Native vector from the acting first attachment to the target-mask center with Y `-500`, captured on age 0.
        vector: IVec3,
    },
    /// Emits 0x46 flames from four points of the acting model point 2 frame.
    Rolling,
}

/// Selects the birth spread and motion ranges of a flame.
struct FlameStyle {
    /// Native birth offset bound: offsets lie in `-half..half` per axis.
    half: i32,
    /// Smallest phase speed `p`.
    phase: i32,
    /// Number of phase speeds above the smallest.
    phases: i32,
    /// Number of accelerations; they lie in `-(5 + count - 1)..=-5`.
    accelerations: i32,
    /// Replaces a positive native Y with `-(r % 100)` on each frame.
    ground: bool,
}

/// Describes the flames of the recipient and sweep variants.
static FLAME: FlameStyle = FlameStyle {
    half: 100,
    phase: 0x440,
    phases: 0x180,
    accelerations: 15,
    ground: false,
};

/// Describes the 0x46 flames.
static ROLLING: FlameStyle = FlameStyle {
    half: 50,
    phase: 0x400,
    phases: 0x80,
    accelerations: 5,
    ground: true,
};

/// Lists the native points of the model point 2 frame that Twin Burner emits from.
const TWIN_POINTS: [IVec3; 2] = [IVec3::new(-300, -400, -1061), IVec3::new(300, -400, -1061)];

/// Lists the native points of the model point 2 frame that Rolling Fire emits from.
const ROLLING_POINTS: [IVec3; 4] = [
    IVec3::new(-300, 150, 0),
    IVec3::new(-50, 300, 0),
    IVec3::new(50, 300, 0),
    IVec3::new(300, 150, 0),
];

/// Identifies the model point whose frame Twin Burner and Rolling Fire read.
const FRAME_POINT: usize = 2;

/// Emits the flames of a `BLUE/KAENN` variant and reveals every result on age 30.
///
/// Action bindings must supply the acting actor's attachment selectors 0, 8
/// and 9 as the variant needs them and each recipient's first attachment.
#[derive(Clone)]
struct BlueFlame {
    /// Emitter layout and its vectors.
    emitter: Emitter,
    /// Start sound.
    sound: Sound,
    /// Flame palette selection.
    palette: Palette,
    /// Palette row of the next emission under [`Palette::Alternate`].
    alternate: u8,
}

/// Defines the shortest flame lifetime in battle frames; bank `k` serves lifetime `k + 10`.
const SHORTEST: usize = 10;

/// Defines the number of flame banks per palette row.
const BANKS: usize = 15;

/// Defines the first anchor slot of the emitting points.
const ORIGIN: usize = 0;

/// Defines the last owner age that starts flames, except for Rolling Fire.
const LAST_BIRTH_AGE: u32 = 17;
/// Defines the last owner age on which Rolling Fire starts flames.
const ROLLING_LAST_BIRTH_AGE: u32 = 57;
/// Defines the age on which Rolling Fire reveals the results.
const ROLLING_REVEAL_AGE: u32 = 50;
/// Defines the age on which Rolling Fire returns.
const ROLLING_RETURN_AGE: u32 = 78;

/// Defines the age that reveals the results, except for Rolling Fire.
const REVEAL_AGE: u32 = 30;

/// Defines the age on which the root returns, except for Rolling Fire.
const RETURN_AGE: u32 = 41;

/// Defines the sweep angle on age 0, in native angle units (`0x1000` per turn).
const SWEEP_START: i32 = 0x200;

/// Defines the sweep angle change per age: the word `0xffc8` is `-0x38`.
const SWEEP_STEP: i32 = -0x38;

/// Returns the `KAENN` groups of a flame with lifetime `L`: group `k * 10 / L` on frame `k`.
const fn groups<const L: usize>() -> [usize; L] {
    let mut groups = [0; L];
    let mut frame = 0;
    while frame < L {
        groups[frame] = frame * 10 / L;
        frame += 1;
    }
    groups
}

/// Declares the flame bank `index` of a palette row with the given group order.
const fn bank(palette: u8, index: usize, frames: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            palette as usize * BANKS + index,
            "ff7/data/battle/kaenn.s",
            SpriteTextures::Pages(&[
                (44, "ff7/data/battle/flame00.tex"),
                (45, "ff7/data/battle/flame01.tex"),
            ]),
            SpriteFrames::Indices(frames),
            EffectBlend::Additive,
        )
    })
}

impl BlueFlame {
    /// Builds a recipient variant that emits from the acting attachment `selector`.
    const fn recipients(selector: usize, sound: Sound, palette: Palette) -> Self {
        Self {
            emitter: Emitter::Recipients {
                selector,
                vectors: [None; 10],
            },
            sound,
            palette,
            alternate: 0,
        }
    }

    /// Builds a sweep variant.
    const fn sweep(sound: Sound, palette: Palette) -> Self {
        Self {
            emitter: Emitter::Sweep {
                vector: IVec3::ZERO,
            },
            sound,
            palette,
            alternate: 0,
        }
    }

    /// Returns the palette row of the next emission and advances the alternation.
    fn row(&mut self) -> u8 {
        match &self.palette {
            Palette::Row(row) => *row,
            Palette::Alternate => {
                let row = self.alternate;
                self.alternate ^= 1;
                row
            }
        }
    }

    /// Starts four flames at the saved slot `slot` along the native `vector`, born on owner age `age`.
    fn emit(
        &mut self,
        context: &mut EffectContext,
        slot: usize,
        vector: IVec3,
        age: i32,
    ) -> Result<()> {
        let row = self.row();
        for _ in 0..4 {
            let operation = flame(
                context,
                EffectAnchor::saved(slot),
                IVec3::ZERO,
                &FLAME,
                row,
                vector,
                age,
            );
            context.branch(None, 0).start(operation)?;
        }
        Ok(())
    }
}

/// Builds a flame at `anchor` for the native `vector`, born on owner age `age`.
///
/// `base` is the native world point of the anchor; a [`FlameStyle::ground`]
/// flame reads native world Y through it.
fn flame(
    context: &mut EffectContext,
    anchor: EffectAnchor,
    base: IVec3,
    style: &FlameStyle,
    row: u8,
    vector: IVec3,
    age: i32,
) -> EffectOperation {
    let lifetime = context.random.random_range(0..15) + SHORTEST as i32;
    let half = style.half;
    let offset = IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    );
    let factor = (TRIG.sin(Angle(Q12::ratio(age, 6).0)).0 >> 2)
        + 0xe00
        + context.random.random_range(0..0x400);
    // The original stores the displacement in 16-bit words.
    let displacement = wrap(Q12(factor).mul_ivec3(vector));
    let acceleration = -(context.random.random_range(0..style.accelerations) + 5);
    let phase = context.random.random_range(0..style.phases) + style.phase;
    let mut lift = 0;
    let mut velocity = 0x4b;
    let mut path = Vec::with_capacity(lifetime as usize);
    for frame in 0..lifetime {
        let swing = TRIG.sin(Angle(phase * frame / 20));
        let mut position = offset + Q12Vec3(displacement).scale(swing.0) + IVec3::new(0, lift, 0);
        if style.ground && base.y + position.y > 0 {
            position.y = -context.random.random_range(0..100) - base.y;
        }
        path.push(world_float(position));
        // The last frame frees the flame before the vertical update.
        lift += velocity;
        velocity += acceleration;
    }
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    let bank = usize::from(row) * BANKS + lifetime as usize - SHORTEST;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(row),
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor {
                // The sprite moves native 384 units toward the camera along its view ray.
                radial: AnchorRadial::Fixed {
                    distance: -384.0 * BATTLE_SCALE,
                },
                ..anchor
            },
            // Q12 scale 0x1800 is 1.5.
            scale: SpriteScale::uniform(1.5),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Turns a native vector by `angle` about native Y with Q12 products: `x' = c*x + s*z`, `z' = c*z - s*x`.
fn turn(vector: IVec3, angle: i32) -> IVec3 {
    let (sin, cos) = TRIG.sin_cos(Angle(angle));
    let (x, z) = vector::rotate_xz(sin, cos, vector.x, vector.z);
    IVec3::new(x, vector.y, z)
}

/// Returns the acting actor's model point 2 frame, sampled during this tick.
fn model_frame(context: &EffectContext) -> Result<GlobalTransform> {
    context
        .source_frames
        .get(FRAME_POINT)
        .cloned()
        .context("blue flame requires the acting actor's model point 2")
}

/// Converts a native offset to Bevy axes and applies a model point frame.
fn frame_point(frame: &GlobalTransform, local: IVec3) -> Vec3 {
    frame.transform_point(world_float(local))
}

impl BlueFlame {
    /// Starts `count` flames of `style` at a Bevy world point along the native `vector`.
    fn emit_at(
        &mut self,
        context: &mut EffectContext,
        point: Vec3,
        style: &FlameStyle,
        vector: IVec3,
        count: usize,
        age: i32,
    ) -> Result<()> {
        let row = self.row();
        for _ in 0..count {
            let operation = flame(
                context,
                EffectAnchor::frame(WORLD, point),
                native(point),
                style,
                row,
                vector,
                age,
            );
            context.branch(None, 0).start(operation)?;
        }
        Ok(())
    }
}

impl EffectBehavior for BlueFlame {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .context("blue flame requires the acting actor")?;
            match &mut self.emitter {
                Emitter::Recipients { selector, vectors } => {
                    let point = source
                        .attachments
                        .get(*selector)
                        .cloned()
                        .flatten()
                        .context("blue flame requires the acting emitting attachment")?;
                    let origin = native(point);
                    ensure!(
                        context.recipient_points.len() <= vectors.len(),
                        "blue flame supports at most ten recipients"
                    );
                    for (vector, point) in vectors.iter_mut().zip(&context.recipient_points) {
                        let point = point
                            .as_ref()
                            .context("blue flame requires each recipient's attachment")?;
                        *vector = Some(native(point.position) - origin);
                    }
                }
                Emitter::Sweep { vector } | Emitter::Twin { vector } => {
                    let first = source
                        .attachments
                        .first()
                        .cloned()
                        .flatten()
                        .context("blue flame requires the acting first attachment")?;
                    // The invocation placement is the target-mask center.
                    let center = native(context.origin).with_y(-500);
                    // The original stores the vector in 16-bit words.
                    *vector = wrap(center - native(first));
                }
                Emitter::Rolling => {}
            }
            let mut effect = context.branch(None, 0);
            effect.start(world_frame())?;
            match &self.sound {
                Sound::Single(sound) => effect.start(EffectOperation::sound(SoundRecipe {
                    sound: *sound,
                    placement: SoundPlacement::Recipients,
                }))?,
                Sound::Group => {
                    for sound in [0x1de, 0x1fa] {
                        effect.start(EffectOperation::Sound {
                            voice: SoundVoice::Group,
                            recipe: SoundRecipe {
                                sound,
                                placement: SoundPlacement::Recipients,
                            },
                        })?;
                    }
                }
                Sound::Center(sound) => {
                    effect.start(EffectOperation::sound(SoundRecipe::center(*sound)))?
                }
            }
            if let Emitter::Recipients { selector, .. } = &self.emitter {
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ORIGIN),
                    anchor: EffectAnchor::source(PointSelection::Attachment(*selector)),
                })?;
            }
        }
        let rolling = matches!(self.emitter, Emitter::Rolling);
        let (last_birth, reveal, finish) = if rolling {
            (
                ROLLING_LAST_BIRTH_AGE,
                ROLLING_REVEAL_AGE,
                ROLLING_RETURN_AGE,
            )
        } else {
            (LAST_BIRTH_AGE, REVEAL_AGE, RETURN_AGE)
        };
        if age <= last_birth {
            match self.emitter.clone() {
                Emitter::Recipients { vectors, .. } => {
                    for vector in vectors.into_iter().flatten() {
                        self.emit(context, ORIGIN, vector, age as i32)?;
                    }
                }
                Emitter::Sweep { vector } => {
                    let angle = SWEEP_START + SWEEP_STEP * age as i32;
                    for (slot, selector, angle) in [(ORIGIN, 8, angle), (ORIGIN + 1, 9, -angle)] {
                        // The original reads both acting points on every emission age.
                        context
                            .branch(None, 0)
                            .start(EffectOperation::CaptureAnchor {
                                slot: AnchorSlot(slot),
                                anchor: EffectAnchor::source(PointSelection::Attachment(selector)),
                            })?;
                        self.emit(context, slot, turn(vector, angle), age as i32)?;
                    }
                }
                Emitter::Twin { vector } => {
                    let angle = SWEEP_START + SWEEP_STEP * age as i32;
                    // The original reads the frame on every emission age.
                    let frame = model_frame(context)?;
                    for (local, angle) in [(TWIN_POINTS[0], angle), (TWIN_POINTS[1], -angle)] {
                        let point = frame_point(&frame, local);
                        let vector = turn(vector, angle);
                        self.emit_at(context, point, &FLAME, vector, 4, age as i32)?;
                    }
                }
                Emitter::Rolling => {
                    let frame = model_frame(context)?;
                    let linear = frame.affine().matrix3;
                    for local in ROLLING_POINTS {
                        let point = frame_point(&frame, local);
                        // The frame's turn and scale act on the Bevy form of (8x, 8y, 0x960);
                        // the result truncates back to native units.
                        let turned = linear.mul_vec3(world_float(IVec3::new(
                            8 * local.x,
                            8 * local.y,
                            0x960,
                        )));
                        let vector = wrap(native_trunc(turned));
                        self.emit_at(context, point, &ROLLING, vector, 2, age as i32)?;
                    }
                }
            }
        }
        if age == reveal {
            context.reveal_recipients()?;
        }
        if age == finish && rolling {
            // Sound zero on channel 1 ends the effect's sound.
            context
                .branch(None, 0)
                .start(EffectOperation::StopSound(SoundChannel::Channel1))?;
        }
        Ok(Flow::until(age >= finish))
    }
}
