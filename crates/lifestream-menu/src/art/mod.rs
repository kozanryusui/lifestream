//! Menu-only art and drawing helpers.
//!
//! [`menu_art_load`] builds [`MenuArt`] from the shared UI atlas at boot.
//! Menu screens read it through the [`MenuDraw`] helpers and directly.

mod config;
mod context;
mod draw;
pub(crate) mod equipment;
mod fixed_menu_glyph;

pub(crate) use context::MenuContext;
pub(crate) use draw::{MenuDraw, UiComparisonLayout, UiEquipmentMateriaGeometry, UiGrayBevelStyle};
pub(crate) use fixed_menu_glyph::FixedMenuGlyph;

use lifestream_ui::{atlas::UiPaletteSprite, resources::GuiResources};

use bevy::prelude::*;

/// Holds the menu-only sprites of the shared UI atlas.
///
/// [`menu_art_load`] inserts it at boot; it stays unchanged for the lifetime
/// of the app.
#[derive(Resource)]
pub(crate) struct MenuArt {
    /// Music and sound-effect icons in Config editor row order.
    pub(crate) config_sound_icons: [UiPaletteSprite; 2],
    /// Fixed-advance menu glyph sprites selected through semantic identifiers.
    pub(crate) fixed_menu_glyphs: fixed_menu_glyph::FixedMenuGlyphResource,
    /// Equipment socket, linked connector and comparison-arrow sprites.
    pub(crate) equipment: equipment::EquipmentUiResource,
}

/// Inserts [`MenuArt`] at boot.
///
/// Runs during
/// [`AppLoadSystems::DerivedResources`](lifestream_app::state::AppLoadSystems::DerivedResources),
/// after [`GuiResources`] exists.
pub(crate) fn menu_art_load(mut commands: Commands, gui: Res<GuiResources>) -> Result {
    commands.insert_resource(MenuArt {
        config_sound_icons: config::load(&gui.atlas)?,
        fixed_menu_glyphs: fixed_menu_glyph::load_fixed_menu_glyphs(&gui.atlas)?,
        equipment: equipment::load_equipment_ui(&gui.atlas)?,
    });
    Ok(())
}
