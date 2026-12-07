//! Config input edits settings after the parent transition settles.
//!
//! Independent consumers apply settings. Color edits stay in the preview until
//! corner selection closes; leaving other panels retains their changes. Assist
//! on the root rows opens the Options screen.

use super::{
    bindings::ACTIONS,
    render,
    selection::{BindingDevice, ColorComponent, ColorCorner, ConfigRow},
    state::Focus,
};
use crate::art::{MenuArt, MenuContext};
use crate::input::MenuInput;
use crate::options;
use crate::party::{context::PartyMenuContext, transition};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{customize::BindingCapture, InputButton};
use lifestream_app::preferences::Preferences;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_app::resource::ItemCatalog;

/// Handles settled Config input and redraws after navigation or physical capture.
pub(super) fn handle(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    mut preferences: ResMut<Preferences>,
    mut capture: ResMut<BindingCapture>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
    catalog: Res<ItemCatalog>,
    time: Res<Time<Real>>,
) {
    let Some(context) = menu.config_input() else {
        return;
    };
    let state = context.state;
    let mounted = context.ui;
    let transition = context.transition;
    let mut changed = false;
    let frame = (time.elapsed_secs_f64() * 60.0) as u64;
    let elapsed = state
        .slider_frame
        .map_or(0, |previous| frame.saturating_sub(previous))
        .min(127) as i8;
    state.slider_frame = Some(frame);
    if capture.completed {
        capture.completed = false;
        state.focus = Focus::Bindings;
        changed = true;
        sounds.write(PlaySound::menu(SoundEffect::Id(2)));
    }
    if state.focus == Focus::Capture {
        return;
    }
    let vertical = if input.was_pressed_or_repeated(InputButton::Up) {
        -1i8
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        1
    } else {
        0
    };
    let continuous = state.focus == Focus::Component
        || (state.focus == Focus::Root
            && matches!(
                state.row,
                ConfigRow::BattleSpeed | ConfigRow::BattleMessage | ConfigRow::FieldMessage
            ));
    let horizontal = if continuous {
        let steps = if input.was_pressed(InputButton::Left) || input.was_pressed(InputButton::Right)
        {
            1
        } else {
            elapsed
        };
        if input.is_held(InputButton::Left) {
            -steps
        } else if input.is_held(InputButton::Right) {
            steps
        } else {
            0
        }
    } else if input.was_pressed_or_repeated(InputButton::Left) {
        -1i8
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        1
    } else {
        0
    };
    if state.focus == Focus::Root && input.was_pressed(InputButton::Assist) {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        options::open(&mut commands, &mut ui, memory.memory.window_corner_colors());
        return;
    }
    if input.was_pressed(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        match state.focus {
            Focus::Root => {
                transition::start_to_main(
                    &mut commands,
                    &mut ui,
                    transition,
                    &mounted.screen,
                    &mounted.command,
                );
                return;
            }
            Focus::Corner => {
                *memory.memory.window_corner_colors_mut() = state.colors.clone();
                state.focus = Focus::Root;
            }
            Focus::Component => state.focus = Focus::Corner,
            Focus::Sound | Focus::Bindings | Focus::Capture => state.focus = Focus::Root,
        }
        changed = true;
    } else if input.was_pressed(InputButton::Ok) {
        match state.focus {
            Focus::Root => match state.row {
                ConfigRow::WindowColor => {
                    state.colors = memory.memory.window_corner_colors().clone();
                    state.corner = ColorCorner::UpperLeft;
                    state.component = ColorComponent::Red;
                    state.focus = Focus::Corner;
                    changed = true;
                }
                ConfigRow::Sound => {
                    state.focus = Focus::Sound;
                    changed = true;
                }
                ConfigRow::Controller if preferences.custom_controller => {
                    state.focus = Focus::Bindings;
                    changed = true;
                }
                _ => {}
            },
            Focus::Corner => {
                state.focus = Focus::Component;
                changed = true;
            }
            Focus::Bindings => {
                let Some(action) = ACTIONS.get(state.binding) else {
                    return;
                };
                capture.request = Some((*action, state.column == BindingDevice::Keyboard));
                state.focus = Focus::Capture;
                changed = true;
            }
            _ => {}
        }
        if changed {
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
    } else if vertical != 0 || horizontal != 0 {
        changed = super::navigation::apply(
            state,
            &mut memory.memory,
            &mut preferences,
            vertical,
            horizontal,
        );
        if changed && (!continuous || vertical != 0 || frame & 4 != 0) {
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
    }
    if changed {
        render::refresh(
            &mut MenuContext {
                art: &art,
                commands: &mut commands,
                ui: &mut ui,
            },
            mounted,
            state,
            &memory.memory,
            &preferences,
            &catalog,
        );
    }
}
