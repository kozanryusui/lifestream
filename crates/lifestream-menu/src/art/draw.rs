//! Menu-only drawing helpers: gray bevels, scrollbars, value comparisons and materia slots.
//!
//! [`MenuDraw`] extends [`LifestreamUi`] for menu screens. The helpers that use
//! menu art take the [`MenuArt`] resource.

use super::{equipment::EquipmentSlotGlyph, MenuArt};

use bevy::prelude::*;
use lifestream_formats::{kernel::kernel1::MateriaSlotType, MateriaCategory};
use lifestream_ui::{
    atlas::UiPaletteSprite, draw::UiDrawTarget, resources::NumberColor, LifestreamUi, NumberFormat,
    UiDeltaHighRes, UiPointHighRes, UiPointLowRes, UiRectHighRes, UiSizeLowRes,
};

const BEVEL_EDGE: f32 = 0.5;
/// Width of a vertical scrollbar track in high-resolution menu pixels.
const SCROLLBAR_TRACK_WIDTH: u16 = 17;
/// Width of a vertical scrollbar thumb in high-resolution menu pixels.
const SCROLLBAR_THUMB_WIDTH: u16 = 16;

/// Selects the semantic color treatment of a gray beveled rectangle.
#[derive(Debug, Clone, Copy)]
pub enum UiGrayBevelStyle {
    /// Draws the translucent backing used behind equipment materia slots.
    EquipmentSlots,
    /// Draws the opaque dark track used by Shop scrollbars.
    ScrollbarTrack,
    /// Draws the translucent light thumb used by Shop scrollbars.
    ScrollbarThumb,
}

impl UiGrayBevelStyle {
    /// Returns fill, top, bottom, left, and right colors for this style.
    fn colors(&self) -> [Color; 5] {
        match self {
            Self::EquipmentSlots => [
                Color::srgba(80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0),
                Color::srgba(16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0),
                Color::srgba(112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0),
                Color::srgba(32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0),
                Color::srgba(112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0),
            ],
            Self::ScrollbarTrack => [
                Color::srgb(80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0),
                Color::srgb(16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0),
                Color::srgb(112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0),
                Color::srgb(32.0 / 255.0, 32.0 / 255.0, 32.0 / 255.0),
                Color::srgb(112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0),
            ],
            Self::ScrollbarThumb => [
                Color::srgba(160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0),
                Color::srgba(240.0 / 255.0, 240.0 / 255.0, 240.0 / 255.0, 160.0 / 255.0),
                Color::srgba(64.0 / 255.0, 64.0 / 255.0, 64.0 / 255.0, 160.0 / 255.0),
                Color::srgba(200.0 / 255.0, 200.0 / 255.0, 200.0 / 255.0, 160.0 / 255.0),
                Color::srgba(112.0 / 255.0, 112.0 / 255.0, 112.0 / 255.0, 160.0 / 255.0),
            ],
        }
    }
}

/// Stores high-resolution top-left positions for a numeric comparison row.
#[derive(Debug, Clone)]
pub struct UiComparisonLayout {
    /// Current number position in high-resolution target-local pixels.
    pub current: UiPointHighRes,
    /// Comparison-arrow position in high-resolution target-local pixels.
    pub arrow: UiPointHighRes,
    /// Proposed number position in high-resolution target-local pixels.
    pub proposed: UiPointHighRes,
}

/// Stores high-resolution geometry for an equipment materia-slot strip.
#[derive(Debug, Clone)]
pub struct UiEquipmentMateriaGeometry {
    /// Beveled backing rectangle in high-resolution target-local pixels.
    pub backing: UiRectHighRes,
    /// First socket top-left position in high-resolution target-local pixels.
    pub socket_origin: UiPointHighRes,
    /// First connector top-left position in high-resolution target-local pixels.
    pub connector_origin: UiPointHighRes,
    /// Displacement between adjacent serialized slots in high-resolution pixels.
    pub slot_step: UiDeltaHighRes,
}

