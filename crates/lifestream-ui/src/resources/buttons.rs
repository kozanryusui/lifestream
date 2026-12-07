//! Button images that field text draws for its button codes.
//!
//! The Steam release with Japanese holds three sheets in `png/`. Each cell is
//! 100 pixels wide and high. A missing sheet leaves its device without images,
//! which is the normal case for the 2013 release, whose text holds few codes.
//!
//! | Sheet | Device | Cell order |
//! |---|---|---|
//! | `buttons.png` | Xbox | [`gamepad_cell`] |
//! | `buttons_ps4.png` | PlayStation | [`gamepad_cell`] |
//! | `buttons_pc_xx.png` | Keyboard | [`key_cell`] |
//!
//! Key caps follow the physical key of the binding. Each language sheet shows
//! the legend of its keyboard layout at the same cell.
//!
//! [`sync_button_images`] resolves each code to the image of the active device.

use super::{sheet::sheet_image, GuiResources};
use crate::{atlas::UiAtlasUv, color::UiColorMaterial};
use lifestream_app::{
    player_input::{ActiveInputDevice, InputButton, InputButtonConfig, InputDevice, PhysicalInput},
    vfs::VFS,
};

use anyhow::{anyhow, Result};
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};
use lifestream_formats::common::text::ButtonCode;
use lifestream_vfs::Language;

/// Cell size of the button sheets in texels.
const CELL: u32 = 100;
/// Columns of the key cap sheets.
const KEY_COLUMNS: u32 = 10;
/// Columns of the gamepad sheets.
const GAMEPAD_COLUMNS: u32 = 5;
/// Left and top distance of the drawn square from its cell in texels.
const IMAGE_INSET: (f32, f32) = (14.0, 12.0);
/// Size of the drawn square of a cell in texels.
const IMAGE_SIZE: f32 = 72.0;

/// Image of a button in a sheet.
#[derive(Clone, Debug)]
pub(crate) struct ButtonImage {
    /// Material of the sheet.
    pub(crate) material: Handle<UiColorMaterial>,
    /// Square of the button in the sheet.
    pub(crate) uv: UiAtlasUv,
}

/// Button sheets and the image of each code for the active input device.
pub(crate) struct ButtonImages {
    /// Key cap sheet of the language with its size in texels.
    keyboard: Option<(Handle<UiColorMaterial>, UVec2)>,
    /// Xbox sheet with its size in texels.
    xbox: Option<(Handle<UiColorMaterial>, UVec2)>,
    /// PlayStation sheet with its size in texels.
    playstation: Option<(Handle<UiColorMaterial>, UVec2)>,
    /// Image of each code that has a binding on the active input device.
    ///
    /// `None` until [`sync_button_images`] resolves the codes for the loaded sheets.
    active: Option<Vec<(ButtonCode, ButtonImage)>>,
}

impl ButtonImages {
    /// Loads the sheets that the game data holds.
    ///
    /// Fails when a sheet does not decode.
    pub(super) fn load(
        vfs: &VFS,
        images: &mut Assets<Image>,
        materials: &mut Assets<UiColorMaterial>,
    ) -> Result<Self> {
        let vfs = &vfs.vfs;
        let suffix = match vfs.language {
            Language::En => "en",
            Language::Fr => "fr",
            Language::De => "de",
            Language::Es => "es",
            Language::Ja => "ja",
        };
        let mut sheet = |name: &str| -> Result<Option<(Handle<UiColorMaterial>, UVec2)>> {
            let path = format!("ff7/data/png/{name}.png");
            if !vfs.file_exists(path.as_str()) {
                return Ok(None);
            }
            let image = Image::from_buffer(
                &vfs.get(path.as_str())?,
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::Default,
                RenderAssetUsages::RENDER_WORLD,
            )
            .map_err(|error| anyhow!("cannot decode {path}: {error}"))?;
            let extent = image.texture_descriptor.size;
            let size = UVec2::new(extent.width, extent.height);
            let material = materials.add(UiColorMaterial {
                texture: Some(images.add(sheet_image(image))),
                ..default()
            });
            Ok(Some((material, size)))
        };
        Ok(Self {
            keyboard: sheet(&format!("buttons_pc_{suffix}"))?,
            xbox: sheet("buttons")?,
            playstation: sheet("buttons_ps4")?,
            active: None,
        })
    }

