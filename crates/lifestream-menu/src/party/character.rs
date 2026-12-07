//! Party character record rendering lives here.

use crate::art::MenuContext;
use crate::widgets::character_summary;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    gauge::UiGaugeStyle,
    resources::{FontColor, NumberColor},
    window::UiWindowSurface,
    NumberFormat, UiPointHighRes,
};

use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_state::{ActivePartySlot, FF7Memory, LimitGaugeCondition};
use lifestream_vfs::Language;

/// Content depth within the party-detail window.
const CONTENT_Z: f32 = 1.0;
/// Gauge depth within the party-detail window, behind the headings whose cells reach the gauges.
const GAUGE_Z: f32 = 0.9;
/// Maximum logical width of party gauges.
const GAUGE_WIDTH: f32 = 58.0;

/// Draws a party slot from its current character record.
pub(super) fn draw(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    slot: &ActivePartySlot,
    row_y: f32,
) {
    let Ok(record) = CharacterState::party(memory, catalog, slot) else {
        return;
    };
    character_summary(
        ctx,
        surface,
        &record,
        UiPointHighRes::new(172, 25.0 + row_y),
        CONTENT_Z,
    );
    // Japanese headings draw at the dialog scale of 8/9, which keeps them above
    // their gauges as in original screenshots.
    let scale = if ctx.ui.text.language == Language::Ja {
        8.0 / 9.0
    } else {
        1.0
    };
    // The command panel starts 149 native pixels after the label. A 4 pixel gap keeps them apart.
    ctx.ui.narrowed_characters(
        ctx.commands,
        surface,
        &Text::<FieldText>::from_str_lossy(ctx.ui.text.game.menu.next_level).text,
        FontColor::White,
        UiPointHighRes::new(327, 45.0 + row_y),
        145.0,
        CONTENT_Z,
        scale,
    );
    ctx.ui.horizontal_gauge(
        ctx.commands,
        surface,
        UiPointHighRes::new(341, 66.0 + row_y),
        GAUGE_WIDTH,
        f32::from(record.level_progress_bar),
        &UiGaugeStyle::Experience,
        GAUGE_Z,
    );
    ctx.ui.label(
        ctx.commands,
        surface,
        ctx.ui.text.game.menu.limit_level,
        FontColor::White,
        UiPointHighRes::new(327, 86.0 + row_y),
        CONTENT_Z,
        scale,
    );
    // Translated headings can reach the value position of the English layout.
    let limit_x = (434.0_f32).max(
        327.0
            + ctx
                .ui
                .label_width(surface, ctx.ui.text.game.menu.limit_level)
                * 2.0
                * scale
            + 6.0,
    );
    ctx.ui.number(
        ctx.commands,
        surface,
        u32::from(record.limit_level),
        NumberFormat::digits(1),
        NumberColor::Normal,
        UiPointHighRes::new(limit_x, 90.0 + row_y),
        CONTENT_Z,
    );
    let style = match record.limit_gauge_condition() {
        LimitGaugeCondition::Normal => UiGaugeStyle::LimitNormal,
        LimitGaugeCondition::Sadness => UiGaugeStyle::LimitSadness,
        LimitGaugeCondition::Fury => UiGaugeStyle::LimitFury,
        LimitGaugeCondition::Full => UiGaugeStyle::LimitFull,
    };
    let fill = ((u16::from(record.limit_bar_status) * 116) >> 8) as f32 / 2.0;
    ctx.ui.horizontal_gauge(
        ctx.commands,
        surface,
        UiPointHighRes::new(341, 107.0 + row_y),
        GAUGE_WIDTH,
        fill,
        &style,
        GAUGE_Z,
    );
}