/// Draws menu-only decorations through [`LifestreamUi`].
pub(crate) trait MenuDraw {
    /// Draws a gray rectangle with half-logical-pixel beveled edges.
    ///
    /// Zero-width or zero-height rectangles draw no entities.
    fn gray_beveled_rect<Target>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        rect: UiRectHighRes,
        style: &UiGrayBevelStyle,
        z: f32,
    ) where
        Target: UiDrawTarget;

    /// Draws a proportional vertical scrollbar for a high-resolution row range.
    ///
    /// Empty ranges and ranges whose rows all fit draw no entities. The first
    /// visible row is clamped to the final valid scroll origin.
    fn vertical_scrollbar<Target>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        rect: UiRectHighRes,
        visible_rows: usize,
        total_rows: usize,
        first_visible_row: usize,
        z: f32,
    ) where
        Target: UiDrawTarget;

    /// Draws fixed-number current and proposed values around a comparison arrow.
    fn comparison_values<Target>(
        &mut self,
        art: &MenuArt,
        commands: &mut Commands,
        target: &Target,
        current: u32,
        proposed: u32,
        format: NumberFormat,
        layout: &UiComparisonLayout,
        z: f32,
    ) where
        Target: UiDrawTarget;

    /// Draws equipment sockets and installed materia at high-resolution positions.
    ///
    /// Each `contents` entry corresponds to the source slot at the same index.
    /// [`None`] omits the orb. Contents assigned to [`MateriaSlotType::None`]
    /// are ignored. Only the first eight source slots are displayed. A link
    /// joins every two neighbouring slots of a linked group in `groups`.
    fn equipment_materia_slots<Target>(
        &mut self,
        art: &MenuArt,
        commands: &mut Commands,
        target: &Target,
        slots: &[MateriaSlotType],
        groups: &[Vec<usize>],
        geometry: &UiEquipmentMateriaGeometry,
        contents: &[Option<MateriaCategory>; 8],
        z: f32,
    ) where
        Target: UiDrawTarget;
}

