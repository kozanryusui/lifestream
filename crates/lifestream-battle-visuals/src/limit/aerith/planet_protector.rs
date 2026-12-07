//! Defines Planet Protector's falling star spirals, outward stars and arena tint.
//!
//! [`PlanetProtector`] runs a branch for each result recipient, all starting
//! together, and an invocation-wide sound and arena timeline. Each branch
//! captures the recipient's attachment point; five emitters spiral stars down
//! around it, and twenty stars burst outward when its result shows.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures each recipient's attachment point and modulates the arena by raw RGB `(128, 96, 0)` over ten frames. |
//! | 25, 30, 35, 40, 45 | Starts a spiral emitter at each recipient; each emits two stars per frame for twenty frames. |
//! | 32 | Plays sound `0x7d` at the recipients' center. |
//! | 70 | Births twenty outward stars at each recipient, reveals each result and returns the arena tint over ten frames. |
//! | 80 | Ends the effect; stars finish their lifetimes. |
//!
//! # Spiral stars
//!
//! Emitter `e` starts at radius `5000`, phase `e * 0x1000 / 5` (`0x1000` per
//! turn), native height `-(4500 + random(1000))` above the ground and vertical
//! speed `0x226`. Its turn direction and roll are random. For each star it
//! places the star at the ground point plus native `(r sin p, y, r cos p)`,
//! then multiplies `r` by `0xd00 / 0x1000` while above `500`, adds
//! `0x21555 / r` to the phase, adds the speed to `y`, multiplies the speed by
//! `0xe00 / 0x1000` while above `30` and adds `0x100` to the roll. Stars stay in
//! place and draw four times, from the frame after their birth, with life
//! `7, 5, 3, 1` or `8, 6, 4, 2`; brightness
//! and scale are `life / 8` of raw RGB `128` and a random Q12 scale of
//! `0x800..=0x17ff`.
//!
//! # Outward stars
//!
//! Each outward star starts at the captured point with native velocity
//! `(0, -(300 + random(200)), 0)` turned by a random pitch of
//! `-0x400..=0x3ff` and a random yaw. The velocity is multiplied by
//! `0xe00 / 0x1000` after each frame. A star holds raw RGB `128` for
//! `5 + random(5)` frames and then fades over five frames; its roll advances
//! `0x100` per frame from a random start.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`.
//!
//! # Arena tint
//!
//! The stage color is raw RGB `(128, 96, 0)` and the stage fade moves to
//! `0x800`, which multiplies the arena by white mixed halfway toward the color,
//! about `(0.75, 0.69, 0.5)`.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample,
        SoundPlacement, SoundRecipe, SpriteAngle, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteRotation, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the star bank and the dispatch entry.
