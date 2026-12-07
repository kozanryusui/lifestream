//! Constructs result growth banners and their retained text and orb bindings.
//!
//! Windows retire with the result screen. Notice clocks control their visibility
//! after construction; the UI toolkit owns borders, text and orb geometry.

use super::{LimitName, NoticeIcon, NoticeName, NoticeWindow};
use crate::{
    combatant::{party::PartyMember, ActorIdentity, ActorSource},
    result::hud::ResultLabel,
};
use lifestream_app::game::GameMemory;
use lifestream_ui::{
    geometry::UiRectLowRes, handles::UiScreenHandle, resources::FontColor, window::UiWindowId,
    LifestreamUi, UiPointLowRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::MateriaCategory;

/// Builds hidden banners after result initialization in the construction schedule.
pub(in crate::result::hud) fn spawn(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    root: Entity,
    game: &GameMemory,
    actors: &Query<(Entity, &PartyMember, &ActorIdentity)>,
) {
    let mut banners = vec![(root, NoticeWindow::Master, 108.0, 13.0, 109.0, 38.0)];
    for (actor, _, identity) in actors {
        let ActorSource::Party { slot, .. } = &identity.source else {
            continue;
        };
        let slot = slot.index();
        let row = 60.0 + slot as f32 * 60.0;
        banners.push((
            actor,
            NoticeWindow::Level { actor, slot },
            29.0,
            row + 32.0,
            64.0,
            22.0,
        ));
        banners.push((
            actor,
            NoticeWindow::Materia { actor, slot },
            125.0,
            row + 4.0,
            104.0,
            35.0,
        ));
        banners.push((
            actor,
            NoticeWindow::Limit { actor, slot },
            125.0,
            row + 4.0,
            109.0,
            38.0,
        ));
    }
    for (owner, kind, x, y, width, height) in banners {
        let level = matches!(kind, NoticeWindow::Level { .. });
        let master = matches!(kind, NoticeWindow::Master);
        let limit = matches!(kind, NoticeWindow::Limit { .. });
        let window = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            UiWindowId::Reward { depth: 14 },
            UiRectLowRes::new(x, y, width, height),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            kind,
        );
        commands.entity(window.root).insert(Visibility::Hidden);
        if level {
            ui.label(
                commands,
                &window.surface,
                ui.text.game.menu.level_up,
                FontColor::Yellow,
                UiPointLowRes::new(7.0, 7.0),
                1.0,
                1.0,
            );
            continue;
        }
        if limit {
            // The learned Limit's name draws in the palette of the level-up notice.
            let name = ui.mutable_label(
                commands,
                &window.surface,
                "",
                FontColor::Yellow,
                UiPointLowRes::new(7.0, 6.0),
                1.0,
                1.0,
            );
            commands.entity(name.root).insert(LimitName { owner });
            let label = ui.mutable_label(
                commands,
                &window.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(39.0, 20.0),
                1.0,
                1.0,
            );
            commands
                .entity(label.root)
                .insert(ResultLabel::Kernel { entry: 0x24 });
            continue;
        }
        let orb = ui.gui.materia.orb(&MateriaCategory::Magic).clone();
        let icon = ui.atlas_sprite(
            commands,
            &window.surface,
            &orb,
            UiPointLowRes::new(7.0, 6.0),
            1.0,
        );
        commands.entity(icon).insert(NoticeIcon { owner });
        let name = ui.mutable_label(
            commands,
            &window.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(20.0, 6.0),
            1.0,
            1.0,
        );
        commands.entity(name.root).insert(NoticeName { owner });
        if master {
            let label = ui.mutable_label(
                commands,
                &window.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(27.0, 20.0),
                1.0,
                1.0,
            );
            commands
                .entity(label.root)
                .insert(ResultLabel::Kernel { entry: 0x25 });
        } else {
            ui.label(
                commands,
                &window.surface,
                ui.text.game.menu.level_up,
                FontColor::Yellow,
                UiPointLowRes::new(47.0, 20.0),
                1.0,
                1.0,
            );
        }
    }
}
