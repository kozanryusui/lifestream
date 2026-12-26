//! Config directional input changes selections and authoritative settings.

use super::{
    bindings::ACTIONS,
    choices,
    selection::{BindingDevice, ColorComponent, ColorCorner, ConfigRow, SoundChannel},
    state::{ConfigMenuState, Focus},
};
use lifestream_app::preferences::Preferences;
use lifestream_state::{ControllerMode, FF7Memory};

/// Applies directional input with wrapping selectors and clamped values.
pub(super) fn apply(
    state: &mut ConfigMenuState,
    memory: &mut FF7Memory,
    preferences: &mut Preferences,
    vertical: i8,
    horizontal: i8,
) -> bool {
    let changed;
    match state.focus {
        Focus::Root => {
            if vertical != 0 {
                state.row = state.row.adjacent(vertical);
                changed = true;
            } else if matches!(
                state.row,
                ConfigRow::BattleSpeed | ConfigRow::BattleMessage | ConfigRow::FieldMessage
            ) {
                let config = memory.settings_mut();
                let value = match state.row {
                    ConfigRow::BattleSpeed => &mut config.battle_speed,
                    ConfigRow::BattleMessage => &mut config.battle_message_speed,
                    _ => &mut config.message_speed,
                };
                let next = value.saturating_add_signed(horizontal);
                changed = next != *value;
                *value = next;
            } else {
                changed = choices::adjust(memory.settings_mut(), &state.row, horizontal);
                if state.row == ConfigRow::Controller && changed {
                    preferences.custom_controller =
                        memory.config().settings.controller_mode() == ControllerMode::Customize;
                }
            }
        }
        Focus::Corner => {
            state.corner = match (&state.corner, vertical != 0) {
                (ColorCorner::UpperLeft, true) | (ColorCorner::LowerRight, false) => {
                    ColorCorner::LowerLeft
                }
                (ColorCorner::UpperRight, true) | (ColorCorner::LowerLeft, false) => {
                    ColorCorner::LowerRight
                }
                (ColorCorner::LowerLeft, true) | (ColorCorner::UpperRight, false) => {
                    ColorCorner::UpperLeft
                }
                (ColorCorner::LowerRight, true) | (ColorCorner::UpperLeft, false) => {
                    ColorCorner::UpperRight
                }
            };
            changed = true;
        }
        Focus::Component => {
            if vertical != 0 {
                state.component = state.component.adjacent(vertical);
                changed = true;
            } else {
                let mut color = *state.colors.get(state.corner.index());
                let value = match state.component {
                    ColorComponent::Red => &mut color.r,
                    ColorComponent::Green => &mut color.g,
                    ColorComponent::Blue => &mut color.b,
                };
                let next = value.saturating_add_signed(horizontal);
                changed = next != *value;
                *value = next;
                state.colors.set(state.corner.index(), color);
            }
        }
        Focus::Sound => {
            if vertical != 0 {
                state.sound = if state.sound == SoundChannel::Music {
                    SoundChannel::Effects
                } else {
                    SoundChannel::Music
                };
                changed = true;
            } else {
                let value = if state.sound == SoundChannel::Music {
                    &mut preferences.music_volume
                } else {
                    &mut preferences.effects_volume
                };
                let next = value.saturating_add_signed(horizontal).min(100);
                changed = next != *value;
                *value = next;
            }
        }
        Focus::Capture => return false,
        Focus::Bindings => {
            if vertical != 0 {
                state.binding = (state.binding as i16 + i16::from(vertical))
                    .rem_euclid(ACTIONS.len() as i16) as usize;
                changed = true;
            } else {
                let next = if horizontal < 0 {
                    BindingDevice::Keyboard
                } else {
                    BindingDevice::Gamepad
                };
                changed = next != state.column;
                state.column = next;
            }
        }
    }

    changed
}
