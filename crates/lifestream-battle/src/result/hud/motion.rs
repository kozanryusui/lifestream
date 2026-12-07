//! Interpolates result-panel motion and projects loot cursor visibility.
//!
//! Fixed result samples remain authoritative. Rendering converts native slide
//! units into logical viewport pixels, then Bevy UI camera axes. The result
//! screen owns its fade material and windows until scene teardown.

use super::{ResultCursor, ResultFade, ResultWindow};
use crate::{
    outcome::reward::RewardProgress,
    presentation,
    result::{selection::DropSelection, ResultMotion, ResultProgress},
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::UI_HEIGHT, canvas::UiCanvas, color::UiColorMaterial, window::UiWindow, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Presents result motion in [`Update`] before transform propagation.
///
/// EXP windows slide continuously between fixed samples. Loot fades use the
/// same fixed samples while windows retain their open coordinates.
pub(crate) fn present(
    time: Res<Time<Fixed>>,
    roots: Query<(
        &ResultProgress,
        &ResultMotion,
        &DropSelection,
        &RewardProgress,
    )>,
    mut windows: Query<
        (&ResultWindow, &UiWindow, &mut Transform, &mut Visibility),
        Without<ResultCursor>,
    >,
    mut cursors: Query<
        (&mut Transform, &mut Visibility),
        (With<ResultCursor>, Without<ResultWindow>),
    >,
    fades: Query<&MeshMaterial2d<UiColorMaterial>, With<ResultFade>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
) {
    let Ok((phase, motion, selection, rewards)) = roots.single() else {
        return;
    };
    let Some(proposal) = (match rewards {
        RewardProgress::Prepared(proposal) => Some(proposal),
        _ => None,
    }) else {
        return;
    };
    let fraction = time.overstep_fraction();
    let offset = motion.previous + (motion.current - motion.previous) * fraction;
    let loot = matches!(
        phase,
        ResultProgress::OpeningLoot | ResultProgress::Loot | ResultProgress::Closing
    );
    let experience = matches!(
        phase,
        ResultProgress::OpeningExperience
            | ResultProgress::AwaitExperience
            | ResultProgress::Experience
            | ResultProgress::OpeningLoot
    );
    let slide = 20.0
        + if matches!(phase, ResultProgress::OpeningLoot) {
            80.0 - offset
        } else {
            offset
        };
    for (kind, window, mut transform, mut visibility) in &mut windows {
        let position = match kind {
            ResultWindow::ExperienceHeader => Some((0.0, 35.0 - slide * 35.0 / 20.0)),
            ResultWindow::ExperienceTotal { ap: false } => {
                Some((147.0 - slide * 147.0 / 20.0, 35.0))
            }
            ResultWindow::ExperienceTotal { ap: true } => Some((slide * 141.0 / 20.0, 35.0)),
            ResultWindow::Party { slot } => {
                Some((0.0, (*slot as f32 * 60.0 + 60.0) * slide / 20.0))
            }
            ResultWindow::Loot | ResultWindow::Capacity => None,
        };
        if let Some((x, y)) = position {
            // Logical viewport Y grows down; the Bevy UI camera's Y grows up.
            transform.translation.x = x + window.width / 2.0;
            transform.translation.y = UI_HEIGHT - y - window.height / 2.0;
        }
        let visible = match kind {
            ResultWindow::Loot => loot,
            ResultWindow::Capacity => {
                matches!(phase, ResultProgress::Loot) && selection.capacity.is_some()
            }
            _ => experience,
        };
        visibility.set_if_neq(presentation::shown(visible));
    }
    let first = selection
        .cursor
        .saturating_sub(4)
        .min(proposal.drops.len().saturating_sub(4));
    let (x, y) = if selection.cursor == 0 {
        (0.0, 67.0)
    } else if selection.cursor == proposal.drops.len() + 1 {
        (0.0, 217.0)
    } else {
        (
            17.0,
            89.0 + selection.cursor.saturating_sub(1 + first) as f32 * 34.0,
        )
    };
    let canvas = UiCanvas::new(RenderLayers::layer(UiPlane::Menu.id()), UI_HEIGHT);
    for (mut transform, mut visibility) in &mut cursors {
        transform.translation =
            canvas.cursor_hand_position(UiPointLowRes::new(x, y), UiPlane::CONTENT_Z + 165.0);
        visibility.set_if_neq(presentation::shown(
            matches!(phase, ResultProgress::Loot) && !proposal.drops.is_empty(),
        ));
    }
    let alpha = match phase {
        ResultProgress::OpeningLoot | ResultProgress::Closing => offset / 80.0,
        ResultProgress::Complete => 1.0,
        _ => 0.0,
    };
    for handle in &fades {
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.color = Color::srgba(0.0, 0.0, 0.0, alpha.clamp(0.0, 1.0));
        }
    }
}
