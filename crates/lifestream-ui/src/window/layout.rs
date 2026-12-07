//! Window identity, depth, and coordinate policies live here.
//!
//! Window identities choose camera and depth bands. Geometry helpers convert
//! top-left logical rectangles into Bevy UI root translations and clamp field
//! dialog coordinates to the visible viewport.

use crate::{camera::UI_HEIGHT, geometry::LogicalUiRect, resources::UiArtSet};
use lifestream_render::layer::UiPlane;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_types::WindowId;

/// Maximum X coordinate for the right edge of a window in logical UI pixels.
const SCREEN_RIGHT: i32 = 312;
/// Maximum Y coordinate for the bottom edge of a window in logical UI pixels.
const SCREEN_BOTTOM: i32 = 224;
/// Minimum margin from the left and top screen edges in logical UI pixels.
const SCREEN_MARGIN: i16 = 8;
/// Z units reserved for each menu window and its child layers.
const MENU_WINDOW_DEPTH_STRIDE: f32 = 10.0;

/// Identifies a generic UI window.
///
/// Save-browser, name-entry, shop, party, options and reward windows draw on
/// [`UiPlane::Menu`]; debug windows draw on [`UiPlane::Global`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiWindowId {
    /// Native save-browser window at a menu-local depth band.
    SaveBrowser {
        /// Relative depth band in ten logical UI Z-unit steps.
        depth: u8,
    },
    /// Field-script dialog slot.
    FieldDialog(WindowId),
    /// World dialog at the ordinary dialog depth band, drawn on [`UiPlane::World`].
    WorldDialog,
    /// Entity debug menu list window.
    EntityDebugList,
    /// Entity debug information window.
    EntityDebugInfo {
        /// VM entity-table slot in VM entity-table units.
        slot: usize,
    },
    /// Field-model entity debug menu list window.
    ModelEntityDebugList,
    /// Field-model entity debug information window.
    ModelEntityDebugInfo {
        /// Field-local model slot in model-list units.
        slot: usize,
    },
    /// Game-moment debug display window.
    GameMomentDebug,
    /// Name-entry prompt window.
    NameEntryPrompt,
    /// Name-entry portrait and editable name window.
    NameEntryName,
    /// Name-entry character grid window.
    NameEntryGrid,
    /// Name-entry command window.
    NameEntryCommands,
    /// Shop window at a menu-local depth band.
    Shop {
        /// Relative depth of the window in UI Z units.
        depth: u8,
    },
    /// Party-menu window at a menu-local depth band.
    Party {
        /// Relative depth band in ten-UI-Z-unit steps.
        depth: u8,
    },
    /// Battle window at a menu-local depth band, drawn on [`UiPlane::Battle`].
    Battle {
        /// Relative depth band in ten logical UI Z-unit steps.
        depth: u8,
    },
    /// Battle reward-screen window at a menu-local depth band.
    Reward {
        /// Relative depth band in ten logical UI Z-unit steps.
        depth: u8,
    },
    /// Options window at a depth band above every party-menu band.
    Options {
        /// Relative depth band in ten logical UI Z-unit steps; band 0 lies at party band 10.
        depth: u8,
    },
    /// Notification window above every scene and menu, drawn on [`UiPlane::Overlay`].
    Notification,
}

impl UiWindowId {
    /// Returns the [`UiPlane`] used by this window's chrome and content.
    pub(crate) fn plane(&self) -> UiPlane {
        match self {
            Self::FieldDialog(_) => UiPlane::Field,
            Self::WorldDialog => UiPlane::World,
            Self::EntityDebugList
            | Self::EntityDebugInfo { .. }
            | Self::ModelEntityDebugList
            | Self::ModelEntityDebugInfo { .. }
            | Self::GameMomentDebug => UiPlane::Global,
            Self::Notification => UiPlane::Overlay,
            Self::SaveBrowser { .. }
            | Self::NameEntryPrompt
            | Self::NameEntryName
            | Self::NameEntryGrid
            | Self::NameEntryCommands
            | Self::Shop { .. }
            | Self::Party { .. }
            | Self::Options { .. }
            | Self::Reward { .. } => UiPlane::Menu,
            Self::Battle { .. } => UiPlane::Battle,
        }
    }

    /// Returns the texture-set context of content drawn into this window.
    ///
    /// Battle windows and dialogs use the `_l` context. The reward screens run
    /// in the field menu system and use the `_h` context like the other menus.
    pub(crate) fn art_set(&self) -> UiArtSet {
        match self {
            Self::FieldDialog(_) | Self::WorldDialog | Self::Battle { .. } => UiArtSet::Low,
            Self::SaveBrowser { .. }
            | Self::EntityDebugList
            | Self::EntityDebugInfo { .. }
            | Self::ModelEntityDebugList
            | Self::ModelEntityDebugInfo { .. }
            | Self::GameMomentDebug
            | Self::Notification
            | Self::NameEntryPrompt
            | Self::NameEntryName
            | Self::NameEntryGrid
            | Self::NameEntryCommands
            | Self::Shop { .. }
            | Self::Party { .. }
            | Self::Options { .. }
            | Self::Reward { .. } => UiArtSet::High,
        }
    }

