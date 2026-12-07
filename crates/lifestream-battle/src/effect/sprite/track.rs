//! Publishes finite sprite property samples to material-bound visual parts.
//!
//! Birth preparation samples offset-path orientation from the invocation's visual
//! stream. The sprite sequence owns age and lifetime. Fixed publication selects
//! adjacent samples; billboard presentation interpolates them against its camera.
//! Invalid age or part ownership logs and retires the sequence.

use super::{Billboard, SpriteSequence};
use crate::effect::recipe::{RadialSample, SpriteSample, SpriteTrack, TrackPlane};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use log::error;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Retains birth-selected path orientation alongside immutable property samples.
///
/// The effect executor inserts this on the sequence controller. [`publish`] reads
/// it until exhaustion or cancellation; the sequence's clock stays authoritative.
#[derive(Component, Clone)]
pub(crate) struct SpriteTrackPlayback {
    /// Definition-owned samples in the sequence's 15 Hz frame order.
    pub samples: Arc<[SpriteSample]>,
    /// Birth-selected offset-path angle in track-plane radians.
    pub angle: f32,
    /// Definition-owned plane that sample offsets lie in.
    pub plane: TrackPlane,
}

/// Supplies fixed property endpoints to billboard presentation.
///
/// [`publish`] replaces this on visual parts after clocks and births. Rendering
/// interpolates it until the next fixed publication; scope removal cancels it.
#[derive(Component)]
pub(crate) struct SpriteSamples {
    /// Scene-owned root supplying pause state during presentation.
    pub root: Entity,
    /// Publisher-owned preceding properties with offset rotated into track-plane world units.
    pub previous: SpriteSample,
    /// Publisher-owned current properties with offset rotated into track-plane world units.
    pub current: SpriteSample,
    /// Definition-owned plane that both offsets lie in.
    pub plane: TrackPlane,
}

/// Samples a track's path orientation before its birth batch reaches presentation.
///
/// Absent tracks consume no visual draws. Call independently for each particle
/// after sampling its anchor. Numeric composition checks finish here so
/// an invalid authored path aborts the batch before creating visual entities.
pub(crate) fn sample(
    track: &Option<Arc<SpriteTrack>>,
    placement: &Billboard,
    random: &mut SmallRng,
) -> Result<Option<SpriteTrackPlayback>> {
    let Some(track) = track else {
        return Ok(None);
    };
    let angle = track.orientation.sample(random);
    let rotation = Mat2::from_angle(angle);
    for sample in track.samples.iter() {
        let offset = placement.offset + (rotation * sample.offset).extend(0.0);
        ensure!(
            offset.is_finite()
                && (placement.scale * sample.scale).is_finite()
                && (placement.roll + sample.roll).is_finite(),
            "sprite track composition is non-finite"
        );
        if let RadialSample::Offset { distance } = &sample.radial {
            ensure!(
                (placement.radial + distance).is_finite(),
                "sprite track radial composition is non-finite"
            );
        }
    }
    Ok(Some(SpriteTrackPlayback {
        samples: track.samples.clone(),
        angle,
        plane: track.plane,
    }))
}

/// Publishes adjacent properties after sprite clocks and births in [`FixedUpdate`].
///
/// Birth publishes sample zero twice. Pause retains the sequence's age and
/// rendering selects its current endpoint. Invalid samples or absent parts retire
/// the sequence hierarchy so its effect owner can drain.
pub(crate) fn publish(
    mut commands: Commands,
    controllers: Query<(Entity, &SpriteSequence, &SpriteTrackPlayback)>,
    mut parts: Query<Option<&mut SpriteSamples>, (With<Billboard>, Without<SpriteSequence>)>,
) {
    for (entity, sequence, track) in &controllers {
        let endpoints = track
            .samples
            .get(sequence.frame.saturating_sub(1))
            .zip(track.samples.get(sequence.frame));
        let Some((previous, current)) = endpoints else {
            error!(
                "Battle sprite track aborted: sample is absent at frame {}",
                sequence.frame
            );
            commands.entity(entity).despawn();
            continue;
        };
        let mut previous = previous.clone();
        let mut current = current.clone();
        let rotation = Mat2::from_angle(track.angle);
        previous.offset = rotation * previous.offset;
        current.offset = rotation * current.offset;
        for part in &sequence.parts {
            let Ok(samples) = parts.get_mut(*part) else {
                error!("Battle sprite track aborted: visual part is absent");
                commands.entity(entity).despawn();
                break;
            };
            if let Some(mut samples) = samples {
                samples.previous = previous.clone();
                samples.current = current.clone();
            } else {
                commands.entity(*part).insert(SpriteSamples {
                    root: sequence.root,
                    previous: previous.clone(),
                    current: current.clone(),
                    plane: track.plane,
                });
            }
        }
    }
}
