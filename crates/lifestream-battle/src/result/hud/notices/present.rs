//! Projects retained growth notice clocks into banner visibility and content.
//!
//! The fixed result controller owns queue advancement. This render system reads
//! active queue indices, changes encoded names and orb palette handles, and leaves
//! growth records and clocks unchanged.

use super::{LimitName, NoticeIcon, NoticeName, NoticeWindow};
use crate::{
    combatant::party::PartyMember,
    outcome::growth::GrowthResults,
    presentation,
    result::{
        notices::{ActorGrowthNotices, MasterNotices},
        ResultProgress,
    },
};
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    atlas::UiGlyphMaterial, camera::UI_HEIGHT, resources::GuiResources, text::mutable::UiTextRun,
    window::UiWindow,
};

use bevy::prelude::*;
use lifestream_formats::{LimitAttackSlot, LimitLevel};
use std::collections::HashMap;

/// Refreshes growth banners in [`Update`] before text and transform publication.
pub(crate) fn present(
    catalog: Option<Res<ItemCatalog>>,
    gui: Res<GuiResources>,
    roots: Query<(Entity, &ResultProgress, &GrowthResults, &MasterNotices)>,
    actors: Query<(Entity, &PartyMember, &ActorGrowthNotices)>,
    mut windows: Query<(&NoticeWindow, &UiWindow, &mut Transform, &mut Visibility)>,
    mut names: Query<(&NoticeName, &mut UiTextRun), Without<LimitName>>,
    mut limit_names: Query<(&LimitName, &mut UiTextRun), Without<NoticeName>>,
    mut icons: Query<(&NoticeIcon, &mut MeshMaterial2d<UiGlyphMaterial>)>,
) {
    let Ok((root, phase, growth, master)) = roots.single() else {
        return;
    };
    let Some(catalog) = catalog else {
        return;
    };
    let mut active = HashMap::new();
    for (actor, member, notices) in &actors {
        if notices.materia.remaining == 0 {
            continue;
        }
        let definition = notices
            .materia
            .next
            .checked_sub(1)
            .and_then(|index| {
                growth
                    .changes
                    .iter()
                    .find(|change| change.character == member.initial.identity)
                    .and_then(|change| change.materia.get(index))
            })
            .and_then(|notice| catalog.materia(&notice.id));
        if let Some(definition) = definition {
            active.insert(actor, definition);
        }
    }
    // Learned bit `3 * level + position` names the Limit attack that the notice shows.
    let mut learned = HashMap::new();
    for (actor, member, notices) in &actors {
        if notices.limit.remaining == 0 {
            continue;
        }
        let bit = usize::from(notices.limit.next.saturating_sub(1));
        let attack = LimitLevel::ALL
            .get(bit / 3)
            .zip(LimitAttackSlot::ALL.get(bit % 3))
            .and_then(|(level, slot)| catalog.limit_attack(&member.initial.identity, level, slot));
        if let Some(attack) = attack {
            learned.insert(actor, attack);
        }
    }
    if master.queue.remaining > 0 {
        if let Some(definition) = master
            .queue
            .next
            .checked_sub(1)
            .and_then(|index| {
                growth
                    .changes
                    .iter()
                    .flat_map(|change| &change.materia)
                    .filter(|notice| notice.mastered)
                    .nth(index)
            })
            .and_then(|notice| catalog.materia(&notice.id))
        {
            active.insert(root, definition);
        }
    }
    for (kind, window, mut transform, mut visibility) in &mut windows {
        let (x, y, show) = match kind {
            NoticeWindow::Level { actor, slot } => (
                29.0,
                92.0 + *slot as f32 * 60.0,
                actors
                    .get(*actor)
                    .is_ok_and(|(_, _, notice)| notice.level_remaining > 0),
            ),
            NoticeWindow::Materia { actor, slot } => (
                125.0,
                64.0 + *slot as f32 * 60.0,
                active.contains_key(actor),
            ),
            NoticeWindow::Master => (108.0, 13.0, active.contains_key(&root)),
            NoticeWindow::Limit { actor, slot } => (
                125.0,
                64.0 + *slot as f32 * 60.0,
                learned.contains_key(actor),
            ),
        };
        // Logical viewport Y grows down; the Bevy UI camera's Y grows up.
        transform.translation.x = x + window.width / 2.0;
        transform.translation.y = UI_HEIGHT - y - window.height / 2.0;
        visibility.set_if_neq(presentation::shown(
            matches!(phase, ResultProgress::Experience) && show,
        ));
    }
    for (name, mut run) in &mut names {
        if let Some(definition) = active.get(&name.owner) {
            if run.text.text != definition.name {
                run.text.text = definition.name.clone();
            }
        }
    }
    for (name, mut run) in &mut limit_names {
        if let Some(attack) = learned.get(&name.owner) {
            if run.text.text != attack.name {
                run.text.text = attack.name.clone();
            }
        }
    }
    for (icon, mut material) in &mut icons {
        if let Some(definition) = active.get(&icon.owner) {
            let orb = gui.materia.orb(&definition.category);
            if material.0 != orb.material {
                material.0 = orb.material.clone();
            }
        }
    }
}
