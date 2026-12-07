//! Defines KYUU's absorption orb that flies from the acting enemy to each recipient.
//!
//! Drain, Dance and Eyesight play [`KYUU`](crate::enemy::kyuu::KYUU); Aspil, Magic Cutter and
//! Energy Siphon play [`KYUU2`](crate::enemy::kyuu::KYUU2). The variants differ in sprite textures,
//! palette rows and impact sound. [`Kyuu`] runs a branch for each result recipient, starting four
//! ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the spinning orb mesh 400 native units above the attacker point; its rings cycle through five palette rows. |
//! | 0..=19 | The orb flies to 800 native units above the recipient point and brightens. |
//! | 20..=49 | Spawns a sparkle each tick that spirals down into the orb. |
//! | 38, 40, 42 | Spawns three glow spheres that grow, then fly back toward the attacker. |
//! | 52..=70 | The orb fades; it ends after age 70. |
//! | 87..=101 | Spawns four hit sprites each tick at random model points of the acting enemy. |
//! | 90 | Reveals the recipient's result and plays the impact sound at the acting enemy. |
//! | 110 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Glow spheres
//!
//! A glow sphere lives 60 ticks. Its native Q12 scale accumulator starts at
//! `0x100`, grows by 192 per tick to 6016 over ticks 0..=29, holds, then
//! shrinks by 256 per tick from tick 42. The drawn scale is
//! `accumulator * 5 / divisor`, with divisors 5, 6 and 7 for the three spheres.
//! During ticks 31..=40 the sphere moves by twice the orb's velocity in the
//! reverse direction and circles in the native X/Y plane with radius
//! `sin(204 * n) * 400 >> 12`. Ticks 30..=39 spawn stationary sparkles
//! and ticks 41..=59 spawn falling sparkles around the sphere.
//!
//! # Differences
//!
//! - Concurrent branches share the orb brightness in the game, so overlapping
//!   recipients change each other's orb lifetime. Each branch here owns its
//!   brightness.
//! - The game leaves the glow spheres' initial orbit angle uninitialized; the
//!   definition uses zero.
//!
//! The local `kyuu2.tex` holds only palette index zero, so the [`KYUU2`](crate::enemy::kyuu::KYUU2)
//! orb draws black under additive blending and stays invisible.

use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::Angle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpritePlayback,
        SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Declares the drain variant with `q_kets` textures and impact sound 7.
pub(crate) static KYUU: EffectScript = EffectScript {
    name: "kyuu",
    assets: &assets(&KYUU_BANKS, "ff7/data/battle/special/kyuu/kyuu.rsd"),
    entries: &EffectScriptEntry::start(&KYUU_TEMPLATE),
};

/// Supplies the empty KYUU invocation state cloned at each start.
static KYUU_TEMPLATE: Kyuu = Kyuu {
    banks: KYUU_BANKS,
    impact: 7,
    flights: Vec::new(),
};

/// Declares the MP drain variant with `q_shu` textures and impact sound `0x1f`.
pub(crate) static KYUU2: EffectScript = EffectScript {
    name: "kyuu2",
    assets: &assets(&KYUU2_BANKS, "ff7/data/battle/special/kyuu2/kyuu.rsd"),
    entries: &EffectScriptEntry::start(&KYUU2_TEMPLATE),
};

/// Supplies the empty KYUU2 invocation state cloned at each start.
static KYUU2_TEMPLATE: Kyuu = Kyuu {
    banks: KYUU2_BANKS,
    impact: 0x1f,
    flights: Vec::new(),
};

/// Binds the sprite tables of a variant to their textures and palette rows.
#[derive(Clone)]
struct Banks {
    /// Texture of the stationary and falling sparkles.
    sparkle_texture: &'static str,
    /// Texture of the glow spheres.
    glow_texture: &'static str,
    /// Texture of the hit sprites.
    hit_texture: &'static str,
    /// Directory holding the variant's sprite tables.
    directory: Directory,
    /// Palette row of the first sparkle table.
    small: u8,
    /// Palette row of the second sparkle table, also used by the spiral sparkles.
    large: u8,
    /// Palette row of the hit table.
    hit: u8,
}

/// Lists the sprite table paths of a variant.
#[derive(Clone)]
struct Directory {
    /// Path of the first sparkle table.
    small: &'static str,
    /// Path of the second sparkle table.
    large: &'static str,
    /// Path of the glow sphere table.
    glow: &'static str,
    /// Path of the hit table.
    hit: &'static str,
}