    /// Returns the [`RenderLayers`] component used by this window's entities.
    pub(crate) fn render_layers(&self) -> RenderLayers {
        RenderLayers::layer(self.plane().id())
    }

    /// Returns the window Z position in Bevy UI render units.
    pub fn z_position(&self) -> f32 {
        match self {
            Self::WorldDialog => UiPlane::WINDOW_Z + 40.0,
            Self::FieldDialog(window) => {
                UiPlane::WINDOW_Z + (WindowId::COUNT as f32 - window.as_u8() as f32) * 10.0
            }
            Self::EntityDebugList | Self::ModelEntityDebugList => UiPlane::CONTENT_Z + 80.0,
            Self::EntityDebugInfo { slot } | Self::ModelEntityDebugInfo { slot } => {
                UiPlane::CONTENT_Z + 90.0 + *slot as f32
            }
            Self::GameMomentDebug => UiPlane::CONTENT_Z + 80.0,
            Self::Notification => UiPlane::CONTENT_Z + 70.0,
            Self::NameEntryPrompt => UiPlane::CONTENT_Z + 40.0,
            Self::NameEntryName => UiPlane::CONTENT_Z + 41.0,
            Self::NameEntryCommands => UiPlane::CONTENT_Z + 42.0,
            Self::NameEntryGrid => UiPlane::CONTENT_Z + 43.0,
            Self::Shop { depth } => UiPlane::CONTENT_Z + 40.0 + f32::from(*depth),
            Self::Party { depth }
            | Self::SaveBrowser { depth }
            | Self::Battle { depth }
            | Self::Reward { depth } => {
                UiPlane::CONTENT_Z + 40.0 + f32::from(*depth) * MENU_WINDOW_DEPTH_STRIDE
            }
            Self::Options { depth } => {
                UiPlane::CONTENT_Z + 40.0 + (10.0 + f32::from(*depth)) * MENU_WINDOW_DEPTH_STRIDE
            }
        }
    }
}

/// Defines Z ordering for children inside a [`super::UiWindow`] root.
///
/// Dialog text and its choice cursor lie below the border, as the field
/// window renderer draws the background, the cursor and the text before the
/// border. A closing or opening frame therefore covers the text that reaches
/// its border band.
///
/// The content root stays at Z `3`: menu windows use depth bands of ten Z
/// units, and their content draws at local Z up to `5` above the root, so
/// it stays below the next band, where the next window and the screen
/// transition overlay start.
#[derive(Debug, Clone, Copy)]
pub(crate) enum UiWindowLayer {
    /// Background gradient quad at Z `0`.
    Background,
    /// Dialog text glyphs drawn below the border at Z `1`.
    Text,
    /// Dialog choice cursor hand pointer drawn above text and below the border at Z `1.5`.
    Cursor,
    /// Border edge pieces at Z `2`.
    BorderEdge,
    /// Border corner pieces drawn above edges at Z `2.5`.
    BorderCorner,
    /// Root for content attached above window chrome at Z `3`.
    Content,
}

impl UiWindowLayer {
    /// Returns the Z offset within the window root in UI render units.
    pub(crate) fn z(self) -> f32 {
        match self {
            Self::Background => 0.0,
            Self::Text => 1.0,
            Self::Cursor => 1.5,
            Self::BorderEdge => 2.0,
            Self::BorderCorner => 2.5,
            Self::Content => 3.0,
        }
    }
}

/// Clamps a window position to the visible logical UI rectangle.
pub(crate) fn clamp_window_position(x: i16, y: i16, w: u16, h: u16) -> (i16, i16) {
    let mut clamped_x = x.max(SCREEN_MARGIN);
    let mut clamped_y = y.max(SCREEN_MARGIN);
    if i32::from(clamped_x) + i32::from(w) > SCREEN_RIGHT {
        clamped_x = (SCREEN_RIGHT - i32::from(w)) as i16;
    }
    if i32::from(clamped_y) + i32::from(h) > SCREEN_BOTTOM {
        clamped_y = (SCREEN_BOTTOM - i32::from(h)) as i16;
    }
    (clamped_x, clamped_y)
}

/// Computes the Bevy center position from top-left logical UI coordinates.
pub(super) fn window_center(x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
    (x + width / 2.0, UI_HEIGHT - y - height / 2.0)
}

/// Converts a top-left logical UI rectangle into a Bevy window-root translation.
pub(crate) fn window_root_translation(rect: &LogicalUiRect, z: f32) -> Vec3 {
    let (center_x, center_y) = window_center(rect.x, rect.y, rect.width, rect.height);
    Vec3::new(center_x, center_y, z)
}