    /// Returns the image of `code` on the active input device, or `None` when it has none.
    pub(crate) fn image(&self, code: &ButtonCode) -> Option<&ButtonImage> {
        self.active
            .iter()
            .flatten()
            .find(|(active, _)| active == code)
            .map(|(_, image)| image)
    }
}

/// Resolves the button image of each code when the device, the bindings or the sheets change.
///
/// Runs during [`Update`] before dialogs lay out new text. Text on screen keeps
/// the image it was laid out with.
pub(crate) fn sync_button_images(
    mut gui: ResMut<GuiResources>,
    device: Res<ActiveInputDevice>,
    config: Res<InputButtonConfig>,
) {
    // A language reload replaces the resource, which marks it changed but not
    // added, so unresolved images select the reload.
    if !(gui.buttons.active.is_none() || device.is_changed() || config.is_changed()) {
        return;
    }
    let buttons = &mut gui.buttons;
    let sheet = match device.0 {
        InputDevice::Keyboard => &buttons.keyboard,
        InputDevice::Xbox => &buttons.xbox,
        InputDevice::PlayStation => &buttons.playstation,
    };
    let columns = match device.0 {
        InputDevice::Keyboard => KEY_COLUMNS,
        InputDevice::Xbox | InputDevice::PlayStation => GAMEPAD_COLUMNS,
    };
    let Some((material, size)) = sheet.clone() else {
        buttons.active = Some(Vec::new());
        return;
    };
    buttons.active = Some(
        ButtonCode::ALL
            .into_iter()
            .filter_map(|code| {
                let target = input_button(&code);
                let cell = config
                    .buttons
                    .iter()
                    .filter(|binding| binding.target == target)
                    .find_map(|binding| match (&binding.source, &device.0) {
                        (PhysicalInput::Key { key_code }, InputDevice::Keyboard) => {
                            key_cell(key_code)
                        }
                        (PhysicalInput::GamepadButton { button }, InputDevice::Xbox)
                        | (PhysicalInput::GamepadButton { button }, InputDevice::PlayStation) => {
                            gamepad_cell(button)
                        }
                        _ => None,
                    })?;
                let x = (cell % columns * CELL) as f32 + IMAGE_INSET.0;
                let y = (cell / columns * CELL) as f32 + IMAGE_INSET.1;
                let uv = UiAtlasUv::from_rect(
                    x,
                    y,
                    IMAGE_SIZE,
                    IMAGE_SIZE,
                    size.x as f32,
                    size.y as f32,
                );
                Some((
                    code,
                    ButtonImage {
                        material: material.clone(),
                        uv,
                    },
                ))
            })
            .collect(),
    );
}

/// Returns the semantic button that a text code names.
fn input_button(code: &ButtonCode) -> InputButton {
    match code {
        ButtonCode::Ok => InputButton::Ok,
        ButtonCode::PageDown => InputButton::PageNext,
        ButtonCode::Camera => InputButton::Camera,
        ButtonCode::PageUp => InputButton::PagePrevious,
        ButtonCode::Target => InputButton::Target,
        ButtonCode::Start => InputButton::Start,
        ButtonCode::Assist => InputButton::Assist,
        ButtonCode::Up => InputButton::Up,
        ButtonCode::Down => InputButton::Down,
        ButtonCode::Left => InputButton::Left,
        ButtonCode::Right => InputButton::Right,
        ButtonCode::Menu => InputButton::Menu,
        ButtonCode::Switch => InputButton::Switch,
        ButtonCode::Cancel => InputButton::Cancel,
    }
}

/// Returns the cell of a gamepad button in reading order, five cells per row.
fn gamepad_cell(button: &GamepadButton) -> Option<u32> {
    Some(match button {
        GamepadButton::South => 0,
        GamepadButton::East => 1,
        GamepadButton::LeftTrigger => 2,
        GamepadButton::LeftTrigger2 => 3,
        GamepadButton::RightTrigger2 => 4,
        GamepadButton::West => 5,
        GamepadButton::North => 6,
        GamepadButton::RightTrigger => 7,
        GamepadButton::Select => 8,
        GamepadButton::Start => 9,
        GamepadButton::DPadUp => 10,
        GamepadButton::DPadDown => 11,
        GamepadButton::DPadRight => 12,
        GamepadButton::DPadLeft => 15,
        _ => return None,
    })
}

