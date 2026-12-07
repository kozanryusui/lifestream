//! Quit confirmation owns modal input while the party session keeps the field paused.
//!
//! Each opening selects No. Left and Right switch between Yes and No; Down and
//! Up move between that row and "Quit to Main Screen" below it. Only a fresh
//! confirmation of Yes requests application exit; a confirmation of the main
//! screen choice closes the menus, stops the sound effects and opens the main
//! screen, which stops the music. Dismissal restores Main's retained selection
//! and removes the modal root.

use super::{
    cursor::update_cursors,
    mounted::PartyMainUi,
    state::{PartyMainState, PartyMenuFocus, QuitChoice},
};
use crate::host::MenuAbort;
use crate::party::layout;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::scene::{Scene, SceneRequest};
use lifestream_media::audio::{PlaySound, SoundEffect, StopSound};
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    resources::{FontColor, UiArtSet},
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiSizeHighRes, WindowMode,
};

use bevy::{app::AppExit, ecs::system::SystemParam, prelude::*};
use lifestream_formats::common::text::{Field, Text};
use lifestream_state::FF7Memory;
use lifestream_types::SoundChannel;

/// Writes the requests of an accepted quit choice.
#[derive(SystemParam)]
pub(super) struct QuitRequests<'w> {
    exits: MessageWriter<'w, AppExit>,
    aborts: MessageWriter<'w, MenuAbort>,
    scenes: MessageWriter<'w, SceneRequest>,
    stops: MessageWriter<'w, StopSound>,
}

/// Consumes modal input before Main handles commands and reports whether it owns the frame.
pub(super) fn handle(
    commands: &mut Commands,
    input: &PlayerInput,
    state: &mut PartyMainState,
    mounted: &mut PartyMainUi,
    memory: &FF7Memory,
    ui: &mut LifestreamUi,
    sounds: &mut MessageWriter<PlaySound>,
    requests: &mut QuitRequests,
) -> bool {
    if state.quit_input_latched {
        state.quit_input_latched =
            input.is_held(InputButton::Ok) || input.is_held(InputButton::Cancel);
        return true;
    }
    let PartyMenuFocus::Quit { choice } = &mut state.focus else {
        return false;
    };
    if input.was_pressed(InputButton::Cancel) || input.was_pressed(InputButton::Ok) {
        let cancel = input.was_pressed(InputButton::Cancel);
        sounds.write(PlaySound::menu(if cancel {
            SoundEffect::Back
        } else {
            SoundEffect::Cursor
        }));
        // Repeated confirmation must not accept the button that opened the dialog.
        if !cancel && *choice == QuitChoice::Yes {
            requests.exits.write(AppExit::Success);
        } else if !cancel && *choice == QuitChoice::MainScreen {
            requests.aborts.write(MenuAbort);
            for channel in SoundChannel::sound_effect_channels() {
                requests.stops.write(StopSound { channel });
            }
            requests.scenes.write(SceneRequest::Goto(Scene::Title));
        } else {
            state.focus = PartyMenuFocus::Commands;
            state.quit_input_latched = true;
            if let Some(screen) = mounted.quit.take() {
                commands.entity(screen.root).despawn();
            }
            update_cursors(commands, ui, state, mounted);
        }
    } else {
        let horizontal = input.was_pressed_or_repeated(InputButton::Left)
            || input.was_pressed_or_repeated(InputButton::Right);
        let vertical = input.was_pressed_or_repeated(InputButton::Up)
            || input.was_pressed_or_repeated(InputButton::Down);
        let next = match (*choice, horizontal, vertical) {
            (QuitChoice::Yes, true, _) => QuitChoice::No,
            (QuitChoice::No, true, _) => QuitChoice::Yes,
            (QuitChoice::Yes | QuitChoice::No, false, true) => QuitChoice::MainScreen,
            (QuitChoice::MainScreen, false, true) => QuitChoice::No,
            (current, _, _) => current,
        };
        if next != *choice {
            *choice = next;
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
            refresh(commands, ui, mounted, state, memory);
        }
    }
    true
}

/// Draws the confirmation in native 640-by-480 menu pixels above Main's windows.
pub(super) fn refresh(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut PartyMainUi,
    state: &PartyMainState,
    memory: &FF7Memory,
) {
    let PartyMenuFocus::Quit { choice } = state.focus else {
        return;
    };
    if let Some(screen) = mounted.quit.take() {
        commands.entity(screen.root).despawn();
    }
    let screen = ui.spawn_screen(commands, ());
    commands.entity(mounted.screen.root).add_child(screen.root);
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &screen,
        UiWindowId::Party { depth: 4 },
        layout::QUIT_CONFIRM_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    let canvas = UiCanvas::new_child(window.surface.render_layers().clone(), 240.0, screen.root);
    ui.solid_rect_handle(
        commands,
        &canvas,
        UiSizeHighRes::new(640, 480),
        Color::BLACK,
        UiPointHighRes::new(320, 240),
        window.z - 1.0,
    );
    let game = ui.text.game;
    let text = &game.quit;
    for (row, label) in [
        text.question,
        text.game,
        ui.text.lifestream.quit.return_to_desktop,
    ]
    .into_iter()
    .enumerate()
    {
        ui.label(
            commands,
            &window.surface,
            label,
            FontColor::White,
            UiPointHighRes::new(100, 18 + 26 * row),
            5.0,
            1.0,
        );
    }
    let main_screen = ui.text.lifestream.quit.main_screen;
    for (label, center, y, selected) in [
        (text.yes, 100.0, 156.0, choice == QuitChoice::Yes),
        (text.no, 300.0, 156.0, choice == QuitChoice::No),
        (main_screen, 200.0, 196.0, choice == QuitChoice::MainScreen),
    ] {
        let text = Text::<Field>::from_str_lossy(label);
        let width = layout_plain_text(
            &text.text,
            &ui.gui,
            &FontColor::White,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max);
        // Layout widths are logical pixels; this subtracts half the native width.
        let x = center - width;
        ui.label(
            commands,
            &window.surface,
            label,
            if selected {
                FontColor::White
            } else {
                FontColor::Normal
            },
            UiPointHighRes::new(x, y),
            5.0,
            1.0,
        );
        if selected {
            ui.hand_cursor(
                commands,
                &window.surface,
                (),
                UiPointHighRes::new(x - 50.0, y + 8.0),
                6.0,
            );
        }
    }
    super::quit_icon::spawn(commands, ui, &window);
    mounted.quit = Some(screen);
}
