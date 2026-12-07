//! Applies the randomizer field patches and writes the reward texts.
//!
//! The patches under `randomizer/patches` are embedded and parsed once. The
//! field data transform applies them only when the memory that the field
//! loads with holds the randomizer save section, so vanilla games load the
//! original fields. Each reward dialog gets `Received "NAME"!` with the name of
//! the item placed at the location that the patched entity reports, or the
//! patch's text about the reward with that name; each
//! hint dialog gets the hint of its site ([`crate::hints`]). Kalm gets its
//! early town music ([`crate::music`]).
//!
//! Each menu dialog gets its template with the items of its locations:
//! `{check:ID}` names the item placed at location `ID` (a Potion once the
//! location is checked, the original item while the location is not in the
//! game), and `{line:N}` copies line `N` of the original dialog. The menus of
//! the loaded field are kept in [`LoadedMenus`]; a bought check renders them
//! again into the running field ([`refresh_menus`]), so a shop-like menu
//! shows the Potion at once.

use crate::hints::hint_text;
use crate::music;
use crate::{RandomizerDefinition, SAVE_SECTION};

use crate::session::RandomizerSession;

use anyhow::{Context, Result};
use bevy::prelude::{DetectChanges, Res, ResMut, Resource};
use lifestream_app::vfs::VFS;
use lifestream_field::data::FieldDataTransform;
use lifestream_field::map::FieldMapList;
use lifestream_field::vm::FieldVmResource;
use lifestream_formats::common::text::{Character, Field as FieldText, Text};
use lifestream_formats::FLD;
use lifestream_lang::field::patch::{self, dialog_text, Patch};
use lifestream_randomizer_logic::definition::{Binding, Definition};
use lifestream_randomizer_logic::patches::PATCH_FILES;
use lifestream_randomizer_logic::save::SaveState;
use lifestream_state::FF7Memory;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Parses the embedded patches.
pub(crate) fn parse_patches() -> Result<Vec<Patch>> {
    PATCH_FILES
        .iter()
        .map(|(name, text)| {
            patch::parse(PathBuf::from(format!("{name}.fpatch")), text.to_string())
                .with_context(|| format!("randomizer patch {name}"))
        })
        .collect()
}

/// Returns the reward text of an item name.
fn reward_text(name: &str) -> Text<FieldText> {
    Text::from_str_lossy(format!("Received \"{name}\"!"))
}

/// Describes a menu dialog of the loaded field.
#[derive(Clone, Debug)]
pub(crate) struct LoadedMenu {
    /// Dialog id in the field.
    dialog: u8,
    /// Patch text with `{check:ID}` and `{line:N}`.
    template: String,
    /// Characters of the original dialog, for `{line:N}`.
    original: Vec<Character>,
}

/// Holds the menu dialogs of the field that loaded last, with its name.
///
/// The field data transform writes it at each field load; [`refresh_menus`]
/// reads it. Fields without menus leave the list empty.
#[derive(Resource, Clone, Default)]
pub(crate) struct LoadedMenus(pub(crate) Arc<Mutex<(String, Vec<LoadedMenu>)>>);

/// Returns the name of the item of a menu row: the placed item, a Potion once
/// the location is checked, or the original item while the location is not
/// in the game.
fn menu_item_name(definition: &Definition, state: &SaveState, location: u32) -> String {
    if state.checked.contains(&location) {
        return "Potion".to_string();
    }
    if let Some(name) = state.placed_name(definition, location) {
        return name;
    }
    definition
        .locations
        .iter()
        .find(|candidate| candidate.id == location)
        .and_then(|candidate| candidate.vanilla.as_deref())
        .and_then(|key| definition.items.iter().find(|item| item.key == key))
        .map_or_else(|| "Potion".to_string(), |item| item.name.clone())
}

/// Renders a menu template with the items of its locations and the lines of
/// the original dialog.
fn render_menu(menu: &LoadedMenu, definition: &Definition, state: &SaveState) -> Text<FieldText> {
    let mut text = Text::<FieldText>::from_str_lossy("");
    let mut rest = menu.template.as_str();
    while let Some(start) = rest.find('{') {
        text.text.extend(dialog_text(&rest[..start]).text);
        let Some(end) = rest[start..].find('}') else {
            text.text.extend(dialog_text(&rest[start..]).text);
            return text;
        };
        let token = &rest[start + 1..start + end];
        if let Some(id) = token.strip_prefix("check:").and_then(|id| id.parse().ok()) {
            text.text
                .extend(dialog_text(&menu_item_name(definition, state, id)).text);
        } else if let Some(line) = token
            .strip_prefix("line:")
            .and_then(|n| n.parse::<usize>().ok())
        {
            if let Some(characters) = menu
                .original
                .split(|character| matches!(character, Character::EndOfLine))
                .nth(line)
            {
                text.text.extend_from_slice(characters);
            }
        } else {
            text.text
                .extend(dialog_text(&rest[start..=start + end]).text);
        }
        rest = &rest[start + end + 1..];
    }
    text.text.extend(dialog_text(rest).text);
    text
}

