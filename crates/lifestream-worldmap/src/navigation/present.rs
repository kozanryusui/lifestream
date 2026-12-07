//! Projects world navigation sprites from script-visible actor state.
//!
//! This pass reads the active scene and fixed clock after the world camera has
//! published state; boot owns the images and the scene owns sprite entities.

use super::{
    marker::{MarkerTarget, BASE_FRAME, COMPACT_ALTERNATE_FRAME, EXPANDED_ALTERNATE_FRAME},
    NavigationAssets, NavigationBinding, NavigationKind, NavigationLayout, NavigationMode,
};
use crate::{
    frame::{self, WorldUiCamera},
    session::WorldSimulation,
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::UI_HEIGHT;
use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use lifestream_state::WorldMapArtwork;
use lifestream_types::WindowId;

/// Projects script-visible actors after the world camera and dialog have published state.
pub(crate) fn present(
    fixed: Res<Time<Fixed>>,
    assets: Res<NavigationAssets>,
    simulation: Res<WorldSimulation>,
    navigation: Res<NavigationMode>,
    dialogs: Res<DialogHost>,
    cameras: Query<&Camera, With<WorldUiCamera>>,
    mut sprites: Query<(
        &NavigationBinding,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let layout = NavigationLayout::new(
        &navigation,
        &dialogs.slot(&WindowId::FIRST).phase(),
        &frame::current(&cameras),
    );
    let expanded = layout.expanded;
    let visible = navigation.visible();
    let elapsed_ticks = fixed.elapsed().as_nanos() / fixed.timestep().as_nanos();
    for (binding, mut sprite, mut transform, mut visibility) in &mut sprites {
        // Native overlay Y grows downward; the Bevy UI camera grows upward.
        match &binding.kind {
            NavigationKind::Map(artwork) => {
                *visibility = if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                let size = Vec2::new(layout.scale * 9.0, layout.scale * 7.0);
                sprite.image = if expanded {
                    match artwork {
                        WorldMapArtwork::Original => assets.expanded_original.clone(),
                        WorldMapArtwork::Updated => assets.expanded_updated.clone(),
                    }
                } else {
                    assets.compact.clone()
                };
                sprite.rect = Some(if expanded {
                    Rect::new(1.0, 1.0, 215.0, 167.0)
                } else {
                    Rect::new(1.0, 1.0, 71.0, 55.0)
                });
                sprite.custom_size = Some(size);
                let center = layout.origin + size / 2.0;
                transform.translation =
                    Vec3::new(center.x, UI_HEIGHT - center.y, UiPlane::HELPER_Z);
            }
            NavigationKind::Marker(marker) => {
                let actor = match &marker.target {
                    MarkerTarget::Controlled => simulation
                        .controlled
                        .as_ref()
                        .and_then(|identity| simulation.actors.get(identity)),
                    MarkerTarget::Model(model) => simulation.actors.values().find(|actor| {
                        actor.model.as_ref() == Some(model)
                            && simulation.controlled.as_ref().is_none_or(|identity| {
                                simulation
                                    .actors
                                    .get(identity)
                                    .and_then(|actor| actor.model.as_ref())
                                    != Some(model)
                            })
                    }),
                };
                if let Some(actor) = actor.filter(|actor| visible && !actor.retained) {
                    let phase = elapsed_ticks + u128::from(marker.blink_offset_ticks);
                    let alternate = (phase / u128::from(marker.blink_half_period_ticks)) % 2 == 1;
                    sprite.rect = Some(if alternate {
                        if expanded {
                            EXPANDED_ALTERNATE_FRAME
                        } else {
                            COMPACT_ALTERNATE_FRAME
                        }
                    } else {
                        BASE_FRAME
                    });
                    let point = layout.point(&actor.position);
                    transform.translation =
                        Vec3::new(point.x, UI_HEIGHT - point.y, UiPlane::HELPER_Z + 1.0);
                    *visibility = Visibility::Inherited;
                } else {
                    *visibility = Visibility::Hidden;
                }
            }
        }
    }
}
