//! Materia Sell page update logic lives here.
//!
//! Interaction updates replace materia selection, inventory rows, and detail content.

use super::update::move_entity;
use super::*;

/// Applies Materia Sell selection and transaction updates.
pub(super) fn update_materia_sell(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    entities: &mut MateriaSellPageEntities,
    update: &ShopUpdateData<'_>,
    transforms: &mut Query<&mut Transform>,
) {
    let previous = update.previous;
    let state = update.state;
    let data = update.active_shop;
    let catalog = update.catalog;
    let memory = update.memory;
    if previous.materia_sell.selected == state.materia_sell.selected && !update.inventory_changed {
        return;
    }
    for entity in [
        &mut entities.description,
        &mut entities.name,
        &mut entities.detail,
    ] {
        commands.entity(*entity).despawn();
    }
    (entities.description, entities.name, entities.detail) = spawn_materia_selection_content(
        commands,
        ui,
        &MateriaSelection {
            state,
            data,
            catalog,
            memory,
            description: &entities.description_surface,
            name: &entities.name_surface,
            detail: &entities.detail_surface,
        },
    );
    let start = state.materia_sell.first;
    let previous_start = previous.materia_sell.first;
    move_entity(
        transforms,
        entities.cursor,
        UiDeltaHighRes::new(
            0,
            (i16::try_from(state.materia_sell.selected - start).unwrap_or(0)
                - i16::try_from(previous.materia_sell.selected - previous_start).unwrap_or(0))
                * 26,
        ),
    );
    if previous_start != start || update.inventory_changed {
        commands.entity(entities.rows).despawn();
        entities.rows = spawn_materia_rows_content(
            commands,
            ui,
            &entities.inventory_surface,
            catalog,
            memory,
            start,
        );
    }
}
