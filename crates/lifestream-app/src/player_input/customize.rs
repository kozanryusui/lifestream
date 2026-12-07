//! Physical binding capture edits application preferences before semantic sampling.
//!
//! Config requests an action and device column. Capture waits for release of
//! existing input, swaps conflicts, and suppresses semantic input until release.

use super::{focused_gamepads, InputButton, InputButtonBinding, InputButtonConfig, PhysicalInput};
use crate::{game::GameMemory, preferences::Preferences};

use bevy::prelude::*;
use lifestream_state::ControllerMode;

/// Owns a binding request until physical input capture finishes.
#[derive(Resource, Default)]
pub struct BindingCapture {
    /// Requested semantic action and keyboard column flag, supplied by Config.
    pub request: Option<(InputButton, bool)>,
    /// Whether every existing button has been released before capture.
    armed: bool,
    /// Blocks semantic input until the captured button is released.
    pub(super) suppress: bool,
    /// Completion latch consumed by Config to redraw and play confirmation.
    pub completed: bool,
}

/// Applies preference bindings and captures a requested input before sampling.
///
/// Gamepads count only while a game window has the focus.
pub(super) fn apply(
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    gamepads: Query<&Gamepad>,
    mut preferences: ResMut<Preferences>,
    mut config: ResMut<InputButtonConfig>,
    mut capture: ResMut<BindingCapture>,
    memory: Option<ResMut<GameMemory>>,
    defaults: Local<InputButtonConfig>,
) {
    if let Some(mut memory) = memory {
        let mode = if preferences.custom_controller {
            ControllerMode::Customize
        } else {
            ControllerMode::Normal
        };
        if memory.memory.config().settings.controller_mode() != mode {
            memory.memory.settings_mut().set_controller_mode(mode);
        }
    }
    let gamepads = focused_gamepads(&windows, &gamepads);
    let released = keyboard.get_pressed().next().is_none()
        && gamepads
            .iter()
            .all(|pad| pad.get_pressed().next().is_none());
    if released {
        capture.suppress = false;
    }
    if let Some((target, keyboard_column)) = capture.request {
        capture.suppress = true;
        if !capture.armed {
            capture.armed = released;
        } else {
            let source = if keyboard_column {
                keyboard
                    .get_just_pressed()
                    .next()
                    .map(|key| PhysicalInput::Key { key_code: *key })
            } else {
                gamepads.iter().find_map(|pad| {
                    pad.get_just_pressed()
                        .next()
                        .map(|button| PhysicalInput::GamepadButton { button: *button })
                })
            };
            if let Some(source) = source {
                let selected = preferences.bindings.iter().position(|binding| {
                    binding.target == target
                        && matches!(binding.source, PhysicalInput::Key { .. }) == keyboard_column
                        && !matches!(binding.source, PhysicalInput::GamepadAxis { .. })
                });
                let previous = selected.map(|index| preferences.bindings[index].source.clone());
                if let Some(previous) = previous {
                    for binding in &mut preferences.bindings {
                        if binding.source == source {
                            binding.source = previous.clone();
                        }
                    }
                }
                if let Some(index) = selected {
                    preferences.bindings[index].source = source;
                } else {
                    preferences
                        .bindings
                        .push(InputButtonBinding { target, source });
                }
                capture.request = None;
                capture.armed = false;
                capture.completed = true;
            }
        }
    } else {
        capture.armed = false;
    }
    let bindings = if preferences.custom_controller {
        &preferences.bindings
    } else {
        &defaults.buttons
    };
    if &config.buttons != bindings {
        config.buttons = bindings.clone();
        capture.suppress = !released;
    }
}
