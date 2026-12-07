//! Selected ability descriptions, MP costs, and linked support labels live here.

use super::state::MagicMenuState;
use crate::party::magic::layout;
use lifestream_app::resource::{ItemCatalog, MateriaSupportEffect};
use lifestream_state::character_state::CharacterAbility;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, NumberColor},
    window::UiWindowId,
    LifestreamUi, NumberFormat, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_state::FF7Memory;

/// Draws selected ability information in native menu pixels.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    root: Entity,
    ability: Option<&CharacterAbility>,
    state: &MagicMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    z: f32,
) {
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &UiScreenHandle { root },
        UiWindowId::Party { depth: 5 },
        layout::DETAILS_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    let heading = ui.gui.materia.mp_heading().clone();
    ui.atlas_sprite(
        commands,
        &window.surface,
        &heading,
        UiPointHighRes::new(27, 13),
        5.0,
    );
    ui.label(
        commands,
        canvas,
        ui.text.game.magic.added_ability,
        FontColor::Cyan,
        UiPointHighRes::new(227, 21),
        z,
        1.0,
    );
    let Some(ability) = ability else {
        return;
    };
    let Some(definition) = catalog.materia_ability(&ability.id) else {
        return;
    };
    ui.characters(
        commands,
        canvas,
        &definition.description,
        FontColor::White,
        UiPointHighRes::new(27, 176),
        z,
        1.0,
    );
    ui.number(
        commands,
        &window.surface,
        u32::from(ability.mp_cost),
        NumberFormat::digits(3),
        NumberColor::Normal,
        UiPointHighRes::new(40, 77),
        5.0,
    );
    let game = ui.text.game;
    let text = &game.magic;
    let mut labels = Vec::new();
    if state.category == 0
        && ability.all_uses > 0
        && ability.target.select_row
        && ability.target.can_toggle_single_multi
    {
        labels.push(format!("{} {}x", text.all, ability.all_uses));
    }
    let quadra = ability.quadra_uses;
    if quadra > 0 {
        labels.push(format!("{} {}x", text.quadra, quadra));
    }
    for (caption, present) in [
        (
            text.absorb_mp,
            ability
                .support
                .iter()
                .any(|effect| matches!(effect, MateriaSupportEffect::MpAbsorb)),
        ),
        (
            text.absorb_hp,
            ability
                .support
                .iter()
                .any(|effect| matches!(effect, MateriaSupportEffect::HpAbsorb)),
        ),
        (
            text.steal_as_well,
            ability
                .support
                .iter()
                .any(|effect| matches!(effect, MateriaSupportEffect::StealAsWell)),
        ),
        (
            text.extra_cut,
            ability
                .support
                .iter()
                .any(|effect| matches!(effect, MateriaSupportEffect::AddedCut)),
        ),
    ] {
        if present {
            labels.push(caption.to_owned());
        }
    }
    if ability.turbo_level > 0 {
        labels.push(format!("{} {}", text.turbo_mp, ability.turbo_level));
    }
    if labels.is_empty() {
        ui.label(
            commands,
            canvas,
            text.nothing,
            FontColor::White,
            UiPointHighRes::new(257, 56),
            z,
            1.0,
        );
    } else {
        for (index, label) in labels.iter().enumerate() {
            ui.label(
                commands,
                canvas,
                label,
                FontColor::White,
                UiPointHighRes::new(248 + (index / 4) as i16 * 120, 45 + (index % 4) as i16 * 26),
                z,
                1.0,
            );
        }
    }
}