impl MenuDraw for LifestreamUi<'_, '_> {
    /// Draws a gray rectangle with half-logical-pixel beveled edges.
    ///
    /// Zero-width or zero-height rectangles draw no entities.
    fn gray_beveled_rect<Target>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        rect: UiRectHighRes,
        style: &UiGrayBevelStyle,
        z: f32,
    ) where
        Target: UiDrawTarget,
    {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let x = f32::from(rect.x) / 2.0;
        let y = f32::from(rect.y) / 2.0;
        let width = f32::from(rect.width) / 2.0;
        let height = f32::from(rect.height) / 2.0;
        let [fill, top, bottom, left, right] = style.colors();
        self.solid_rect_centered(
            commands,
            target,
            UiSizeLowRes::new(width, height),
            fill,
            UiPointLowRes::new(x + width / 2.0, y + height / 2.0),
            z,
        );
        for (size, center, color) in [
            (
                UiSizeLowRes::new(width - BEVEL_EDGE, BEVEL_EDGE),
                UiPointLowRes::new(x + (width - BEVEL_EDGE) / 2.0, y + BEVEL_EDGE / 2.0),
                top,
            ),
            (
                UiSizeLowRes::new(width - BEVEL_EDGE, BEVEL_EDGE),
                UiPointLowRes::new(
                    x + (width - BEVEL_EDGE) / 2.0,
                    y + height - BEVEL_EDGE / 2.0,
                ),
                bottom,
            ),
            (
                UiSizeLowRes::new(BEVEL_EDGE, height - BEVEL_EDGE),
                UiPointLowRes::new(x + BEVEL_EDGE / 2.0, y + (height - BEVEL_EDGE) / 2.0),
                left,
            ),
            (
                UiSizeLowRes::new(BEVEL_EDGE, height),
                UiPointLowRes::new(x + width - BEVEL_EDGE / 2.0, y + height / 2.0),
                right,
            ),
        ] {
            self.solid_rect_centered(commands, target, size, color, center, z + 0.1);
        }
    }

    /// Draws a proportional vertical scrollbar for a high-resolution row range.
    ///
    /// Empty ranges and ranges whose rows all fit draw no entities. The first
    /// visible row is clamped to the final valid scroll origin.
    fn vertical_scrollbar<Target>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        rect: UiRectHighRes,
        visible_rows: usize,
        total_rows: usize,
        first_visible_row: usize,
        z: f32,
    ) where
        Target: UiDrawTarget,
    {
        if visible_rows == 0 || total_rows <= visible_rows {
            return;
        }
        self.gray_beveled_rect(
            commands,
            target,
            UiRectHighRes::new(rect.x, rect.y, SCROLLBAR_TRACK_WIDTH, rect.height),
            &UiGrayBevelStyle::ScrollbarTrack,
            z,
        );
        let Some(scaled_visible) = usize::from(rect.height).checked_mul(visible_rows) else {
            return;
        };
        let maximum_first_row = total_rows.saturating_sub(visible_rows);
        let Some(scaled_offset) =
            usize::from(rect.height).checked_mul(first_visible_row.min(maximum_first_row))
        else {
            return;
        };
        let thumb_height = (scaled_visible / total_rows).saturating_add(1);
        let thumb_offset = scaled_offset / total_rows;
        let Ok(thumb_height) = u16::try_from(thumb_height) else {
            return;
        };
        let Ok(thumb_offset) = i16::try_from(thumb_offset) else {
            return;
        };
        self.gray_beveled_rect(
            commands,
            target,
            UiRectHighRes::new(
                rect.x,
                rect.y.saturating_add(thumb_offset),
                SCROLLBAR_THUMB_WIDTH,
                thumb_height,
            ),
            &UiGrayBevelStyle::ScrollbarThumb,
            z + 0.1,
        );
    }

    /// Draws fixed-number current and proposed values around a comparison arrow.
    fn comparison_values<Target>(
        &mut self,
        art: &MenuArt,
        commands: &mut Commands,
        target: &Target,
        current: u32,
        proposed: u32,
        format: NumberFormat,
        layout: &UiComparisonLayout,
        z: f32,
    ) where
        Target: UiDrawTarget,
    {
        self.number(
            commands,
            target,
            current,
            format,
            NumberColor::Normal,
            layout.current,
            z,
        );
        let arrow: UiPaletteSprite = art.equipment.comparison_arrow().clone();
        self.atlas_sprite(commands, target, &arrow, layout.arrow, z);
        let color = if proposed > current {
            NumberColor::Yellow
        } else if proposed < current {
            NumberColor::Red
        } else {
            NumberColor::Normal
        };
        self.number(
            commands,
            target,
            proposed,
            format,
            color,
            layout.proposed,
            z,
        );
    }

    /// Draws equipment sockets and installed materia at high-resolution positions.
    ///
    /// Each `contents` entry corresponds to the source slot at the same index.
    /// [`None`] omits the orb. Contents assigned to [`MateriaSlotType::None`]
    /// are ignored. Only the first eight source slots are displayed. A link
    /// joins every two neighbouring slots of a linked group in `groups`.
    fn equipment_materia_slots<Target>(
        &mut self,
        art: &MenuArt,
        commands: &mut Commands,
        target: &Target,
        slots: &[MateriaSlotType],
        groups: &[Vec<usize>],
        geometry: &UiEquipmentMateriaGeometry,
        contents: &[Option<MateriaCategory>; 8],
        z: f32,
    ) where
        Target: UiDrawTarget,
    {
        self.gray_beveled_rect(
            commands,
            target,
            geometry.backing,
            &UiGrayBevelStyle::EquipmentSlots,
            z - 0.3,
        );
        // A connector sits before each slot whose left neighbour shares its group.
        for index in 1..slots.len().min(8) {
            if !groups
                .iter()
                .any(|group| group.contains(&(index - 1)) && group.contains(&index))
            {
                continue;
            }
            let sprite = art.equipment.slot_glyph(&EquipmentSlotGlyph::Link).clone();
            self.atlas_sprite(
                commands,
                target,
                &sprite,
                slot_point(&geometry.connector_origin, &geometry.slot_step, index),
                z + 0.1,
            );
        }
        for (index, slot) in slots.iter().take(8).enumerate() {
            let glyph = match slot {
                MateriaSlotType::EmptyUnlinked
                | MateriaSlotType::EmptyLeftLinked
                | MateriaSlotType::EmptyRightLinked => EquipmentSlotGlyph::NormalGrowth,
                MateriaSlotType::Unlinked
                | MateriaSlotType::LeftLinked
                | MateriaSlotType::RightLinked => EquipmentSlotGlyph::NoGrowth,
                MateriaSlotType::None => continue,
            };
            let point = slot_point(&geometry.socket_origin, &geometry.slot_step, index);
            let sprite = art.equipment.slot_glyph(&glyph).clone();
            self.atlas_sprite(commands, target, &sprite, point, z);

            let Some(category) = contents.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let materia = self.gui.materia.orb(category).clone();
            self.atlas_sprite(commands, target, &materia, point, z + 0.2);
        }
    }
}

/// Resolves a serialized slot position from its high-resolution origin and step.
fn slot_point(origin: &UiPointHighRes, step: &UiDeltaHighRes, index: usize) -> UiPointHighRes {
    UiPointHighRes::new(
        origin.x + step.x * index as f32,
        origin.y + step.y * index as f32,
    )
}
