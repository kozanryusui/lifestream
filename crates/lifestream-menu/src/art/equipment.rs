//! Equipment menu sprite resources live here.
//!
//! Required UI loading maps materia sockets, linked-slot connectors, and the
//! numeric comparison arrow into the indexed atlas. UI widgets and screens request them
//! through semantic identifiers without owning texture coordinates.

use lifestream_ui::atlas::{UiPaletteSprite, UiResourceAtlas};
use lifestream_ui::resources::palette_sprite::{load_palette_sprite, BattleWindowPage};

use anyhow::Result;

/// Source size of equipment socket sprites in texture pixels.
const SLOT_SOURCE_SIZE: usize = 32;
/// Equipment socket display size in logical UI pixels.
const SLOT_DISPLAY_SIZE: f32 = 16.0;
/// Source size of the comparison arrow in texture pixels.
const COMPARISON_ARROW_SOURCE_SIZE: usize = 16;
/// Comparison arrow display size in logical UI pixels.
const COMPARISON_ARROW_DISPLAY_SIZE: f32 = 8.0;

/// Selects a semantic equipment materia-slot sprite.
#[derive(Debug, Clone, Copy)]
pub enum EquipmentSlotGlyph {
    /// Displays a socket that permits materia growth.
    NormalGrowth,
    /// Displays a socket that prevents materia growth.
    NoGrowth,
    /// Displays the connector between a linked socket pair.
    Link,
}

/// Stores equipment decorations used across menu screens.
#[derive(Debug)]
pub(crate) struct EquipmentUiResource {
    /// Socket that permits materia growth.
    normal_growth: UiPaletteSprite,
    /// Socket that prevents materia growth.
    no_growth: UiPaletteSprite,
    /// Connector drawn between linked socket pairs.
    linked_connector: UiPaletteSprite,
    /// Cyan arrow drawn between current and proposed values.
    comparison_arrow: UiPaletteSprite,
}

impl EquipmentUiResource {
    /// Returns the equipment slot sprite selected by `glyph`.
    pub(crate) fn slot_glyph(&self, glyph: &EquipmentSlotGlyph) -> &UiPaletteSprite {
        match glyph {
            EquipmentSlotGlyph::NormalGrowth => &self.normal_growth,
            EquipmentSlotGlyph::NoGrowth => &self.no_growth,
            EquipmentSlotGlyph::Link => &self.linked_connector,
        }
    }

    /// Returns the cyan comparison-arrow sprite.
    pub(crate) fn comparison_arrow(&self) -> &UiPaletteSprite {
        &self.comparison_arrow
    }
}

/// Loads equipment decorations from the unified indexed UI atlas.
pub(super) fn load_equipment_ui(atlas: &UiResourceAtlas) -> Result<EquipmentUiResource> {
    Ok(EquipmentUiResource {
        normal_growth: load_palette_sprite(
            atlas,
            BattleWindowPage::A,
            1,
            224,
            64,
            SLOT_SOURCE_SIZE,
            SLOT_DISPLAY_SIZE,
        )?,
        no_growth: load_palette_sprite(
            atlas,
            BattleWindowPage::B,
            1,
            0,
            96,
            SLOT_SOURCE_SIZE,
            SLOT_DISPLAY_SIZE,
        )?,
        linked_connector: load_palette_sprite(
            atlas,
            BattleWindowPage::A,
            1,
            224,
            96,
            SLOT_SOURCE_SIZE,
            SLOT_DISPLAY_SIZE,
        )?,
        comparison_arrow: load_palette_sprite(
            atlas,
            BattleWindowPage::D,
            5,
            160,
            208,
            COMPARISON_ARROW_SOURCE_SIZE,
            COMPARISON_ARROW_DISPLAY_SIZE,
        )?,
    })
}