/// Selects the drain banks; packed palette rows 498, 499, 496 and 497 minus
/// the palette origin 480 give rows 18, 19, 16 and 17.
const KYUU_BANKS: Banks = Banks {
    sparkle_texture: "ff7/data/battle/q_kets02.tex",
    glow_texture: "ff7/data/battle/q_kets03.tex",
    hit_texture: "ff7/data/battle/q_kets01.tex",
    directory: Directory {
        small: "ff7/data/battle/special/kyuu/kira1.s",
        large: "ff7/data/battle/special/kyuu/kira2.s",
        glow: "ff7/data/battle/special/kyuu/titama.s",
        hit: "ff7/data/battle/special/kyuu/hit1.s",
    },
    small: 18,
    large: 19,
    hit: 17,
};

/// Selects the MP drain banks; packed palette rows 497, 498, 496 and 499 minus
/// the palette origin 480 give rows 17, 18, 16 and 19.
const KYUU2_BANKS: Banks = Banks {
    sparkle_texture: "ff7/data/battle/q_shu02.tex",
    glow_texture: "ff7/data/battle/q_shu03.tex",
    hit_texture: "ff7/data/battle/q_shu01.tex",
    directory: Directory {
        small: "ff7/data/battle/special/kyuu2/kira1.s",
        large: "ff7/data/battle/special/kyuu2/kira2.s",
        glow: "ff7/data/battle/special/kyuu2/titama.s",
        hit: "ff7/data/battle/special/kyuu2/hit1.s",
    },
    small: 17,
    large: 18,
    hit: 19,
};

/// Selects the glow sphere palette row: packed palette rows 496 minus the palette origin 480.
const GLOW_PALETTE: u8 = 16;

/// Defines the number of orb palette phases; the orb draws palette row `(age % 5) * 3`.
const ORB_PHASES: u32 = 5;

