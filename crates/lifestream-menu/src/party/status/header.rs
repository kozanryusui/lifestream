//! Common Status character header and progress drawing live here.

use crate::art::{FixedMenuGlyph, MenuContext};
use crate::widgets::character_summary;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    gauge::UiGaugeStyle,
    resources::{FontColor, NumberColor, UiPortraitSize},
    NumberFormat, UiPointHighRes,
};

use lifestream_state::LimitGaugeCondition;

/// Draws the common character summary and progress in native menu pixels.
pub(super) fn header(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    character: &CharacterState,
    catalog: &ItemCatalog,
    z: f32,
) {
    ctx.ui.portrait(
        ctx.commands,
        canvas,
        &character.character_id,
        &UiPortraitSize::Summary,
        UiPointHighRes::new(13, 9),
        z,
    );
    character_summary(ctx, canvas, character, UiPointHighRes::new(103, 18), z);
    for (label, x, y, value) in [
        (&catalog.experience_label, 337, 16, character.exp_current),
        (&catalog.next_level_label, 400, 66, character.exp_to_next),
    ] {
        ctx.ui.characters(
            ctx.commands,
            canvas,
            label,
            FontColor::White,
            UiPointHighRes::new(247, y - 3),
            z,
            1.0,
        );
        ctx.ui.number(
            ctx.commands,
            canvas,
            value,
            NumberFormat::digits(10),
            NumberColor::Normal,
            UiPointHighRes::new(x, y),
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
            UiPointHighRes::new(x + 120, y + 2),
            z,
        );
    }
    // Gauge widths use logical pixels, half the native menu coordinates.
    ctx.ui.horizontal_gauge(
        ctx.commands,
        canvas,
        UiPointHighRes::new(328, 42),
        58.0,
        f32::from(character.level_progress_bar),
        &UiGaugeStyle::Experience,
        z,
    );
    ctx.ui.label(
        ctx.commands,
        canvas,
        ctx.ui.text.game.menu.limit_level,
        FontColor::White,
        UiPointHighRes::new(249, 90),
        z,
        1.0,
    );
    // Translated headings can reach the value position of the English layout.
    let limit_x = (356.0_f32).max(
        249.0
            + ctx
                .ui
                .label_width(canvas, ctx.ui.text.game.menu.limit_level)
                * 2.0
            + 6.0,
    );
    ctx.ui.number(
        ctx.commands,
        canvas,
        u32::from(character.limit_level),
        NumberFormat::digits(1),
        NumberColor::Normal,
        UiPointHighRes::new(limit_x, 94),
        z,
    );
    let style = match character.limit_gauge_condition() {
        LimitGaugeCondition::Normal => UiGaugeStyle::LimitNormal,
        LimitGaugeCondition::Fury => UiGaugeStyle::LimitFury,
        LimitGaugeCondition::Sadness => UiGaugeStyle::LimitSadness,
        LimitGaugeCondition::Full => UiGaugeStyle::LimitFull,
    };
    let fill = f32::from((u16::from(character.limit_bar_status) * 116) >> 8) / 2.0;
    ctx.ui.horizontal_gauge(
        ctx.commands,
        canvas,
        UiPointHighRes::new(403, 90),
        58.0,
        fill,
        &style,
        z,
    );
}
