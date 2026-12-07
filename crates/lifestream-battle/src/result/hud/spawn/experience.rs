//! Constructs EXP and AP result panels with actor-bound content.
//!
//! The result screen owns every window and actor binding. Construction uses
//! physical party slots; rendering supplies sampled EXP and final saved values.

use super::super::{
    ExperienceGauge, PartyField, ResultLabel, ResultNumber, ResultWindow, UnitMark,
};
use crate::combatant::{party::PartyMember, ActorIdentity, ActorSource};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_ui::{gauge::UiGaugeStyle, resources::UiPortraitSize};
use lifestream_ui::{
    geometry::UiRectLowRes, handles::UiScreenHandle, resources::FontColor, window::UiWindowId,
    LifestreamUi, UiPointLowRes, WindowMode,
};

/// Builds EXP totals and physical party rows after result initialization.
pub(super) fn spawn(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
    actors: &Query<(Entity, &PartyMember, &ActorIdentity)>,
) {
    let header = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Reward { depth: 8 },
        UiRectLowRes::new(0.0, 0.0, 320.0, 35.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        ResultWindow::ExperienceHeader,
    );
    let label = ui.mutable_label(
        commands,
        &header.surface,
        "",
        FontColor::White,
        UiPointLowRes::new(14.0, 13.0),
        1.0,
        1.0,
    );
    commands
        .entity(label.root)
        .insert(ResultLabel::Heading { loot: false });
    for ap in [false, true] {
        let pane = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            // The EXP pane covers the AP pane's overlapping left edge.
            UiWindowId::Reward {
                depth: if ap { 8 } else { 9 },
            },
            UiRectLowRes::new(
                if ap { 141.0 } else { 0.0 },
                35.0,
                if ap { 179.0 } else { 176.0 },
                26.0,
            ),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            ResultWindow::ExperienceTotal { ap },
        );
        let label = ui.mutable_label(
            commands,
            &pane.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(if ap { 60.0 } else { 29.0 }, 7.0),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ResultLabel::Kernel {
            entry: if ap { 0x14 } else { 0x13 },
        });
        super::digit_root(
            commands,
            &pane.surface,
            UiPointLowRes::new(87.0, 9.0),
            if ap {
                ResultNumber::ApTotal
            } else {
                ResultNumber::ExperienceTotal
            },
            // The "p" sits at native (141, 10), after the nine six-pixel digit slots.
            Some((UnitMark::Points, Vec2::new(54.0, 1.0))),
        );
    }
    for slot in 0..3 {
        let row = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            UiWindowId::Reward { depth: 8 },
            UiRectLowRes::new(0.0, 60.0 + slot as f32 * 60.0, 320.0, 60.0),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            ResultWindow::Party { slot },
        );
        let Some((actor, member, _)) = actors.iter().find(|(_, _, identity)| {
            matches!(&identity.source,
                ActorSource::Party { slot: physical, .. } if physical.index() == slot)
        }) else {
            continue;
        };
        ui.portrait(
            commands,
            &row.surface,
            &member.initial.identity,
            &UiPortraitSize::Summary,
            UiPointLowRes::new(18.0, 5.0),
            1.0,
        );
        let name = ui.mutable_label(
            commands,
            &row.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(72.0, 12.0),
            1.0,
            1.0,
        );
        commands
            .entity(name.root)
            .insert(ResultLabel::Name { actor });
        for (entry, x, y) in [(9, 189.0, 10.0), (0x2b, 89.0, 37.0), (0x2c, 154.0, 37.0)] {
            let label = ui.mutable_label(
                commands,
                &row.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(x, y),
                1.0,
                1.0,
            );
            commands
                .entity(label.root)
                .insert(ResultLabel::Kernel { entry });
        }
        for (field, x, y) in [
            (PartyField::Current, 225.0, 13.0),
            (PartyField::Next, 225.0, 39.0),
            (PartyField::Level, 120.0, 39.0),
        ] {
            // The EXP values end in a "p" at native x 285, after ten six-pixel digit slots.
            let unit = (!matches!(field, PartyField::Level))
                .then_some((UnitMark::Points, Vec2::new(60.0, 1.0)));
            super::digit_root(
                commands,
                &row.surface,
                UiPointLowRes::new(x, y),
                ResultNumber::Party { actor, field },
                unit,
            );
        }
        // The result screen uses the main menu's next-level gauge; its fill
        // spans 61 logical pixels.
        if let Some(gauge) = ui.horizontal_gauge(
            commands,
            &row.surface,
            UiPointLowRes::new(224.0, 26.0),
            61.0,
            0.0,
            &UiGaugeStyle::Experience,
            1.0,
        ) {
            commands.entity(gauge).insert(ExperienceGauge { actor });
        }
    }
}
