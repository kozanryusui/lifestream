//! Samples frozen image sources and view coordinates before batch submission.
//!
//! Capture preparation resolves actor and camera inputs after fixed publication.
//! Image allocation and slot publication occur only when the batch is submitted.

use super::{
    anchors::{self, AnchorSampler, CapturedAnchors},
    BatchInputs, PreparedOperation,
};
use crate::effect::{
    capture::{CaptureSelection, HistoryPlacement},
    position::PositionBinding,
    recipe::{CaptureRecipe, CaptureSubject, CaptureView, HistoryOrigin},
};

use anyhow::{anyhow, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Samples frozen image sources and view coordinates before batch submission.
pub(super) fn prepare(
    recipe: &CaptureRecipe,
    sampler: &AnchorSampler,
    saved: &CapturedAnchors,
    random: &mut SmallRng,
    inputs: &BatchInputs,
) -> Result<PreparedOperation> {
    let mut recipe = recipe.clone();
    let selection = match &recipe.subject {
        CaptureSubject::Arena(member) => CaptureSelection::Arena(*member),
        CaptureSubject::History { origin } => CaptureSelection::History(match origin {
            HistoryOrigin::Fixed(origin) => HistoryPlacement::Fixed(*origin),
            HistoryOrigin::Point(point) => HistoryPlacement::Point {
                position: sampler.sample(&point.anchor, saved, random)?.0.anchor,
                bounds: point.bounds,
            },
        }),
        CaptureSubject::Actor(anchor) => {
            let (source, _) = sampler.bind_position(anchor, saved, random, 1)?;
            let PositionBinding::Actor { entity, .. } = source else {
                return Err(anyhow!("actor capture requires a live model-point source"));
            };
            CaptureSelection::Actor(entity)
        }
    };
    if let CaptureView::LookAt {
        anchor,
        eye,
        focus,
        up,
        ..
    } = &mut recipe.view
    {
        let rotation = anchors::orientation(anchor, saved, sampler.recipient)?;
        *eye = rotation * *eye;
        *focus = rotation * *focus;
        *up = rotation * *up;
    }
    if let CaptureView::Native { anchor, matrix, .. } = &mut recipe.view {
        // Native world offsets reach anchor-local axes through the inverse frame
        // rotation; native (x, y, z) is Bevy (x, -y, -z), so the Bevy rotation
        // conjugates with that axis flip.
        let rotation = Mat3::from_quat(anchors::orientation(anchor, saved, sampler.recipient)?);
        let flip = Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));
        *matrix = *matrix * flip * rotation.transpose() * flip;
    }
    let origin = match &recipe.view {
        CaptureView::Scene => Vec3::ZERO,
        CaptureView::LookAt { anchor, .. }
        | CaptureView::Viewport { anchor }
        | CaptureView::Native { anchor, .. } => sampler.sample(anchor, saved, random)?.0.anchor,
    };
    Ok(PreparedOperation::CaptureImage {
        birth: inputs.capture_inputs.sample(
            inputs.root,
            recipe,
            selection,
            origin,
            inputs.meshes,
            inputs.materials,
        )?,
        recipient: sampler.recipient,
    })
}