/// Declares an orb mesh bound to palette row `phase * 3` of its texture.
const fn orb_mesh(mesh: &'static str, phase: usize) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        texture_directory: Some("ff7/data/battle"),
        // The packed palette word (age % 5) * 0xc0 shifts right by six to row (age % 5) * 3.
        palette: phase * 3,
        ..MeshSource::new(phase, mesh, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a variant's five orb palette phases and its four sprite banks.
const fn assets(banks: &Banks, mesh: &'static str) -> [EffectAsset; 9] {
    [
        orb_mesh(mesh, 0),
        orb_mesh(mesh, 1),
        orb_mesh(mesh, 2),
        orb_mesh(mesh, 3),
        orb_mesh(mesh, 4),
        EffectAsset::Sprite(SpriteSource {
            palette: banks.small,
            ..SpriteSource::new(
                SMALL.0,
                banks.directory.small,
                SpriteTextures::Single(banks.sparkle_texture),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: banks.large,
            ..SpriteSource::new(
                LARGE.0,
                banks.directory.large,
                SpriteTextures::Single(banks.sparkle_texture),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: GLOW_PALETTE,
            ..SpriteSource::new(
                GLOW.0,
                banks.directory.glow,
                SpriteTextures::Single(banks.glow_texture),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: banks.hit,
            ..SpriteSource::new(
                HIT.0,
                banks.directory.hit,
                SpriteTextures::Single(banks.hit_texture),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ]
}

/// Plays recipient-spaced absorption orbs, glow spheres, hits and result reveals.
#[derive(Clone)]
struct Kyuu {
    /// Sprite banks of the variant.
    banks: Banks,
    /// Sound played at the acting enemy when the result appears.
    impact: u16,
    /// Orb flights of the started recipient branches, keyed by recipient index.
    flights: Vec<(usize, Flight)>,
}

/// Holds an orb flight in native units relative to the attacker point.
#[derive(Clone)]
struct Flight {
    /// Orb velocity in native units per tick.
    velocity: Vec3,
    /// Orb position after its flight.
    end: Vec3,
}

/// Identifies the first sparkle bank.
const SMALL: SpriteAssetId = SpriteAssetId(0);

/// Identifies the second sparkle bank.
const LARGE: SpriteAssetId = SpriteAssetId(1);

/// Identifies the glow sphere bank.
const GLOW: SpriteAssetId = SpriteAssetId(2);

/// Identifies the hit bank.
const HIT: SpriteAssetId = SpriteAssetId(3);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the orb's flight duration in ticks.
const FLIGHT_TICKS: u32 = 20;

/// Defines the orb's display duration: brightness rises by 6 to 120 and falls back to 6 at age 70.
const ORB_TICKS: u32 = 71;

/// Defines the branch ages of the glow sphere births with their scale divisors.
const GLOWS: [(u32, f32); 3] = [(38, 5.0), (40, 6.0), (42, 7.0)];

/// Defines a glow sphere's display duration in ticks.
const GLOW_TICKS: u32 = 60;

/// Defines a spiral sparkle's display duration in ticks.
const SPIRAL_TICKS: usize = 20;

/// Defines a falling sparkle's display duration in ticks.
const FALL_TICKS: u16 = 10;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 110;

impl EffectBehavior for Kyuu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x7e,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context.source.as_ref().map(|source| source.position);
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Bevy world (x, y, z) converts to native (x, -y, -z) / 0.01.
                    let difference = Vec3::new(
                        target.x - source.x,
                        source.y - target.y,
                        source.z - target.z,
                    ) / BATTLE_SCALE;
                    // The orb starts 400 above the attacker and aims 800 above the recipient.
                    let start = Vec3::new(0.0, -400.0, 0.0);
                    let velocity =
                        ((difference - Vec3::new(0.0, 800.0, 0.0) - start) / 20.0).trunc();
                    self.flights.push((
                        recipient,
                        Flight {
                            velocity,
                            end: start + velocity * FLIGHT_TICKS as f32,
                        },
                    ));
                }
            }
            let Some(flight) = self
                .flights
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, flight)| flight.clone())
            else {
                continue;
            };
            let banks = &self.banks;
            let operations = branch_operations(age, &flight, banks, &mut context.random);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                for phase in 0..ORB_PHASES {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::saved(0),
                        mesh: MeshAssetId(phase as usize),
                        animation: MeshAnimation::Samples(orb(&flight, phase)),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            branch.start_all(operations)?;
            if (87..102).contains(&age) {
                for _ in 0..4 {
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::source(PointSelection::Random).unshifted(),
                            assets: SpriteChoice::Fixed(HIT),
                            palettes: SpriteChoice::Fixed(self.banks.hit),
                            // Native Q12 scale 0x2000 is 2.0.
                            scale: SpriteScale::uniform(2.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: jitter(Vec3::ZERO, 300.0),
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
            if age == 90 {
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    self.impact,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns the poses of the orb's palette `phase` relative to the attacker point in Bevy world units.
///
/// The phase shows only on ages whose remainder modulo [`ORB_PHASES`] equals `phase`.
fn orb(flight: &Flight, phase: u32) -> Arc<[MeshSample]> {
    let start = Vec3::new(0.0, -400.0, 0.0);
    (0..ORB_TICKS)
        .map(|age| {
            let position = start + flight.velocity * age.min(FLIGHT_TICKS) as f32;
            // Brightness 6 * age through age 20, 120 through age 51, then 120 - 6 * (age - 51).
            let brightness = match age {
                0..=20 => 6 * age,
                21..=51 => 120,
                _ => 120 - 6 * (age - 51),
            };
            let brightness = if age % ORB_PHASES == phase {
                brightness
            } else {
                0
            };
            MeshSample {
                transform: Transform {
                    translation: world_vec(position),
                    // Native Euler Y age * 128 negates in Bevy axes.
                    rotation: Quat::from_rotation_y(
                        -(age as f32 * 128.0 * Angle::RADIANS_PER_UNIT),
                    ),
                    // Native Q12 scale 12288 is 3.0.
                    scale: Vec3::splat(3.0),
                },
                display_mix: color::keep(color::modulation(brightness as i32)),
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Returns a box spread of native half-width `extent` around a native point, in Bevy world units.
///
/// The native interval `[-extent, extent - 1]` per axis negates Y and Z in Bevy axes.
fn jitter(center: Vec3, extent: f32) -> VectorSpread {
    let center = world_vec(center);
    let low = extent * BATTLE_SCALE;
    let high = (extent - 1.0) * BATTLE_SCALE;
    VectorSpread::BoxRange {
        min: center + Vec3::new(-low, -high, -high),
        max: center + Vec3::new(high, low, low),
    }
}

/// Returns the sparkle and glow sphere births of branch `age`.
fn branch_operations(
    age: u32,
    flight: &Flight,
    banks: &Banks,
    random: &mut SmallRng,
) -> Vec<EffectOperation> {
    let mut operations = Vec::new();
    if (20..50).contains(&age) {
        operations.push(spiral(flight.end, random.random_range(0..4096), banks));
    }
    for (birth, divisor) in GLOWS {
        let Some(tick) = age.checked_sub(birth) else {
            continue;
        };
        let base = flight.end + Vec3::new(0.0, -500.0, 0.0);
        let velocity = flight.velocity * -2.0;
        if tick == 0 {
            operations.push(glow(base, velocity, divisor));
        }
        if (30..40).contains(&tick) {
            // The sparkle uses the base after this tick's motion step.
            let center = base + velocity * (tick - 29) as f32;
            operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor::saved(0).unshifted(),
                    assets: SpriteChoice::Fixed(SMALL),
                    palettes: SpriteChoice::Fixed(banks.small),
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: SpriteScale::uniform(2.0),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: jitter(center, 400.0),
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..ParticleRecipe::DEFAULT
            }));
        }
        if (41..GLOW_TICKS).contains(&tick) {
            let center = base + velocity * 10.0;
            let (asset, palette) = if random.random_bool(0.5) {
                (LARGE, banks.large)
            } else {
                (SMALL, banks.small)
            };
            operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: EffectAnchor::saved(0).unshifted(),
                    assets: SpriteChoice::Fixed(asset),
                    palettes: SpriteChoice::Fixed(palette),
                    playback: SpritePlayback::Cycle { ticks: FALL_TICKS },
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: SpriteScale::uniform(2.0),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: jitter(center, 300.0),
                    // Native Y +100 per tick falls.
                    velocity: VectorSpread::Fixed {
                        value: Vec3::new(0.0, -100.0 * BATTLE_SCALE * BATTLE_RATE, 0.0),
                    },
                },
                ..ParticleRecipe::DEFAULT
            }));
        }
    }
    operations
}

/// Builds a sparkle that spirals from 1000 native units around and above `center` into it.
///
/// `angle` is the native start angle in `0..4096`.
fn spiral(center: Vec3, angle: u32, banks: &Banks) -> EffectOperation {
    let mut angle = angle as f32;
    let mut radius = 1000.0_f32;
    let mut height = 1000.0;
    let mut path = Vec::with_capacity(SPIRAL_TICKS);
    for _ in 0..SPIRAL_TICKS {
        path.push(world_vec(Vec3::new(
            (angle * Angle::RADIANS_PER_UNIT).sin() * radius,
            height,
            (angle * Angle::RADIANS_PER_UNIT).cos() * radius,
        )));
        // The radius loses a truncated tenth, the height 50 and the angle advances 128 per tick.
        radius -= (radius / 10.0).trunc();
        height -= 50.0;
        angle += 128.0;
    }
    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(0).unshifted(),
            assets: SpriteChoice::Fixed(LARGE),
            palettes: SpriteChoice::Fixed(banks.large),
            playback: SpritePlayback::Cycle {
                ticks: SPIRAL_TICKS as u16,
            },
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(center) + start,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a glow sphere at native `base` with its return `velocity` and scale `divisor`.
fn glow(base: Vec3, velocity: Vec3, divisor: f32) -> EffectOperation {
    let mut path = Vec::with_capacity(GLOW_TICKS as usize);
    let mut samples = Vec::with_capacity(GLOW_TICKS as usize);
    for tick in 0..GLOW_TICKS {
        // Ticks 31..=40 apply the motion steps of ticks 30..=39.
        let steps = tick.saturating_sub(30).min(10) as f32;
        let radius = (steps * 204.0 * Angle::RADIANS_PER_UNIT).sin() * 400.0;
        let angle = steps * 512.0 * Angle::RADIANS_PER_UNIT;
        path.push(world_vec(
            velocity * steps + Vec3::new(angle.sin() * radius, angle.cos() * radius, 0.0),
        ));
        let accumulator = match tick {
            0..=30 => 256 + 192 * tick,
            31..=41 => 6016,
            _ => 6016 - 256 * (tick - 41),
        };
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat((accumulator as f32 * 5.0 / divisor).trunc() / 4096.0),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        });
    }
    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(0).unshifted(),
            assets: SpriteChoice::Fixed(GLOW),
            palettes: SpriteChoice::Fixed(GLOW_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: GLOW_TICKS as u16,
            },
            track: Some(Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(base) + start,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}
