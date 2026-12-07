//! Presents the active battle message in a centered screen window.
//!
//! The scene screen owns the window, tint and label. Fixed message execution
//! supplies encoded script text and action labels; rendering centers their glyphs.
//! Visibility follows message ownership throughout pause.

use super::{action::ActionLabel, ActiveMessage};
use crate::presentation;
use lifestream_ui::{
    resources::GuiResources,
    text::{layout::layout_plain_text, mutable::UiTextRun},
};

use bevy::prelude::*;
use lifestream_formats::common::text::Character;

/// Marks the scene-owned screen holding the message window.
///
/// It is separate from the menu screen, so messages such as the defeat message
/// stay visible while the ending presentation hides the menu.
#[derive(Component)]
pub(crate) struct MessageScreen;
/// Marks the scene-owned window shown while a timed message remains visible.
#[derive(Component)]
pub(crate) struct MessageWindow;
/// Marks the encoded message label refreshed before glyph publication.
#[derive(Component)]
pub(crate) struct MessageLabel;
/// Marks the interior red tint enabled by message window-color controls.
#[derive(Component)]
pub(crate) struct MessageTint;

/// Publishes message text in [`Update`] before mutable glyph and transform updates.
///
/// The saved context-help preference leaves this window's visibility unchanged.
/// Window-color controls enable its red interior tint while glyphs remain white.
/// An active [`ActiveMessage`] takes priority over the current [`ActionLabel`].
pub(crate) fn present(
    roots: Query<(&ActiveMessage, Option<&ActionLabel>)>,
    gui: Res<GuiResources>,
    mut windows: Query<&mut Visibility, (With<MessageWindow>, Without<MessageTint>)>,
    mut tints: Query<&mut Visibility, (With<MessageTint>, Without<MessageWindow>)>,
    mut labels: Query<(&mut UiTextRun, &mut Transform), With<MessageLabel>>,
) {
    let text = roots
        .single()
        .ok()
        .and_then(|(active, action)| {
            active
                .overlay
                .as_ref()
                .map(|overlay| overlay.text.as_slice())
                .or_else(|| {
                    active
                        .current
                        .as_ref()
                        .map(|message| message.text.as_slice())
                })
                .or_else(|| action.map(|label| label.text.as_slice()))
        })
        .map(|text| {
            // The centered row scans at most 0x100 encoded characters.
            &text[..text.len().min(0x100)]
        });
    for mut visibility in &mut windows {
        visibility.set_if_neq(presentation::shown(text.is_some()));
    }
    let tinted = text.is_some_and(|text| {
        text.iter()
            .any(|character| matches!(character, Character::WindowColor(_)))
    });
    for mut visibility in &mut tints {
        visibility.set_if_neq(presentation::shown(tinted));
    }
    let text = text.map_or_else(Vec::new, |text| text.to_vec());
    for (mut run, mut transform) in &mut labels {
        if run.text.text != text {
            run.text.text = text.clone();
            let width =
                layout_plain_text(&text, &gui, &run.style.color, run.style.kerning, &run.art)
                    .iter()
                    .map(|glyph| glyph.x + glyph.width)
                    .fold(0.0_f32, f32::max);
            // Window-local origin is the center; glyph width uses logical UI pixels.
            transform.translation.x = -width / 2.0;
        }
    }
}