/// Returns the cell of a physical key in reading order, ten cells per row.
fn key_cell(key: &KeyCode) -> Option<u32> {
    Some(match key {
        KeyCode::Space => 1,
        KeyCode::Quote => 2,
        KeyCode::Comma => 3,
        KeyCode::Minus => 4,
        KeyCode::Period => 5,
        KeyCode::Slash => 6,
        KeyCode::Digit0 => 7,
        KeyCode::Digit1 => 8,
        KeyCode::Digit2 => 9,
        KeyCode::Digit3 => 10,
        KeyCode::Digit4 => 11,
        KeyCode::Digit5 => 12,
        KeyCode::Digit6 => 13,
        KeyCode::Digit7 => 14,
        KeyCode::Digit8 => 15,
        KeyCode::Digit9 => 16,
        KeyCode::Semicolon => 17,
        KeyCode::Equal => 18,
        KeyCode::KeyA => 19,
        KeyCode::KeyB => 20,
        KeyCode::KeyC => 21,
        KeyCode::KeyD => 22,
        KeyCode::KeyE => 23,
        KeyCode::KeyF => 24,
        KeyCode::KeyG => 25,
        KeyCode::KeyH => 26,
        KeyCode::KeyI => 27,
        KeyCode::KeyJ => 28,
        KeyCode::KeyK => 29,
        KeyCode::KeyL => 30,
        KeyCode::KeyM => 31,
        KeyCode::KeyN => 32,
        KeyCode::KeyO => 33,
        KeyCode::KeyP => 34,
        KeyCode::KeyQ => 35,
        KeyCode::KeyR => 36,
        KeyCode::KeyS => 37,
        KeyCode::KeyT => 38,
        KeyCode::KeyU => 39,
        KeyCode::KeyV => 40,
        KeyCode::KeyW => 41,
        KeyCode::KeyX => 42,
        KeyCode::KeyY => 43,
        KeyCode::KeyZ => 44,
        KeyCode::BracketLeft => 45,
        KeyCode::BracketRight => 46,
        KeyCode::Backslash => 47,
        KeyCode::Escape => 48,
        KeyCode::Enter => 49,
        KeyCode::Tab => 50,
        KeyCode::Backspace => 51,
        KeyCode::Insert => 52,
        KeyCode::Delete => 53,
        KeyCode::ArrowRight => 54,
        KeyCode::ArrowLeft => 55,
        KeyCode::ArrowDown => 56,
        KeyCode::ArrowUp => 57,
        KeyCode::PageUp => 58,
        KeyCode::PageDown => 59,
        KeyCode::Home => 60,
        KeyCode::End => 61,
        KeyCode::CapsLock => 62,
        KeyCode::ScrollLock => 63,
        KeyCode::NumLock => 64,
        KeyCode::PrintScreen => 65,
        KeyCode::Pause => 66,
        KeyCode::F1 => 67,
        KeyCode::F2 => 68,
        KeyCode::F3 => 69,
        KeyCode::F4 => 70,
        KeyCode::F5 => 71,
        KeyCode::F6 => 72,
        KeyCode::F7 => 73,
        KeyCode::F8 => 74,
        KeyCode::F9 => 75,
        KeyCode::F10 => 76,
        KeyCode::F11 => 77,
        KeyCode::F12 => 78,
        KeyCode::Numpad0 => 79,
        KeyCode::Numpad1 => 80,
        KeyCode::Numpad2 => 81,
        KeyCode::Numpad3 => 82,
        KeyCode::Numpad4 => 83,
        KeyCode::Numpad5 => 84,
        KeyCode::Numpad6 => 85,
        KeyCode::Numpad7 => 86,
        KeyCode::Numpad8 => 87,
        KeyCode::Numpad9 => 88,
        KeyCode::NumpadDecimal => 89,
        KeyCode::NumpadDivide => 90,
        KeyCode::NumpadMultiply => 91,
        KeyCode::NumpadSubtract => 92,
        KeyCode::NumpadAdd => 93,
        KeyCode::NumpadEnter => 94,
        KeyCode::ShiftLeft => 95,
        KeyCode::ControlLeft => 96,
        KeyCode::AltLeft => 97,
        KeyCode::SuperLeft => 98,
        KeyCode::ShiftRight => 99,
        KeyCode::ControlRight => 100,
        KeyCode::AltRight => 101,
        KeyCode::SuperRight => 102,
        KeyCode::ContextMenu => 103,
        KeyCode::Backquote => 104,
        KeyCode::IntlBackslash => 105,
        _ => return None,
    })
}
