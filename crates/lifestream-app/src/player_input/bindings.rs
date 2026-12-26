//! Default keyboard and gamepad bindings map physical input to semantic commands.
//!
//! The input plugin constructs this configuration at startup. Sampling, repeat
//! deadlines, and fixed-frame edge latching remain owned by the parent module.

use super::{
    AxisDirection, DebugInput, DebugInputBinding, InputButton, InputButtonBinding,
    InputButtonConfig, PhysicalInput,
};
use bevy::prelude::*;

impl Default for InputButtonConfig {
    /// Builds the default keyboard and gamepad mapping.
    fn default() -> Self {
        Self {
            buttons: vec![
                InputButtonBinding {
                    target: InputButton::Camera,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyQ,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Camera,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::LeftTrigger2,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Target,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyR,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Target,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::RightTrigger2,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Assist,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyH,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Assist,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::Select,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Up,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::ArrowUp,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Up,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::DPadUp,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Up,
                    source: PhysicalInput::GamepadAxis {
                        axis: GamepadAxis::LeftStickY,
                        direction: AxisDirection::Positive,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Down,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::ArrowDown,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Down,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::DPadDown,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Down,
                    source: PhysicalInput::GamepadAxis {
                        axis: GamepadAxis::LeftStickY,
                        direction: AxisDirection::Negative,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Left,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::ArrowLeft,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Left,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::DPadLeft,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Left,
                    source: PhysicalInput::GamepadAxis {
                        axis: GamepadAxis::LeftStickX,
                        direction: AxisDirection::Negative,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Right,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::ArrowRight,
                    },
                },
                InputButtonBinding {
                    target: InputButton::PagePrevious,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyC,
                    },
                },
                InputButtonBinding {
                    target: InputButton::PagePrevious,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::LeftTrigger,
                    },
                },
                InputButtonBinding {
                    target: InputButton::PageNext,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyV,
                    },
                },
                InputButtonBinding {
                    target: InputButton::PageNext,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::RightTrigger,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Right,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::DPadRight,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Right,
                    source: PhysicalInput::GamepadAxis {
                        axis: GamepadAxis::LeftStickX,
                        direction: AxisDirection::Positive,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Ok,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Space,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Ok,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::South,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Cancel,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyX,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Cancel,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::East,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Menu,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyM,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Menu,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::North,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Switch,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Tab,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Switch,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::West,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Start,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Enter,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Start,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::Start,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Encounters,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F1,
                    },
                },
                InputButtonBinding {
                    target: InputButton::Encounters,
                    source: PhysicalInput::GamepadButton {
                        button: GamepadButton::RightTrigger2,
                    },
                },
            ],
            debug_buttons: vec![
                DebugInputBinding {
                    target: DebugInput::Walkmesh,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyW,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::Exits,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyE,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::BackgroundTriggers,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::KeyT,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::BackgroundLayer,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Digit1,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::FieldLayer1,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Digit2,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::FieldLayer2,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Digit3,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::FieldLayer3,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Digit4,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::TileIds,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F10,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::EntityMenu,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F6,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::ModelEntityMenu,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F5,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::GameMoment,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F7,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::SetGil,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::F4,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::CameraOffsetReset,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Numpad5,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::CameraOffsetUp,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Numpad8,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::CameraOffsetDown,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Numpad2,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::CameraOffsetLeft,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Numpad4,
                    },
                },
                DebugInputBinding {
                    target: DebugInput::CameraOffsetRight,
                    source: PhysicalInput::Key {
                        key_code: KeyCode::Numpad6,
                    },
                },
            ],
            axis_dead_zone: 0.45,
            stick_dead_zone: 0.15,
        }
    }
}
