//! Lists the owned randomizer key items in the key item menu.
//!
//! Area keys, flag items, goal and counted items, vehicles and chocobos that
//! wait for a stable are extension items. The plugin registers a catalog
//! entry for each and writes the owned ones, in definition order, into the
//! save extension's listed key items, which the key item menu shows after the
//! vanilla key items. A goal or counted item owned more than once shows its
//! count, such as "Huge Materia (3)".
//!
//! The keys of open areas are owned from the start. The menu shows them only
//! when their key group also has locked areas, so the player can tell which
//! areas of the group are open. The start area's key never shows.

use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChanges, Local, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_randomizer_logic::definition::{Effect, KeyGroup};
use lifestream_state::catalog::{ExtItemDefinition, ExtItemId, ExtItemKind};

/// Returns the menu kind and the description of an item effect, or `None`
/// for effects that the key item menu does not list.
fn listed_kind(effect: &Effect) -> Option<(ExtItemKind, String)> {
    match effect {
        Effect::Key(key) => Some((ExtItemKind::KeyItem, format!("Opens {}.", key.area))),
        Effect::Flag(flag) => Some((ExtItemKind::KeyItem, flag.description.clone())),
        Effect::Goal(_) => Some((ExtItemKind::Goal, "Counts towards the goal.".to_string())),
        Effect::Counted(description) => Some((ExtItemKind::Goal, description.clone())),
        Effect::Vehicle(_) => Some((ExtItemKind::Vehicle, "Waits on the world map.".to_string())),
        Effect::ProgressiveChocobo => Some((
            ExtItemKind::Vehicle,
            "Gives the next chocobo in the Chocobo Farm stables.".to_string(),
        )),
        _ => None,
    }
}

/// Registers the listed items and writes the owned ones into the save extension.
///
/// Runs when the session starts or changes, and clears both when it ends.
pub(crate) fn sync_key_items(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    catalog: Option<ResMut<ItemCatalog>>,
    mut memory: ResMut<GameMemory>,
    mut active: Local<bool>,
) {
    let Some(mut catalog) = catalog else {
        return;
    };
    // The catalog changes only when a session starts, changes or ends.
    match &session {
        Some(session) if *active && !session.is_changed() => return,
        None if !*active => return,
        _ => {}
    }
    *active = session.is_some();
    let items = &mut catalog.0.extension_items;
    let mut listed = Vec::new();
    items.retain(|item| {
        !matches!(
            item.kind,
            ExtItemKind::KeyItem | ExtItemKind::Goal | ExtItemKind::Vehicle
        )
    });
    if let Some(session) = &session {
        let open_keys = &session.state.open_keys;
        // The start area is never locked, so its key tells nothing.
        let start_key = definition
            .0
            .regions
            .iter()
            .filter(|region| region.start)
            .find_map(|region| region.start_key.as_deref());
        let locked_groups: Vec<KeyGroup> = definition
            .0
            .items
            .iter()
            .filter_map(|item| match &item.effect {
                Effect::Key(key) if !open_keys.contains(&item.key) => Some(key.group),
                _ => None,
            })
            .collect();
        for item in &definition.0.items {
            let Some((kind, description)) = listed_kind(&item.effect) else {
                continue;
            };
            let count = session.state.owned.get(&item.id).copied().unwrap_or(0);
            let name = if count > 1 {
                format!("{} ({count})", item.name)
            } else {
                item.name.clone()
            };
            let id = ExtItemId(item.id);
            items.push(ExtItemDefinition {
                id,
                name: Text::<FieldText>::from_str_lossy(name).text,
                description: Text::<FieldText>::from_str_lossy(description).text,
                kind,
            });
            let shown = match &item.effect {
                Effect::Key(key) if open_keys.contains(&item.key) => {
                    locked_groups.contains(&key.group) && Some(item.key.as_str()) != start_key
                }
                _ => true,
            };
            if count > 0 && shown {
                listed.push(id);
            }
        }
    }
    if memory.memory.extension.listed_key_items != listed {
        memory.memory.extension.listed_key_items = listed;
    }
}
