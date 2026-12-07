//! Status elemental and status-affinity pages live here.

use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    resources::{FontColor, UiArtSet},
    text::layout::{layout_plain_text, TextKerning},
    LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Field, Text},
    Element, ElementalDefense, StatusEffect,
};

/// Draws every displayed element, highlighting contributed affinities.
pub(super) fn elements(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    character: &CharacterState,
    z: f32,
) {
    let game = ui.text.game;
    let text = &game.status;
    ui.label(
        commands,
        canvas,
        text.element,
        FontColor::Cyan,
        UiPointHighRes::new(36, 120),
        z,
        1.0,
    );
    let headings = [text.attack, text.halve, text.invalid, text.absorb];
    let origin_x = name_origin(ui, canvas, &headings, 63.0, 138.0);
    for (row, label) in headings.into_iter().enumerate() {
        ui.label(
            commands,
            canvas,
            label,
            FontColor::Cyan,
            UiPointHighRes::new(63, 154 + row as i16 * 73),
            z,
            1.0,
        );
        let entries = [
            (text.elements.fire, Element::Fire),
            (text.elements.ice, Element::Ice),
            (text.elements.lightning, Element::Lightning),
            (text.elements.earth, Element::Earth),
            (text.elements.poison, Element::Poison),
            (text.elements.gravity, Element::Gravity),
            (text.elements.water, Element::Water),
            (text.elements.wind, Element::Wind),
            (text.elements.holy, Element::Holy),
        ]
        .into_iter()
        .map(|(name, element)| {
            let active = if row == 0 {
                character.effects.attack_elements.contains(&element)
            } else {
                character
                    .effects
                    .elemental_defenses
                    .iter()
                    .any(|defense| match (row, defense) {
                        (1, ElementalDefense::Halve { elements })
                        | (2, ElementalDefense::Nullify { elements })
                        | (3, ElementalDefense::Absorb { elements }) => elements.contains(&element),
                        _ => false,
                    })
            };
            (name, active)
        })
        .collect::<Vec<_>>();
        names(
            commands,
            ui,
            canvas,
            &entries,
            UiPointHighRes::new(origin_x, 154.0 + row as f32 * 72.0),
            17.0,
            ELEMENT_RIGHT,
            z,
        );
    }
}

/// Draws attack-status and immunity masks, excluding the unused Dual entry.
pub(super) fn statuses(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    character: &CharacterState,
    z: f32,
) {
    let game = ui.text.game;
    let text = &game.status;
    ui.label(
        commands,
        canvas,
        text.effect,
        FontColor::Cyan,
        UiPointHighRes::new(13, 120),
        z,
        1.0,
    );
    let origin_x = name_origin(ui, canvas, &[text.attack, text.defend], 19.0, 94.0);
    for (label, y, active) in [
        (text.attack, 150, &character.effects.inflicted_statuses),
        (text.defend, 304, &character.effects.status_immunities),
    ] {
        ui.label(
            commands,
            canvas,
            label,
            FontColor::Cyan,
            UiPointHighRes::new(19, y),
            z,
            1.0,
        );
        let entries = [
            (text.statuses.death, StatusEffect::Death),
            (text.statuses.near_death, StatusEffect::NearDeath),
            (text.statuses.sleep, StatusEffect::Sleep),
            (text.statuses.poison, StatusEffect::Poison),
            (text.statuses.sadness, StatusEffect::Sadness),
            (text.statuses.fury, StatusEffect::Fury),
            (text.statuses.confusion, StatusEffect::Confusion),
            (text.statuses.silence, StatusEffect::Silence),
            (text.statuses.haste, StatusEffect::Haste),
            (text.statuses.slow, StatusEffect::Slow),
            (text.statuses.stop, StatusEffect::Stop),
            (text.statuses.frog, StatusEffect::Frog),
            (text.statuses.small, StatusEffect::Small),
            (text.statuses.numb, StatusEffect::Numb),
            (text.statuses.petrify, StatusEffect::Petrify),
            (text.statuses.regen, StatusEffect::Regenerate),
            (text.statuses.barrier, StatusEffect::Barrier),
            (text.statuses.magic_barrier, StatusEffect::MagicBarrier),
            (text.statuses.reflect, StatusEffect::Reflect),
            (text.statuses.shield, StatusEffect::Shield),
            (text.statuses.death_sentence, StatusEffect::DeathSentence),
            (text.statuses.manipulate, StatusEffect::Manipulate),
            (text.statuses.berserk, StatusEffect::Berserk),
            (text.statuses.peerless, StatusEffect::Peerless),
            (text.statuses.paralyzed, StatusEffect::Paralysis),
            (text.statuses.darkness, StatusEffect::Darkness),
        ]
        .into_iter()
        .map(|(name, status)| (name, active.contains(&status)))
        .collect::<Vec<_>>();
        names(
            commands,
            ui,
            canvas,
            &entries,
            UiPointHighRes::new(origin_x, y as f32),
            10.0,
            EFFECT_RIGHT,
            z,
        );
    }
}

/// Wrap position of the element names in native menu pixels.
const ELEMENT_RIGHT: f32 = 583.0;
/// Wrap position of the status names in native menu pixels; the window ends at `640`.
const EFFECT_RIGHT: f32 = 620.0;

/// Wraps names at native x=`right` using bitmap glyph widths and 30-pixel line spacing.
fn names(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    entries: &[(&str, bool)],
    origin: UiPointHighRes,
    gap: f32,
    right: f32,
    z: f32,
) {
    let mut x = origin.x;
    let mut y = origin.y;
    for (name, active) in entries {
        let text = Text::<Field>::from_str_lossy(name);
        let color = if *active {
            FontColor::White
        } else {
            FontColor::Normal
        };
        let width = layout_plain_text(
            &text.text,
            &ui.gui,
            &color,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max)
            * 2.0;
        if x + width > right {
            x = origin.x;
            y += 30.0;
        }
        ui.characters(
            commands,
            canvas,
            &text.text,
            color,
            UiPointHighRes::new(x, y),
            z,
            1.0,
        );
        x += width + gap;
    }
}

/// Returns the X of the name columns right of the widest row heading in native menu pixels.
///
/// English keeps the original position `english`.
fn name_origin(
    ui: &LifestreamUi,
    canvas: &UiCanvas,
    headings: &[&str],
    heading_x: f32,
    english: f32,
) -> f32 {
    let widest = headings
        .iter()
        .map(|heading| ui.label_width(canvas, heading) * 2.0)
        .fold(0.0_f32, f32::max);
    english.max(heading_x + widest + 8.0)
}
