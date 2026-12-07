//! Draws the content of window 9 while the party switch prompt waits for a choice.
//!
//! [`PartySwitch`] owns the prompt state; rendering redraws the text and the
//! cursor when the choice changes. The window owns a [`SwitchArea`] whose
//! children are the drawn entities.
//!
//! # Native layout
//!
//! The window spans the screen width at native `(0, 348, 640, 120)`; positions
//! below are native window-local pixels, which halve to logical pixels. `w` is
//! the native width of `Yeah, a little`.
//!
//! | Element | Position |
//! | --- | --- |
//! | `Worried about the other members?` | `(32, 16)` |
//! | `Yeah, a little` | `(88, 56)` |
//! | `Not really` | `(w + 152, 56)` |
//! | Hand | `(20 + (w + 64) * choice, 62)` |
//!
//! All texts use font color 7.

use crate::party_switch::{PartySwitch, SwitchPhase};
use lifestream_ui::{
    canvas::UiCanvas,
    resources::{FontColor, UiArtSet},
    LifestreamUi, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Marks the window-local origin of window 9 and records its drawn state.
#[derive(Component, Default)]
pub(crate) struct SwitchArea {
    /// Drawn cursor choice (`true` on `Not really`); `None` while nothing is drawn.
    shown: Option<Option<bool>>,
}

/// Redraws window 9 in [`Update`] from the prompt state when the choice changes.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    roots: Query<&PartySwitch>,
    mut areas: Query<(Entity, &mut SwitchArea, &RenderLayers, Option<&Children>)>,
) {
    let choice = roots.single().ok().and_then(|switch| match switch.phase {
        SwitchPhase::Choice { stay } => Some(stay),
        SwitchPhase::Waiting(_) => None,
    });
    for (entity, mut area, layers, children) in &mut areas {
        if area.shown == Some(choice) {
            continue;
        }
        area.shown = Some(choice);
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        let Some(stay) = choice else {
            continue;
        };
        let canvas = UiCanvas::new_child(layers.clone(), 0.0, entity).with_art(UiArtSet::Low);
        let game = ui.text.game;
        let window = &game.battle.party_switch;
        let width = ui.label_width(&canvas, window.leave);
        for (text, x, y) in [
            (window.question, 16.0, 8.0),
            (window.leave, 44.0, 28.0),
            (window.stay, width + 76.0, 28.0),
        ] {
            ui.label(
                &mut commands,
                &canvas,
                text,
                FontColor::White,
                UiPointLowRes::new(x, y),
                0.0,
                1.0,
            );
        }
        // Native hand Y 62 halves to 31; the hand sprite draws 4 logical pixels
        // above its anchor, as in window 28.
        let choice = if stay { 1.0 } else { 0.0 };
        ui.hand_cursor(
            &mut commands,
            &canvas,
            (),
            UiPointLowRes::new(10.0 + (width + 32.0) * choice, 27.0),
            1.0,
        );
    }
}
