//! Limit character-summary and gauge rendering lives here.

use crate::art::MenuContext;
use crate::widgets::character_summary;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    gauge::UiGaugeStyle,
    resources::{FontColor, NumberColor, UiPortraitSize},
    NumberFormat, UiPointHighRes,
};

use lifestream_state::{ActivePartySlot, FF7Memory, LimitGaugeCondition};

/// Draws the selected party record in screen-local native menu pixels.
pub(super) fn draw(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    slot: &ActivePartySlot,
    z: f32,
) {
    let Ok(record) = CharacterState::party(memory, catalog, slot) else {
        return;
    };
    ctx.ui.portrait(
        ctx.commands,
        canvas,
        &record.character_id,
        &UiPortraitSize::Summary,
        UiPointHighRes::new(18, 9),
        z,
    );
    character_summary(ctx, canvas, &record, UiPointHighRes::new(109, 20), z);
    ctx.ui.label(
        ctx.commands,
        canvas,
        ctx.ui.text.game.menu.limit_level,
        FontColor::White,
        UiPointHighRes::new(327, 19),
        z,
        1.0,
    );
    // Translated headings can reach the value position of the English layout.
    let limit_x = (434.0_f32).max(
        327.0
            + ctx
                .ui
                .label_width(canvas, ctx.ui.text.game.menu.limit_level)
                * 2.0
            + 6.0,
    );
    ctx.ui.number(
        ctx.commands,
        canvas,
        u32::from(record.limit_level),
        NumberFormat::digits(1),
        NumberColor::Normal,
        UiPointHighRes::new(limit_x, 23),
        z,
    );
    let style = match record.limit_gauge_condition() {
        LimitGaugeCondition::Normal => UiGaugeStyle::LimitNormal,
        LimitGaugeCondition::Sadness => UiGaugeStyle::LimitSadness,
        LimitGaugeCondition::Fury => UiGaugeStyle::LimitFury,
        LimitGaugeCondition::Full => UiGaugeStyle::LimitFull,
    };
    // The native fill is (gauge * 116) >> 8 pixels; gauge widths use logical pixels.
    let fill = f32::from((u16::from(record.limit_bar_status) * 116) >> 8) / 2.0;
    ctx.ui.horizontal_gauge(
        ctx.commands,
        canvas,
        UiPointHighRes::new(337, 43),
        58.0,
        fill,
        &style,
        z,
    );
    let game = ctx.ui.text.game;
    let check_x = super::layout::check_command_x(ctx.ui, canvas);
    for (label, x) in [(game.limit.set, 337.0), (game.limit.check, check_x)] {
        ctx.ui.label(
            ctx.commands,
            canvas,
            label,
            FontColor::White,
            UiPointHighRes::new(x, 81),
            z,
            1.0,
        );
    }
}