/// Renders the menus of the loaded field again into its running VM after a
/// check, so a bought row shows its Potion while the field stays loaded.
///
/// Runs every frame while a session exists and acts when the session
/// changed.
pub(crate) fn refresh_menus(
    session: Res<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    menus: Res<LoadedMenus>,
    maps: Option<Res<FieldMapList>>,
    vm: Option<ResMut<FieldVmResource>>,
) {
    let (Some(mut vm), Some(maps)) = (vm, maps) else {
        return;
    };
    if !session.is_changed() {
        return;
    }
    let Ok(loaded) = menus.0.lock() else {
        return;
    };
    // The patches name the field by its maplist name; a loaded field is in the maplist.
    if maps.field_name_for_map_id(vm.field_id()).ok().as_deref() != Some(loaded.0.as_str()) {
        return;
    }
    for menu in &loaded.1 {
        vm.replace_dialog(
            menu.dialog,
            render_menu(menu, &definition.0, &session.state),
        );
    }
}

/// Patches a field of a randomizer game.
fn apply(
    patches: &[Patch],
    definition: &RandomizerDefinition,
    menus: &LoadedMenus,
    name: &str,
    memory: &FF7Memory,
    vfs: &VFS,
    field: &mut FLD,
) -> Result<()> {
    let Some(state) = memory.save_section::<SaveState>(SAVE_SECTION)? else {
        return Ok(());
    };
    music::apply(name, field);
    let mut loaded = Vec::new();
    for patch in patches.iter().filter(|patch| patch.field == name) {
        let applied = patch::apply(patch, field, &|other| {
            vfs.get_parsed::<FLD>(&format!("ff7/data/field/{other}"))
        })?;
        for (position, reward) in applied.rewards.iter().enumerate() {
            // The position among the earlier received texts of the same
            // entity; a text about the reward names the check of the next
            // received text.
            let index = applied.rewards[..position]
                .iter()
                .filter(|earlier| earlier.entity == reward.entity && earlier.template.is_none())
                .count();
            let location = definition
                .0
                .locations
                .iter()
                .find(|location| {
                    matches!(&location.binding, Binding::Site(site)
                        if site.reported_by(name, &reward.entity, index))
                })
                .with_context(|| format!("no location reports entity {}", reward.entity))?;
            // A checked location gives a Potion when its site can repeat,
            // and so does a location that is not in the game.
            let item_name = match state.placed_name(&definition.0, location.id) {
                Some(name) if !state.checked.contains(&location.id) => name,
                _ => "Potion".to_string(),
            };
            let dialog = field
                .dialogs
                .get_mut(usize::from(reward.dialog))
                .with_context(|| format!("reward dialog {} is missing", reward.dialog))?;
            *dialog = match &reward.template {
                Some(template) => dialog_text(&template.replace("{item}", &item_name)),
                None => reward_text(&item_name),
            };
        }
        for site in &applied.hints {
            let Some(hint) = definition
                .0
                .hints
                .iter()
                .find(|hint| hint.field == name && hint.entity == site.entity)
            else {
                continue;
            };
            // Without hints the townsperson keeps the original words.
            let Some((text, _)) = hint_text(&definition.0, &state, hint.id) else {
                continue;
            };
            let dialog = field
                .dialogs
                .get_mut(usize::from(site.dialog))
                .with_context(|| format!("hint dialog {} is missing", site.dialog))?;
            *dialog = text;
        }
        for site in &applied.menus {
            let id = u8::try_from(site.dialog)
                .with_context(|| format!("menu dialog {} is out of range", site.dialog))?;
            let dialog = field
                .dialogs
                .get_mut(usize::from(site.dialog))
                .with_context(|| format!("menu dialog {} is missing", site.dialog))?;
            let menu = LoadedMenu {
                dialog: id,
                template: site.template.clone(),
                original: dialog.text.clone(),
            };
            *dialog = render_menu(&menu, &definition.0, &state);
            loaded.push(menu);
        }
    }
    if let Ok(mut current) = menus.0.lock() {
        *current = (name.to_string(), loaded);
    }
    Ok(())
}

/// Returns the field data transform of the randomizer patches.
pub(crate) fn transform(
    patches: Vec<Patch>,
    definition: RandomizerDefinition,
    menus: LoadedMenus,
) -> FieldDataTransform {
    let patches = Arc::new(patches);
    Arc::new(move |name, memory, vfs, field| {
        apply(&patches, &definition, &menus, name, memory, vfs, field)
    })
}
