//! Character summary rendering for party and reserve records lives here.
//!
//! The caller supplies resolved [`CharacterState`] data. Menu screens provide the draw target, high-resolution origin,
//! and depth while retaining ownership of portraits and screen-specific gauges.

use crate::art::{FixedMenuGlyph, MenuContext};
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    draw::UiDrawTarget,
    gauge::UiStatUnderbarStyle,
    resources::{FontColor, NumberColor},
    NumberFormat, UiPointHighRes,
};

use lifestream_formats::StatusEffect;

/// Draws a character record from a high-resolution target-local origin.
///
/// Current HP and MP show yellow at or below a quarter of their maximum. At 0
/// HP the name, level and every HP and MP value show red.
pub(crate) fn character_summary<Target>(
    ctx: &mut MenuContext,
    target: &Target,
    record: &CharacterState,
    origin: UiPointHighRes,
    z: f32,
) where
    Target: UiDrawTarget,
{
    let dead = record.hp_current == 0;
    ctx.ui.characters(
        ctx.commands,
        target,
        &record.name,
        if dead {
            FontColor::Red
        } else {
            FontColor::White
        },
        origin,
        z,
        1.0,
    );
    draw_fixed_label(
        ctx,
        target,
        [FixedMenuGlyph::UppercaseL, FixedMenuGlyph::UppercaseV],
        UiPointHighRes::new(origin.x, origin.y + 29.0),
        z,
    );
    ctx.ui.number(
        ctx.commands,
        target,
        u32::from(record.level),
        NumberFormat::digits(2),
        if dead {
            NumberColor::Red
        } else {
            NumberColor::Normal
        },
        UiPointHighRes::new(origin.x + 30.0, origin.y + 29.0),
        z,
    );
    draw_value_pair(
        ctx,
        target,
        origin.x,
        origin.y + 51.0,
        FixedMenuGlyph::UppercaseH,
        record.hp_current,
        record.hp_max,
        &UiStatUnderbarStyle::Hp,
        dead,
        z,
    );
    draw_value_pair(
        ctx,
        target,
        origin.x,
        origin.y + 73.0,
        FixedMenuGlyph::UppercaseM,
        record.mp_current,
        record.mp_max,
        &UiStatUnderbarStyle::Mp,
        dead,
        z,
    );
    if record.status_effects.contains(&StatusEffect::Sadness) {
        ctx.ui.label(
            ctx.commands,
            target,
            ctx.ui.text.game.menu.sadness,
            FontColor::Purple,
            UiPointHighRes::new(origin.x + 60.0, origin.y + 25.0),
            z,
            1.0,
        );
    }
    if record.status_effects.contains(&StatusEffect::Fury) {
        ctx.ui.label(
            ctx.commands,
            target,
            ctx.ui.text.game.menu.fury,
            FontColor::Purple,
            UiPointHighRes::new(origin.x + 60.0, origin.y + 25.0),
            z + 0.1,
            1.0,
        );
    }
}

/// Draws a current and maximum HP or MP pair relative to a summary origin.
///
/// `dead` draws both values red; otherwise a current value at or below a
/// quarter of `maximum` (truncated) draws yellow.
fn draw_value_pair<Target>(
    ctx: &mut MenuContext,
    target: &Target,
    origin_x: f32,
    value_y: f32,
    first_label_glyph: FixedMenuGlyph,
    current: u16,
    maximum: u16,
    underbar_style: &UiStatUnderbarStyle,
    dead: bool,
    z: f32,
) where
    Target: UiDrawTarget,
{
    draw_fixed_label(
        ctx,
        target,
        [first_label_glyph, FixedMenuGlyph::UppercaseP],
        UiPointHighRes::new(origin_x, value_y),
        z,
    );
    let (current_color, maximum_color) = if dead {
        (NumberColor::Red, NumberColor::Red)
    } else if current <= maximum / 4 {
        (NumberColor::Yellow, NumberColor::Normal)
    } else {
        (NumberColor::Normal, NumberColor::Normal)
    };
    ctx.ui.number(
        ctx.commands,
        target,
        u32::from(current),
        NumberFormat::digits(4),
        current_color,
        UiPointHighRes::new(origin_x + 30.0, value_y - 2.0),
        z,
    );
    ctx.ui.stat_value_slash(
        ctx.commands,
        target,
        UiPointHighRes::new(origin_x + 79.0, value_y - 2.0),
        z,
    );
    ctx.ui.number(
        ctx.commands,
        target,
        u32::from(maximum),
        NumberFormat::digits(4),
        maximum_color,
        UiPointHighRes::new(origin_x + 87.0, value_y - 2.0),
        z,
    );
    ctx.ui.stat_underbar(
        ctx.commands,
        target,
        UiPointHighRes::new(origin_x + 30.0, value_y + 15.0),
        current,
        maximum,
        underbar_style,
        z,
    );
}

/// Draws a two-glyph fixed-menu label at a high-resolution target-local position.
fn draw_fixed_label<Target>(
    ctx: &mut MenuContext,
    target: &Target,
    glyphs: [FixedMenuGlyph; 2],
    point: UiPointHighRes,
    z: f32,
) where
    Target: UiDrawTarget,
{
    let mut x = point.x;
    for glyph in glyphs {
        let placement = ctx.art.fixed_menu_glyphs.placement(&glyph).clone();
        ctx.ui.atlas_sprite(
            ctx.commands,
            target,
            &placement.sprite,
            UiPointHighRes::new(x, point.y),
            z,
        );
        x += placement.advance.x;
    }
}
