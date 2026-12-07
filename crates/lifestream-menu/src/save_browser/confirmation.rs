//! Save confirmation retains selection and sends writes only after Yes.

use super::{
    render::window,
    state::{Page, Phase, SaveBrowser},
};
use crate::save_browser::layout;
use lifestream_app::game::save::NativeWriteRequest;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::{
    canvas::UiCanvas, handles::UiScreenHandle, resources::FontColor, LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::{SaveSelection, WindowCornerColors};
use std::mem;

/// Consumes modal input and retains a pending list until write completion.
pub(super) fn handle(
    input: &PlayerInput,
    browser: &mut SaveBrowser,
    sounds: &mut MessageWriter<PlaySound>,
    writes: &mut MessageWriter<NativeWriteRequest>,
) -> bool {
    if !matches!(browser.phase, Phase::ConfirmSave { .. }) {
        return false;
    }
    let phase = mem::replace(&mut browser.phase, Phase::Hosted);
    let Phase::ConfirmSave {
        list,
        mut yes,
        seconds,
    } = phase
    else {
        return false;
    };
    let previous = yes;
    if input.was_pressed_or_repeated(InputButton::Up) {
        yes = true;
    }
    if input.was_pressed_or_repeated(InputButton::Down) {
        yes = false;
    }
    if yes != previous {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        browser.dirty = true;
    }
    browser.phase =
        if input.was_pressed(InputButton::Cancel) || (input.was_pressed(InputButton::Ok) && !yes) {
            sounds.write(PlaySound::menu(SoundEffect::Back));
            browser.dirty = true;
            Phase::Browsing(Page::Slots(list))
        } else if input.was_pressed(InputButton::Ok) {
            match list.selected_slot() {
                Some(slot) => {
                    writes.write(NativeWriteRequest {
                        file: list.file,
                        source: list.existed.then(|| list.save.clone()),
                        slot,
                        selection: SaveSelection {
                            first: list.first,
                            row: list.row,
                        },
                    });
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                    browser.dirty = true;
                    Phase::Writing(list)
                }
                None => {
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    Phase::Browsing(Page::Slots(list))
                }
            }
        } else {
            Phase::ConfirmSave { list, yes, seconds }
        };
    true
}

/// Draws the Yes/No prompt above previews with the active game's window colors.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    canvas: &UiCanvas,
    yes: bool,
    colors: &WindowCornerColors,
) {
    window(
        commands,
        ui,
        screen,
        layout::SAVE_CONFIRM_WINDOW,
        13,
        colors,
    );
    for (label, x, y) in [
        (ui.text.game.save.confirm_save, 170, 203),
        (ui.text.game.save.yes, 233, 231),
        (ui.text.game.save.no, 233, 256),
    ] {
        ui.label(
            commands,
            canvas,
            label,
            FontColor::White,
            UiPointHighRes::new(x, y),
            478.0,
            1.0,
        );
    }
    ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(188, if yes { 235 } else { 261 }),
        480.0,
    );
}