pub(crate) static PLANET_PROTECTOR: EffectScript = EffectScript {
    name: "planet-protector",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/limit/s_guard/stars.s",
        SpriteTextures::Single("ff7/data/battle/s_guard.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&PLANET_PROTECTOR_START),
};

/// Supplies the state cloned at each Planet Protector invocation.
static PLANET_PROTECTOR_START: PlanetProtector = PlanetProtector {
    emitters: Vec::new(),
    stars: Vec::new(),
};

/// Spirals stars down at each recipient, bursts stars outward and tints the arena.
#[derive(Clone)]
struct PlanetProtector {
    /// Active spiral emitters with their recipient branch index.
    emitters: Vec<(usize, Spiral)>,
    /// Spiral stars born on the current frame with their recipient branch index, started on the next frame.
    stars: Vec<(usize, EffectOperation)>,
}

/// Holds a spiral emitter's native state between births.
#[derive(Clone)]
struct Spiral {
    /// Remaining emission frames.
    ticks: u32,
    /// Native radius in units.
    radius: i32,
    /// Signed phase in units of `0x1000` per turn; the sign selects the turn direction.
    phase: i32,
    /// Phase sign, `1` or `-1`.
    direction: i32,
    /// Native Y above the ground; negative values are up.
    height: i32,
    /// Native vertical speed per star, positive downward.
    speed: i32,
    /// Roll in units of `0x1000` per turn.
    roll: i32,
    /// Q12 star scale.
    scale: i32,
}

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Lists the branch ages that start spiral emitters.
const EMITTER_AGES: [u32; 5] = [25, 30, 35, 40, 45];

/// Defines the branch age of the outward burst and the result.
const BURST_AGE: u32 = 70;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 80;

/// Defines the stage color: raw RGB (128, 96, 0).
const TINT: Vec3 = color::flat_rgb(IVec3::new(128, 96, 0));

/// Lists the display brightness of stars born with life 7: life / 8.
const ODD_COLORS: [Vec4; 4] = [
    Vec4::new(7.0 / 8.0, 7.0 / 8.0, 7.0 / 8.0, 1.0),
    Vec4::new(5.0 / 8.0, 5.0 / 8.0, 5.0 / 8.0, 1.0),
    Vec4::new(3.0 / 8.0, 3.0 / 8.0, 3.0 / 8.0, 1.0),
    Vec4::new(1.0 / 8.0, 1.0 / 8.0, 1.0 / 8.0, 1.0),
];

/// Lists the display brightness of stars born with life 8: life / 8.
const EVEN_COLORS: [Vec4; 4] = [
    Vec4::ONE,
    Vec4::new(6.0 / 8.0, 6.0 / 8.0, 6.0 / 8.0, 1.0),
    Vec4::new(4.0 / 8.0, 4.0 / 8.0, 4.0 / 8.0, 1.0),
    Vec4::new(2.0 / 8.0, 2.0 / 8.0, 2.0 / 8.0, 1.0),
];

/// Returns the arena tint weight for an age: the stage fade `0x800` maps to `0x80 / 0xff`.
fn tint(age: u32) -> f32 {
    let peak = color::stage_weight(0x800);
    // Both ramps step linearly over ten frames.
    if age < BURST_AGE {
        peak * (age + 1).min(10) as f32 / 10.0
    } else {
        peak * (1.0 - (age + 1 - BURST_AGE) as f32 / 10.0).max(0.0)
    }
}

impl PlanetProtector {
    /// Builds a spiral star with life 7 or 8 at its native offset from the ground point.
    fn star(spiral: &Spiral, life: i32) -> EffectOperation {
        let angle = Angle(spiral.direction * spiral.phase).radians();
        // Native (r sin p, y, r cos p) with negated Y and Z, times 0.01.
        let offset = Vec3::new(
            spiral.radius as f32 * angle.sin(),
            -(spiral.height as f32),
            -(spiral.radius as f32) * angle.cos(),
        ) * BATTLE_SCALE;
        let lives: [i32; 4] = [life, life - 2, life - 4, life - 6];
        let samples = lives
            .iter()
            .map(|life| SpriteSample {
                offset: Vec2::ZERO,
                // Q12 scale times life / 8.
                scale: Vec2::splat(*life as f32 / 8.0),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            })
            .collect::<Vec<_>>();
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: 4,
                },
                color: SpriteColor::Steps(if life == 7 { &ODD_COLORS } else { &EVEN_COLORS }),
                anchor: EffectAnchor::saved(0).ground().unshifted(),
                scale: SpriteScale::uniform(Q12(spiral.scale).to_f32()),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Fixed {
                        angle: -Angle(spiral.roll).radians(),
                    },
                    speed: 0.0,
                },
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: offset },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds an outward star with random velocity, scale, roll and hold time.
    fn burst(context: &mut EffectContext) -> EffectOperation {
        let hold = 5 + context.random.random_range(0..5_u16);
        let scale = 0x800 + context.random.random_range(0..0x1000);
        let pitch = Angle(context.random.random_range(-0x400..0x400)).radians();
        let yaw = Angle(context.random.random_range(0..0x1000)).radians();
        let speed = (300 + context.random.random_range(0..200)) as f32;
        // Pitch then yaw turn native (0, -v, 0) to (-v sin p sin y, -v cos p, -v sin p cos y);
        // Bevy negates Y and Z and scales by 0.01, and motion advances 1/30 per frame.
        let velocity = Vec3::new(
            -pitch.sin() * yaw.sin(),
            pitch.cos(),
            pitch.sin() * yaw.cos(),
        ) * speed
            * BATTLE_SCALE
            * BATTLE_RATE;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: hold + 5,
                },
                // Raw RGB 128 falls by 128 / 5 per fade frame, to 25.6 on the last frame.
                color: SpriteColor::Fade {
                    from: Vec4::ONE,
                    to: Vec4::new(0.2, 0.2, 0.2, 1.0),
                    start: hold,
                    end: hold + 4,
                },
                anchor: EffectAnchor::saved(0).unshifted(),
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                // Roll 0x100 per battle frame is 0x100 * 15 / 0x1000 turns per second.
                rotation: SpriteRotation {
                    phase: SpriteAngle::Random,
                    speed: -Angle(0x100).radians() * 15.0,
                },
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: velocity },
            },
            // Native velocity damping 0xe00 / 0x1000 follows each displacement.
            velocity_scale: Vec3::splat(Q12(0xe00).to_f32()),
            integrator: ParticleIntegrator::PositionFirst,
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for PlanetProtector {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..BURST_AGE + 10).map(tint).collect()),
                    color: TINT,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age == 32 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x7d,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
            if branch_age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(0),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
            }
            if let Some(emitter) = EMITTER_AGES.iter().position(|start| *start == branch_age) {
                // Five emitters split the turn evenly: e * 0x1000 / 5.
                let phase = Q12::ratio(emitter as i32, 5).0;
                let spiral = Spiral {
                    ticks: 20,
                    radius: 5000,
                    phase,
                    direction: if context.random.random_bool(0.5) {
                        -1
                    } else {
                        1
                    },
                    height: -(4500 + context.random.random_range(0..1000)),
                    speed: 0x226,
                    roll: context.random.random_range(0..0x1000),
                    scale: 0x800 + context.random.random_range(0..0x1000),
                };
                self.emitters.push((recipient, spiral));
            }
            if branch_age == BURST_AGE {
                for birth in 0..20 {
                    let operation = Self::burst(context);
                    context.branch(Some(recipient), birth).start(operation)?;
                }
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        // Stars born on the previous frame draw from this frame on.
        for (recipient, operation) in self.stars.drain(..) {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        for (recipient, spiral) in &mut self.emitters {
            if spiral.ticks == 0 {
                continue;
            }
            spiral.ticks -= 1;
            for life in [7, 8] {
                self.stars.push((*recipient, Self::star(spiral, life)));
                if spiral.radius > 500 {
                    spiral.radius = Q12(spiral.radius).mul(0xd00);
                }
                // The radius stays at least 406, so the division is always defined.
                spiral.phase += 0x21555_i32.checked_div(spiral.radius).unwrap_or(0);
                spiral.height += spiral.speed;
                if spiral.speed > 30 {
                    spiral.speed = Q12(0xe00).mul(spiral.speed);
                }
                spiral.roll += 0x100;
            }
        }
        self.emitters.retain(|(_, spiral)| spiral.ticks > 0);
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
