//! Nested Materia Check ability-list rendering lives here.

use super::MateriaMenuUi;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    resources::{FontColor, NumberColor},
    LifestreamUi, NumberFormat, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_state::FF7Memory;

use super::super::state::{MateriaAbilityFamily, MateriaMenuFocus, MateriaMenuState};

/// Draws the active nested Check ability list and status values.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    state: &MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let MateriaMenuFocus::Abilities {
        family,
        selected,
        first_visible,
    } = &state.focus
    else {
        return;
    };
    let entries = super::super::abilities::entries(memory, catalog, &state.party_slot, family);
    let columns = family.columns();
    for (visible, ability) in entries
        .iter()
        .skip(*first_visible)
        .take(columns * 3)
        .enumerate()
    {
        let Some(definition) = catalog.materia_ability(ability) else {
            continue;
        };
        let row = visible / columns;
        let column = visible % columns;
        let (x, step) = match family {
            MateriaAbilityFamily::Magic => (35.0, 130.0),
            MateriaAbilityFamily::Summon => (93.0, 0.0),
            MateriaAbilityFamily::Command => (40.0, 200.0),
        };
        ui.characters(
            commands,
            &mounted.ability_list_content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(x + column as f32 * step, 13.0 + row as f32 * 34.0),
            8.0,
            1.0,
        );
    }
    if let Some(description) = entries
        .get(*selected)
        .and_then(|ability| catalog.materia_ability(ability))
        .map(|definition| definition.description.as_slice())
    {
        ui.characters(
            commands,
            &mounted.description_content,
            description,
            FontColor::White,
            UiPointHighRes::new(24, 13),
            8.0,
            1.0,
        );
    }
    let mp_heading = ui.gui.materia.mp_heading().clone();
    ui.atlas_sprite(
        commands,
        &mounted.ability_status_content,
        &mp_heading,
        UiPointHighRes::new(25, 0),
        8.0,
    );
    let Some(ability) = entries.get(*selected) else {
        return;
    };
    let Ok(record) = CharacterState::party(memory, catalog, &state.party_slot) else {
        return;
    };
    ui.number(
        commands,
        &mounted.ability_status_content,
        u32::from(
            record
                .abilities
                .iter()
                .find(|entry| &entry.id == ability)
                .map_or(0, |entry| entry.mp_cost),
        ),
        NumberFormat::digits(3),
        NumberColor::Normal,
        UiPointHighRes::new(20, 39),
        8.0,
    );
    ui.stat_value_slash(
        commands,
        &mounted.ability_status_content,
        UiPointHighRes::new(55, 39),
        8.0,
    );
    ui.number(
        commands,
        &mounted.ability_status_content,
        u32::from(record.mp_current),
        NumberFormat::digits(3),
        NumberColor::Normal,
        UiPointHighRes::new(64, 39),
        8.0,
    );
}
