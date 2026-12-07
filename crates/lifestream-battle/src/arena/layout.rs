//! Selects arena mesh instances and their transform tracks.
//!
//! The stage companion selects a layout during preparation. Mesh and track
//! references are checked before scene acceptance. Tracks publish parent-local
//! transforms; the stage-wide native Y shift belongs to the geometry root.

use super::motion::{StageAxis, StageMotion};
use crate::catalog::BATTLE_SCALE;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{StageDrawStyle, StagePresentation};

/// Supplies transform definitions and ordered mesh instances to scene construction.
pub(crate) struct StageLayout {
    /// Style-owned tracks whose indices stay authoritative throughout the scene.
    pub tracks: Vec<StageMotion>,
    /// Mesh submissions with checked zero-based member and track indices.
    pub draws: Vec<StageDraw>,
    /// Style-owned choice to draw enemy and auxiliary models through stage track 1.
    ///
    /// Only the scrolling-pairs style (style 2) sets it. Other styles draw
    /// enemies through track 0 and auxiliary models through the view. A view
    /// turn then turns auxiliary models with the stage, and [`super::carry`]
    /// moves them with the track oscillation.
    pub auxiliary_on_stage: bool,
}

/// Selects a source mesh member and a parent transform track.
pub(crate) struct StageDraw {
    /// Zero-based polygon member index supplied by the stage layout.
    pub member: usize,
    /// Zero-based track index checked against the layout's track list.
    pub track: usize,
    /// Style-owned sky membership: sky-hiding leases hide this draw.
    ///
    /// Every style except the scrolling pairs draws stage meshes 2 through 4
    /// (members 1 through 3) as the sky that the original's stage flag 4 hides.
    pub sky: bool,
}

/// Adds source-ordered mesh submissions after checking member and track references.
fn add_draws(
    layout: &mut StageLayout,
    count: usize,
    members: &[usize],
    track: usize,
) -> Result<()> {
    ensure!(
        layout.tracks.get(track).is_some(),
        "missing stage transform track"
    );
    for member in members {
        ensure!(
            *member < count,
            "stage style requests missing mesh {}",
            member.saturating_add(1)
        );
        layout.draws.push(StageDraw {
            member: *member,
            track,
            sky: false,
        });
    }
    Ok(())
}

/// Builds the companion-selected track layout with checked mesh references.
pub(crate) fn prepare(presentation: &StagePresentation, count: usize) -> Result<StageLayout> {
    let pairs = matches!(presentation.style, StageDrawStyle::ScrollingPairs);
    let mut layout = StageLayout {
        tracks: vec![StageMotion::Stationary; 10],
        draws: Vec::new(),
        auxiliary_on_stage: pairs,
    };
    match presentation.style {
        StageDrawStyle::Partitioned | StageDrawStyle::AlternatePartitioned => {
            let partition = usize::from(presentation.partition);
            ensure!(
                count >= 4
                    && partition >= 5
                    && partition <= count.checked_add(1).context("stage mesh count overflow")?,
                "stage mesh partition is invalid"
            );
            let members: Vec<_> = std::iter::once(0)
                .chain(4..partition - 1)
                .chain(1..4)
                .chain(partition - 1..count)
                .collect();
            add_draws(&mut layout, count, &members, 0)?;
        }
        StageDrawStyle::ScrollingLayers => {
            let track = layout
                .tracks
                .first_mut()
                .context("missing stage track zero")?;
            *track = StageMotion::Jitter {
                short_counter: 0,
                long_counter: 16,
                position: 0,
            };
            add_draws(&mut layout, count, &[0, 4, 5, 6, 10], 0)?;
            add_draws(&mut layout, count, &[3, 2, 1], 1)?;
            // Eight 10000-unit segments cover the train's scrolling surroundings
            // from -40000 to 40000. The original keeps the positions in 16 bits,
            // so T2 never reaches its endpoint 40000 and T9 sweeps the whole
            // 16-bit range; its wall ends about 10000 units early on one side.
            // Here the positions do not overflow and the wall stays continuous.
            for (track, start) in [
                (2, 30000),
                (3, 20000),
                (4, 10000),
                (5, 0),
                (6, -10000),
                (7, -20000),
                (8, -30000),
                (9, -40000),
            ] {
                let motion = layout
                    .tracks
                    .get_mut(track)
                    .context("missing scrolling stage track")?;
                *motion = StageMotion::Scroll {
                    axis: StageAxis::Z,
                    position: start,
                    restart: start,
                    endpoint: start + 10000,
                    step: 1000,
                };
                add_draws(&mut layout, count, &[7, 8, 9], track)?;
            }
        }
        StageDrawStyle::ScrollingPairs => {
            for (track, counter, members) in [(0, 0, [0, 6]), (1, 16, [1, 7])] {
                let motion = layout
                    .tracks
                    .get_mut(track)
                    .context("missing oscillating stage track")?;
                *motion = StageMotion::Oscillate {
                    counter,
                    position: 0,
                };
                add_draws(&mut layout, count, &members, track)?;
            }
            for (track, start, endpoint) in [(2, 0, -12500), (4, 12500, 0)] {
                let motion = layout
                    .tracks
                    .get_mut(track)
                    .context("missing vertical scrolling stage track")?;
                *motion = StageMotion::Scroll {
                    axis: StageAxis::Y,
                    position: start,
                    restart: start,
                    endpoint,
                    step: -100,
                };
                add_draws(&mut layout, count, &[2, 3, 4, 8, 9], track)?;
            }
            add_draws(&mut layout, count, &[5], 3)?;
        }
        StageDrawStyle::RotatingLayers => {
            add_draws(&mut layout, count, &[0, 1, 2, 3], 0)?;
            for (track, step, member) in [(1, 1, 4), (2, 2, 5), (3, 4, 6)] {
                let motion = layout
                    .tracks
                    .get_mut(track)
                    .context("missing rotating stage track")?;
                *motion = StageMotion::Rotate {
                    axis: StageAxis::Y,
                    angle: 0,
                    step,
                    offset: Vec3::ZERO,
                };
                add_draws(&mut layout, count, &[member], track)?;
            }
        }
        StageDrawStyle::Planetary => {
            add_draws(&mut layout, count, &[0, 4, 1], 0)?;
            add_draws(&mut layout, count, &[2, 3], 4)?;
            for (track, step) in [(1, 8), (2, 6), (3, 4)] {
                let motion = layout
                    .tracks
                    .get_mut(track)
                    .context("missing planetary stage track")?;
                *motion = StageMotion::Rotate {
                    axis: StageAxis::Z,
                    angle: 0,
                    step,
                    // Native local Y -2500 becomes positive Bevy local Y; the track spins about it.
                    offset: Vec3::new(0.0, 2500.0 * BATTLE_SCALE, 0.0),
                };
            }
            add_draws(&mut layout, count, &[7], 3)?;
        }
    }
    // The scrolling pairs draw meshes 2 through 4 as moving scenery that the sky flag does not hide.
    for draw in &mut layout.draws {
        draw.sky = !pairs && (1..=3).contains(&draw.member);
    }
    Ok(layout)
}
