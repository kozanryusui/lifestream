//! Constructs actor-bound party status rows beneath the battle screen.
//!
//! Saved window colors drive chrome. Common panel resources supply native
//! captions, digits, separators and frames. Actor-bound child components retain
//! rendering ownership until the screen is removed.

use super::{
    reveal::PanelReveal, PanelName, PanelReady, PanelSeparator, ResourceDigits, ResourceField,
    TimerCaption,
};
use crate::art::{BattlePanelSprites, PanelCaption};
use crate::{
    combatant::{party::PartyMember, ActorIdentity, ActorSource},
    menu::hud::{
        bars::{BarResource, GaugeKind, PanelGauge, Underbar},
        MenuScreen,
    },
};
use lifestream_app::game::GameMemory;
use lifestream_ui::{
    clip::UiClipRect,
    draw::UiDrawTarget,
    gauge::UiGaugeFill,
    geometry::{UiPointCoordinates, UiRectLowRes},
    gradient::{UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    handles::UiScreenHandle,
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointLowRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};

/// Constructs status chrome in [`Last`] after fixed samples and the battle screen exist.
///
/// The windows start hidden; [`super::reveal::advance`] opens them.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    game: Res<GameMemory>,
    sprites: Res<BattlePanelSprites>,
    screens: Query<Entity, (With<MenuScreen>, Without<PanelReady>)>,
    actors: Query<(Entity, &ActorIdentity, &PartyMember)>,
) {
    for screen in &screens {
        let handle = UiScreenHandle { root: screen };
        let names = ui.spawn_screen_window_with_colors(
            &mut commands,
            &handle,
            UiWindowId::Battle { depth: 0 },
            UiRectLowRes::new(0.0, 166.0, 137.0, 56.0),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            (),
        );
        let resources = ui.spawn_screen_window_with_colors(
            &mut commands,
            &handle,
            UiWindowId::Battle { depth: 0 },
            UiRectLowRes::new(137.0, 166.0, 183.0, 56.0),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            (),
        );
        // Both windows open through the panel's rectangle, centered at panel X 160:
        // the name window's center is at 137 / 2 = 68.5, the resource window's at
        // 137 + 183 / 2 = 228.5.
        for (window, offset) in [(names.root, 91.5), (resources.root, -68.5)] {
            commands.entity(window).insert((
                PanelReveal {
                    offset,
                    updates: None,
                },
                UiClipRect {
                    size: Vec2::ZERO,
                    offset: Vec2::new(offset, 0.0),
                },
            ));
        }
        for (caption, target, x) in [
            (PanelCaption::Name, &names.surface, 14.0),
            (PanelCaption::Hp, &resources.surface, 7.0),
            (PanelCaption::Mp, &resources.surface, 73.0),
            (PanelCaption::Limit, &resources.surface, 103.0),
            (PanelCaption::Time, &resources.surface, 142.0),
            (PanelCaption::Wait, &resources.surface, 142.0),
            (PanelCaption::Barrier, &names.surface, 93.0),
        ] {
            if let Some(parts) = sprites.captions.get(&caption) {
                for part in parts {
                    let sprite = ui.atlas_sprite(
                        &mut commands,
                        target,
                        &part.sprite,
                        UiPointLowRes::new(x + part.offset, 3.0),
                        1.0,
                    );
                    match caption {
                        PanelCaption::Time => {
                            commands.entity(sprite).insert(TimerCaption { wait: false });
                        }
                        PanelCaption::Wait => {
                            commands
                                .entity(sprite)
                                .insert((TimerCaption { wait: true }, Visibility::Hidden));
                        }
                        _ => {}
                    }
                }
            }
        }
        for (actor, identity, member) in &actors {
            let ActorSource::Party { slot, .. } = &identity.source else {
                continue;
            };
            let row = slot.index() as f32 * 16.0;
            let mut text = Text::<FieldText>::new();
            text.text = member.initial.name.clone();
            let name = ui.mutable_text(
                &mut commands,
                &names.surface,
                text,
                FontColor::White,
                UiPointLowRes::new(14.0, 8.0 + row),
                1.0,
                1.0,
            );
            commands.entity(name.root).insert(PanelName { actor });
            for (field, x) in [
                (ResourceField::Hp, 7.0),
                (ResourceField::HpMaximum, 39.0),
                (ResourceField::Mp, 71.0),
            ] {
                let root = commands
                    .spawn((
                        ResourceDigits {
                            actor,
                            field,
                            shown: None,
                        },
                        Transform::from_translation(resources.surface.top_left_position(
                            UiPointLowRes::new(x, 8.0 + row).logical_point(),
                            1.0,
                        )),
                        Visibility::Inherited,
                        resources.surface.render_layers().clone(),
                    ))
                    .id();
                commands
                    .entity(resources.surface.content_root)
                    .add_child(root);
            }
            let slash = ui.atlas_sprite(
                &mut commands,
                &resources.surface,
                &sprites.slash,
                UiPointLowRes::new(35.0, 8.0 + row),
                1.0,
            );
            commands.entity(slash).insert(PanelSeparator { actor });
            for (kind, x) in [(GaugeKind::Limit, 104.0), (GaugeKind::Atb, 143.0)] {
                let Some(fill) = ui.framed_gauge(
                    &mut commands,
                    &resources.surface,
                    &sprites.frame,
                    UiGaugeFill {
                        width: 0.0,
                        argb: 0x80802050,
                    },
                    UiPointLowRes::new(x - 3.0, 9.0 + row),
                    UiPointLowRes::new(3.0, 1.0),
                    6.0,
                    1.0,
                ) else {
                    continue;
                };
                commands.entity(fill).insert(PanelGauge { actor, kind });
            }
            // Each frame half carries one four-pixel duration bar, three pixels right of the frame.
            for (kind, frame, y, fill_y) in [
                (GaugeKind::Barrier, &sprites.barrier_frame[0], 8.0, 1.0),
                (
                    GaugeKind::MagicBarrier,
                    &sprites.barrier_frame[1],
                    14.0,
                    0.0,
                ),
            ] {
                let Some(fill) = ui.framed_gauge(
                    &mut commands,
                    &names.surface,
                    frame,
                    UiGaugeFill {
                        width: 0.0,
                        argb: 0x80800000,
                    },
                    UiPointLowRes::new(95.0, y + row),
                    UiPointLowRes::new(3.0, fill_y),
                    4.0,
                    1.0,
                ) else {
                    continue;
                };
                commands.entity(fill).insert(PanelGauge { actor, kind });
            }
            for (kind, x, width) in [(BarResource::Hp, 7.0, 60.0), (BarResource::Mp, 70.0, 30.0)] {
                let rectangles = [UiGradientRect::new(
                    0.0,
                    0.0,
                    width,
                    2.0,
                    UiGradientCorners::from_argb(0x80500000, 0x80500000, 0x80000000, 0x80000000),
                )];
                let fill = ui.gradient_rects(
                    &mut commands,
                    &resources.surface,
                    &rectangles,
                    UiGradientBlendMode::Opaque,
                    UiPointLowRes::new(x, 16.0 + row),
                    1.0,
                );
                commands.entity(fill).insert(Underbar {
                    actor,
                    kind,
                    width,
                    shown: None,
                });
            }
        }
        commands.entity(screen).insert(PanelReady);
    }
}
