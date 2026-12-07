//! Prepares sprite births: bank and palette choice, placement and quad orientation.
//!
//! Particle bursts reuse the birth preparation for each particle. Submission
//! starts the sprite sequences with their tracks and facings.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    particle, EffectBindings, PreparedOperation,
};
use crate::effect::{
    recipe::{
        BasisFrame, SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback,
        SpriteRecipe, SpriteScale,
    },
    runtime::invocation::SpriteOrigin,
    sprite::{
        track::{self, SpriteTrackPlayback},
        Billboard, FacingBasis, SpriteDisplay, SpriteFacing, SpriteFrame,
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{panic::Location, sync::Arc};

/// Contains a sprite birth with resolved placement and optional particle inputs.
pub(in crate::effect::runtime::invocation) struct PreparedSprite {
    /// Catalog-owned source frames selected by the birth's display schedule.
    pub frames: Arc<[SpriteFrame]>,
    /// Birth-selected frame progression and finite display duration.
    pub display: SpriteDisplay,
    /// Definition-owned display color and opacity retained for this birth.
    pub color: SpriteColor,
    /// Definition-owned camera-local Z angular rate in radians per second.
    pub rotation_speed: f32,
    /// Birth-captured world anchor and camera-local placement.
    pub placement: Billboard,
    /// Authored identity and sampled anchor retained for diagnostics.
    pub origin: SpriteOrigin,
    /// Birth-owned motion and optional particle controllers, absent for ordinary sprites.
    pub particle: Option<particle::ParticleBirth>,
    /// Birth-selected property samples and offset-path orientation retained through the visual tail.
    pub track: Option<SpriteTrackPlayback>,
    /// Birth-selected quad orientation; absence uses the camera-facing basis.
    pub facing: Option<SpriteFacing>,
    /// Predecessor's last placement, shown before the birth placement.
    pub lead: Option<Billboard>,
}

/// Checks and prepares a sprite birth with its track and quad orientation.
pub(super) fn prepare(
    recipe: &SpriteRecipe,
    birth_index: u16,
    site: &'static Location<'static>,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    bindings: &EffectBindings,
) -> Result<PreparedOperation> {
    check(recipe, bindings)?;
    let recipe = recipe.clone();
    let authored_track = recipe.track.clone();
    let orientation = recipe.orientation.clone();
    let frame = anchors::orientation(&recipe.anchor, saved, sampler.recipient)?;
    let mut sprite = prepare_sprite(recipe, birth_index, site, sampler, saved, bindings, random)?;
    sprite.track = track::sample(&authored_track, &sprite.placement, random)?;
    sprite.facing = sample_facing(
        &orientation,
        frame,
        None,
        saved,
        sampler.recipient,
        birth_index,
        random,
    )?;
    Ok(PreparedOperation::Sprites {
        sprites: vec![sprite],
        recipient: sampler.recipient,
    })
}

/// Checks held frames, track lengths and fade ages against every selectable bank and palette.
///
/// Held frames must exist in their bank. Sprite tracks must match the display
/// duration, and fades must end before it.
pub(super) fn check(recipe: &SpriteRecipe, bindings: &EffectBindings) -> Result<()> {
    if recipe.track.is_none()
        && !matches!(recipe.playback, SpritePlayback::Hold { .. })
        && !matches!(recipe.color, SpriteColor::Fade { .. })
    {
        return Ok(());
    }
    for asset in recipe.assets.values() {
        for palette in recipe.palettes.values() {
            let frames = bindings
                .frames
                .get(&(*asset, *palette))
                .context("effect sprite binding is absent")?;
            let duration = match &recipe.playback {
                SpritePlayback::Bank => frames.len(),
                SpritePlayback::Hold { frame, ticks } => {
                    ensure!(
                        frame.values().iter().all(|frame| *frame < frames.len()),
                        "effect sprite held frame exceeds its bank"
                    );
                    usize::from(*ticks)
                }
                SpritePlayback::Cycle { ticks } => usize::from(*ticks),
            };
            if let Some(track) = &recipe.track {
                ensure!(
                    duration == track.samples.len(),
                    "effect sprite track count {} differs from bank {} palette {} display duration {}",
                    track.samples.len(),
                    asset.0,
                    palette,
                    duration
                );
            }
            if let SpriteColor::Fade { end, .. } = &recipe.color {
                ensure!(
                    usize::from(*end) < duration,
                    "effect sprite fade exceeds its display duration"
                );
            }
        }
    }
    Ok(())
}

/// Resolves sprite assets and captures placement before visual submission.
pub(super) fn prepare_sprite(
    recipe: SpriteRecipe,
    birth_index: u16,
    site: &'static Location<'static>,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    bindings: &EffectBindings,
    random: &mut SmallRng,
) -> Result<PreparedSprite> {
    let asset = sample_choice(&recipe.assets, birth_index, random)?;
    let palette = sample_choice(&recipe.palettes, birth_index, random)?;
    let frames = bindings
        .frames
        .get(&(asset, palette))
        .context("effect sprite binding is absent")?
        .clone();
    let display = match &recipe.playback {
        SpritePlayback::Bank => SpriteDisplay::Bank,
        SpritePlayback::Hold { frame, ticks } => SpriteDisplay::Hold {
            frame: sample_choice(frame, birth_index, random)?,
            ticks: *ticks,
        },
        SpritePlayback::Cycle { ticks } => SpriteDisplay::Cycle { ticks: *ticks },
    };
    let (mut captured, anchor) = sampler.sample(&recipe.anchor, saved, random)?;
    captured.offset += (recipe.offset * captured.scale).extend(0.0);
    captured.scale *= sample_scale(&recipe.scale, random);
    captured.roll += recipe.rotation.phase.sample(random);
    ensure!(
        captured.offset.is_finite() && captured.scale.is_finite() && captured.roll.is_finite(),
        "effect sprite placement is non-finite"
    );
    Ok(PreparedSprite {
        frames,
        display,
        color: recipe.color,
        rotation_speed: recipe.rotation.speed,
        placement: captured,
        origin: SpriteOrigin {
            asset,
            palette,
            site,
            anchor,
        },
        particle: None,
        track: None,
        facing: None,
        lead: None,
    })
}

/// Samples a birth's quad orientation after its placement and motion.
///
/// Camera-facing orientations consume no visual draws and return no facing.
/// `frame` is the anchor's world rotation. `velocity` is the particle's birth
/// velocity in Bevy world units; plain sprites pass none.
pub(super) fn sample_facing(
    orientation: &SpriteOrientation,
    frame: Quat,
    velocity: Option<Vec3>,
    saved: &CapturedAnchors,
    recipient: Option<usize>,
    birth_index: u16,
    random: &mut SmallRng,
) -> Result<Option<SpriteFacing>> {
    let (basis, angles, rates, track) = match orientation {
        SpriteOrientation::Camera => return Ok(None),
        SpriteOrientation::Euler {
            basis,
            angles,
            rates,
        } => (
            basis,
            particle::sample_vector(angles, birth_index, random)?,
            particle::sample_vector(rates, birth_index, random)?,
            None,
        ),
        SpriteOrientation::Track { basis, angles } => {
            (basis, Vec3::ZERO, Vec3::ZERO, Some(angles.clone()))
        }
    };
    let resolve = |source: &BasisFrame| match source {
        BasisFrame::Anchor => Ok(frame),
        BasisFrame::Slot(slot) => anchors::frame_rotation(slot, saved, recipient),
    };
    let (basis, frame) = match basis {
        SpriteBasis::View => (FacingBasis::View, Quat::IDENTITY),
        SpriteBasis::Frame(source) => (FacingBasis::World, resolve(source)?),
        SpriteBasis::Axis(source) => (FacingBasis::Axis, resolve(source)?),
        SpriteBasis::Velocity => {
            let direction = velocity
                .context("sprite velocity basis requires a particle birth")?
                .try_normalize()
                .context("sprite velocity basis requires a nonzero finite velocity")?;
            // The minimal turn keeps the quad's roll about the velocity deterministic.
            (
                FacingBasis::World,
                Quat::from_rotation_arc(Vec3::Y, direction),
            )
        }
    };
    ensure!(
        angles.is_finite() && rates.is_finite() && frame.is_finite(),
        "sprite orientation sample is non-finite"
    );
    Ok(Some(SpriteFacing {
        basis,
        frame,
        angles,
        rates,
        track,
    }))
}

/// Selects a bank, palette or source frame while preserving fixed and cyclic random state.
///
/// `T` is the bank identity, palette row or source-frame index selected at birth.
fn sample_choice<T: Clone>(
    choice: &SpriteChoice<T>,
    birth_index: u16,
    random: &mut SmallRng,
) -> Result<T> {
    let values = choice.values();
    let index = if values.len() <= 1 {
        0
    } else {
        match choice {
            SpriteChoice::Cycle(_) => usize::from(birth_index) % values.len(),
            _ => random.random_range(0..values.len()),
        }
    };
    values
        .get(index)
        .cloned()
        .context("effect sprite choices are empty")
}

/// Samples a sprite's quad-local X/Y multiplier from invocation-owned visual randomness.
pub(super) fn sample_scale(scale: &SpriteScale, random: &mut SmallRng) -> Vec2 {
    match scale {
        SpriteScale::Fixed { scale } => *scale,
        SpriteScale::UniformRange { min, max } => {
            let amount: f32 = random.random();
            Vec2::splat(min * (1.0 - amount) + max * amount)
        }
        SpriteScale::StretchedRange { min, max, stretch } => {
            let amount: f32 = random.random();
            stretch * (min * (1.0 - amount) + max * amount)
        }
        SpriteScale::RandomReflection { scale } => {
            let bits = random.random_range(0..4_u8);
            Vec2::new(
                scale.x * if bits & 1 == 0 { 1.0 } else { -1.0 },
                scale.y * if bits & 2 == 0 { 1.0 } else { -1.0 },
            )
        }
    }
}
