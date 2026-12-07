//! Party-selection equipment and experience inspection lives here.
//!
//! The view reads the selected character without changing party membership.
//! Catalog definitions supply equipment text and materia socket layouts.

use crate::art::{FixedMenuGlyph, MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    gauge::UiGaugeStyle,
    resources::{FontColor, NumberColor, UiArtSet},
    text::layout::{layout_plain_text, TextKerning},
    NumberFormat, UiDeltaHighRes, UiPointHighRes, UiRectHighRes,
};

use lifestream_formats::{
    common::text::{Field as FieldText, Text},
    CharacterId,
};
use lifestream_state::FF7Memory;
use lifestream_vfs::Language;

/// Start of the Japanese experience labels in native pixels, `0x140`.
const JAPANESE_LABEL_X: f32 = 320.0;

/// Draws equipment, socket contents, and progress in screen-local native pixels.
pub(super) fn draw(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    character: &CharacterId,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    z: f32,
) {
    let Ok(record) = CharacterState::read(memory, catalog, character) else {
        return;
    };
    for (label, y, id, contents) in [
        (
            ctx.ui.text.game.party_select.weapon,
            309,
            Some(&record.weapon),
            Some(&record.materia_weapon),
        ),
        (
            ctx.ui.text.game.party_select.armor,
            376,
            Some(&record.armor),
            Some(&record.materia_armor),
        ),
        (
            ctx.ui.text.game.party_select.accessory,
            446,
            record.accessory.as_ref(),
            None,
        ),
    ] {
        // The name starts 66 pixels after the label. A 4 pixel gap keeps them apart.
        ctx.ui.narrowed_characters(
            ctx.commands,
            canvas,
            &Text::<FieldText>::from_str_lossy(label).text,
            FontColor::Cyan,
            UiPointHighRes::new(347, y),
            62.0,
            z,
            1.0,
        );
        let Some(definition) = id else {
            continue;
        };
        ctx.ui.characters(
            ctx.commands,
            canvas,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(413, y),
            z,
            1.0,
        );
        let (Some(slots), Some(contents)) = (&definition.materia_slots, contents) else {
            continue;
        };
        let categories = std::array::from_fn(|index| {
            contents
                .get(index)
                .and_then(Option::as_ref)
                .and_then(|materia| catalog.materia(materia.instance.id()))
                .map(|definition| definition.category)
        });
        let socket_y = if y == 309 { 343 } else { 412 };
        ctx.ui.equipment_materia_slots(
            ctx.art,
            ctx.commands,
            canvas,
            slots,
            &definition.materia_groups,
            &UiEquipmentMateriaGeometry {
                backing: UiRectHighRes::new(394, socket_y, 226, 24),
                socket_origin: UiPointHighRes::new(397, socket_y),
                connector_origin: UiPointHighRes::new(385, socket_y),
                slot_step: UiDeltaHighRes::new(28, 0),
            },
            &categories,
            z,
        );
    }
    let japanese = ctx.ui.text.language == Language::Ja;
    for (label, y, value) in [
        (&catalog.experience_label, 186, record.exp_current),
        (&catalog.next_level_label, 240, record.exp_to_next),
    ] {
        if japanese {
            // The Japanese executable starts both labels at X 0x140 instead of ending
            // them at X 0x1A2. A label narrows only where it would reach the first
            // digit: the number is right-aligned in ten 12-pixel slots from X 464.
            let digits = value.max(1).ilog10() as f32 + 1.0;
            let limit = 464.0 + (10.0 - digits) * 12.0 - 4.0 - JAPANESE_LABEL_X;
            ctx.ui.narrowed_characters(
                ctx.commands,
                canvas,
                label,
                FontColor::White,
                UiPointHighRes::new(JAPANESE_LABEL_X, y),
                limit,
                z,
                1.0,
            );
        } else {
            let width = layout_plain_text(
                label,
                &ctx.ui.gui,
                &FontColor::White,
                TextKerning::Normal,
                &UiArtSet::High,
            )
            .iter()
            .map(|glyph| glyph.x + glyph.width)
            .fold(0.0_f32, f32::max)
                * 2.0;
            ctx.ui.characters(
                ctx.commands,
                canvas,
                label,
                FontColor::White,
                UiPointHighRes::new(418.0 - width, y),
                z,
                1.0,
            );
        }
        ctx.ui.number(
            ctx.commands,
            canvas,
            value,
            NumberFormat::digits(10),
            NumberColor::Normal,
            UiPointHighRes::new(464, y + 5),
            z,
        );
        let suffix = ctx
            .art
            .fixed_menu_glyphs
            .placement(&FixedMenuGlyph::ExperienceSuffix)
            .sprite
            .clone();
        ctx.ui.atlas_sprite(
            ctx.commands,
            canvas,
            &suffix,
            UiPointHighRes::new(584, y + 5),
            z,
        );
    }
    // The native fill width is twice the stored progress; the gauge API uses logical pixels.
    ctx.ui.horizontal_gauge(
        ctx.commands,
        canvas,
        UiPointHighRes::new(421, 219),
        58.0,
        f32::from(record.level_progress_bar),
        &UiGaugeStyle::Experience,
        z,
    );
}
