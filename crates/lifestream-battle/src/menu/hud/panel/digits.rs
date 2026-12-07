//! Presents four-slot HP and MP fields using battle-window digit sprites.
//!
//! Actor menu samples supply current resources and committed snapshots supply
//! maxima. Dead actors draw red digits and names once their Death settles at
//! the end of the killing action (see [`DisplayedActor::settled`]). Values above 9999 display 9999. Leading zero slots retain
//! their spacing; unchanged integer and palette values retain their glyphs.

use super::{PanelName, ResourceDigits, ResourceField};
use crate::art::{BattlePanelSprites, PanelPalette};
use crate::{
    action::lucky::LUCKY_HP,
    combatant::{status::StatusState, ActorIdentity},
    menu::{
        hud::sample::{MenuAge, PanelResources},
        state::MenuState,
    },
    presentation::resources::DisplayedActor,
};
use lifestream_ui::{
    atlas::UiGlyphMaterial,
    canvas::UiCanvas,
    color::UiColorMaterial,
    resources::FontColor,
    text::{
        effects::RAINBOW_COLORS,
        mutable::{UiMutableGlyph, UiTextRun},
        visual::UiSheetGlyph,
    },
    LifestreamUi, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::StatusEffect;

/// Refreshes resource glyphs in [`Update`] from interpolated menu samples.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    time: Res<Time<Fixed>>,
    sprites: Res<BattlePanelSprites>,
    actors: Query<(&PanelResources, &DisplayedActor, &StatusState)>,
    mut digits: Query<(
        Entity,
        &mut ResourceDigits,
        &RenderLayers,
        Option<&Children>,
    )>,
    roots: Query<(&MenuState, &MenuAge)>,
    identities: Query<&ActorIdentity>,
    mut names: Query<(&PanelName, &mut UiTextRun, Option<&Children>)>,
    mut glyphs: Query<&mut MeshMaterial2d<UiGlyphMaterial>, With<UiMutableGlyph>>,
    mut sheet_glyphs: Query<
        (&UiSheetGlyph, &mut MeshMaterial2d<UiColorMaterial>),
        With<UiMutableGlyph>,
    >,
) {
    let fraction = f64::from(time.overstep_fraction());
    for (root, mut digits, layer, children) in &mut digits {
        let Ok((samples, displayed, statuses)) = actors.get(digits.actor) else {
            continue;
        };
        let (value, maximum) = match digits.field {
            ResourceField::HpMaximum => (
                displayed.snapshot.vitals.hp_max,
                displayed.snapshot.vitals.hp_max,
            ),
            ResourceField::MpMaximum => (
                u32::from(displayed.snapshot.vitals.mp_max),
                u32::from(displayed.snapshot.vitals.mp_max),
            ),
            ResourceField::Hp | ResourceField::Mp => {
                let channel = match digits.field {
                    ResourceField::Hp => &samples.hp,
                    _ => &samples.mp,
                };
                let value = (channel.previous as f64
                    + (channel.current as f64 - channel.previous as f64) * fraction)
                    / 256.0;
                (
                    value.max(0.0).min(f64::from(u32::MAX)) as u32,
                    channel.maximum,
                )
            }
        };
        let palette = if statuses.settled.contains(&StatusEffect::Death) {
            PanelPalette::Dead
        } else if !matches!(
            digits.field,
            ResourceField::HpMaximum | ResourceField::MpMaximum
        ) && value <= maximum / 4
        {
            PanelPalette::Low
        } else {
            PanelPalette::Healthy
        };
        let value = value.min(9999);
        if digits
            .shown
            .as_ref()
            .is_some_and(|shown| shown.0 == value && shown.1 == palette)
        {
            continue;
        }
        let Some(glyphs) = sprites.digits.get(&palette).map(|art| &art.low) else {
            continue;
        };
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        let canvas = UiCanvas::new_child(layer.clone(), 0.0, root);
        let mut leading = true;
        for (slot, divisor) in [1000, 100, 10, 1].iter().enumerate() {
            let digit = (value / divisor) % 10;
            if leading && digit == 0 && *divisor != 1 {
                continue;
            }
            leading = false;
            if let Some(glyph) = glyphs.get(digit as usize) {
                ui.atlas_sprite(
                    &mut commands,
                    &canvas,
                    glyph,
                    UiPointLowRes::new(slot as f32 * 7.0, 0.0),
                    0.0,
                );
            }
        }
        digits.shown = Some((value, palette));
    }
    let Ok((state, age)) = roots.single() else {
        return;
    };
    for (name, mut run, children) in &mut names {
        let Ok((samples, _, statuses)) = actors.get(name.actor) else {
            continue;
        };
        // At a panel HP target of exactly 7777, glyph i shows palette
        // ((menu mutations >> 3) - i) & 7, over the selected blink and the Death red.
        let lucky = samples.hp.target == u64::from(LUCKY_HP) * 256;
        let color = if statuses.settled.contains(&StatusEffect::Death) {
            FontColor::Red
        } else if matches!(state, MenuState::Commands { actor, .. } if identities.get(name.actor).is_ok_and(|identity| identity.id == *actor))
            && (age.mutations >> 3) & 1 != 0
        {
            FontColor::Normal
        } else {
            FontColor::White
        };
        if run.style.color != color {
            run.style.color = color;
        }
        let step = age.mutations >> 3;
        for (index, child) in children
            .iter()
            .flat_map(|children| children.iter())
            .enumerate()
        {
            let shown_step = step.wrapping_sub(index as u32) & 7;
            let shown_color = if lucky {
                RAINBOW_COLORS.get(shown_step as usize).unwrap_or(&color)
            } else {
                &color
            };
            if let Ok((glyph, mut material)) = sheet_glyphs.get_mut(child) {
                if let Some(handle) = ui.gui.sheet_material(glyph.0, shown_color) {
                    if material.0 != *handle {
                        material.0 = handle.clone();
                    }
                }
                continue;
            }
            let Ok(mut material) = glyphs.get_mut(child) else {
                continue;
            };
            let shown = if lucky {
                RAINBOW_COLORS
                    .get((step.wrapping_sub(index as u32) & 7) as usize)
                    .unwrap_or(&color)
            } else {
                &color
            };
            if let Some(handle) = ui.gui.atlas.material_for_font_color(shown) {
                if material.0 != *handle {
                    material.0 = handle.clone();
                }
            }
        }
    }
}
