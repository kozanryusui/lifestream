//! Builds the quads and the text of the ticket screen and the result screen.
//!
//! Both screens show the ticket grid, the panels and the prize list over
//! the background tiles. The ticket screen adds the runner page with the
//! runner number, top speed, stamina and name, and the gil after payment.
//! The result screen adds the finish list and the bubbles of the first two
//! runners.
//!
//! # Ticket cards
//!
//! A card of column `c` and row `r` turns about its vertical center line
//! `x = 34c + 23`. The flip offset `f` (`0..=16`) is half of the card width;
//! the edge that turns away shortens by `f / 4` rows at each end and the
//! other edge grows by the same amount, so a flat card (`f = 16`) covers
//! rows `34r + 41..34r + 75`. The label and the revealed prize tier use the
//! card corners.
//!
//! Positions are HUD pixels; see [`super::screen`].

use super::screen::{stream, ScreenDraws, ScreenQuad};
use crate::{
    data::{
        BACKGROUNDS, DIGITS, PAGE_NUMBERS, PRIZE_ICONS, RANK_NUMBERS, RESULT_LABELS, RESULT_PANELS,
        RESULT_ROWS, TICKET_LABELS, TICKET_PANELS, WINNER_BUBBLES,
    },
    sim::{
        tickets::{Tickets, COLUMNS, ROWS},
        ChocoboSim,
    },
    tables::HudSprite,
};

use bevy::prelude::*;
use lifestream_vfs::Language;

/// Card back texture stream.
const CARD_BACK: u8 = 5;
/// Card face texture stream.
const CARD_FACE: u8 = 4;
/// Pair label texture stream.
const PAIR_LABELS: u8 = 11;
/// Prize tier texture stream.
const TIERS: u8 = 9;
/// Card pitch in HUD pixels.
const CARD_PITCH: i32 = 34;
/// Center column of the first card.
const CARD_CENTER: i32 = 23;
/// Card texture extent: `0x3f080000`.
const CARD_UV_SIZE: Vec2 = Vec2::new(0.53125, 0.53125);
/// Card depth: `0x3f749ba6`.
const CARD_DEPTH: f32 = 0.9555;
/// Label texture extent: `0x3e051eb8` and `0x3e8a3d71`.
const LABEL_UV_SIZE: Vec2 = Vec2::new(0.13, 0.27);
/// Label texture row offset: the labels start 17 texels down.
const LABEL_TEXEL_ROW: f32 = 17.0;
/// Label texture size in texels.
const LABEL_TEXTURE: Vec2 = Vec2::new(256.0, 128.0);
/// Label depth: `0x3f71c433`.
const LABEL_DEPTH: f32 = 0.9444;
/// Prize tier texture extent: `0x3f07ae14` and `0x3e8a3d71`.
const TIER_UV_SIZE: Vec2 = Vec2::new(0.53, 0.27);
/// Prize tier texture V per tier: `0`, `0x3e8a3d71` and `0x3f07ae14`.
const TIER_V: [f32; 3] = [0.0, 0.27, 0.53];
/// Prize tier depth: `0x3f6eecc0`.
const TIER_DEPTH: f32 = 0.9333;
/// Card color of the cursor cell: `0x50`, or `0xb0` while the blink counter has bit 3.
const CURSOR_COLORS: [u8; 2] = [0x50, 0xb0];
/// Untinted card color.
const CARD_COLOR: u8 = 0x80;
/// Background texture extent: the tiles cover 232 of the 256 texture rows.
const BACKGROUND_UV_SIZE: Vec2 = Vec2::new(1.0, 232.0 / 256.0);
/// Texture size of the result panel and label textures in texels.
const RESULT_TEXTURE_SIZE: f32 = 256.0;
/// Index of the first placement row panel in [`RESULT_PANELS`].
const FIRST_ROW_PANEL: usize = 2;
/// Texel row of the first placement row panel art.
///
/// The executable's records step 33 texel rows (V `0.06`, `0.19` .. `0.71`),
/// but the art in the row panel texture steps 32 rows from row 16. Lifestream
/// uses the art rows, so the lower rows keep their top border. This differs
/// from the executable's table.
const ROW_PANEL_FIRST_TEXEL: f32 = 16.0;
/// Texel rows between two placement row panels in the row panel texture.
const ROW_PANEL_TEXEL_STEP: f32 = 32.0;
/// Index of the gift panel in [`RESULT_PANELS`].
const GIFT_PANEL: usize = 8;
/// Texel row where the gift panel's tab art starts.
///
/// The executable's record starts at row 100 (V `0.39`) and cuts the top four
/// rows of the tab. Lifestream starts at row 96 and moves the quad up by the
/// same four rows, so the box stays in place and the tab shows in full.
const GIFT_PANEL_TEXEL: f32 = 96.0;
/// Index of the GIFT label in [`RESULT_LABELS`].
const GIFT_LABEL: usize = 0;
/// Texel row where the GIFT label art starts.
///
/// The executable's record starts at row 128 (V `0.5`) and cuts the top two
/// outline rows of the art, which covers rows 126..144.
const GIFT_LABEL_TEXEL: f32 = 126.0;

/// Ticket screen panels that use stream `26` in classes B and A.
const OPAQUE_PANELS: [usize; 2] = [6, 7];
/// Gil after payment: right digit position.
const GIL_POSITION: Vec2 = Vec2::new(276.0, 214.0);
/// Top speed of the runner page: right digit position.
const SPEED_POSITION: Vec2 = Vec2::new(284.0, 43.0);
/// Stamina of the runner page: right digit position.
const STAMINA_POSITION: Vec2 = Vec2::new(284.0, 66.0);
/// Dash speed units per displayed top speed unit.
const SPEED_DIVISOR: i32 = 0x22;
/// Stamina units per displayed stamina unit.
const STAMINA_DIVISOR: i32 = 10;
/// Pixels between number digits.
const DIGIT_PITCH: f32 = 12.0;
/// Most digits of a number.
const MAX_DIGITS: usize = 11;
/// Texture U of digit `0` in texels; the next digits follow every 32 texels.
const LOW_DIGIT_TEXEL: u32 = 0x10;
/// Texture U of digit `7` in texels.
const HIGH_DIGIT_TEXEL: u32 = 0x78;
/// Digit texture width in texels.
const DIGIT_TEXTURE_WIDTH: f32 = 256.0;
/// Prize icon column.
const PRIZE_ICON_X: f32 = 15.0;
/// Prize icon and name row of the first prize; the next rows follow every 21 pixels.
const PRIZE_ROW: f32 = 169.0;
/// Rows between the prize lines.
const PRIZE_PITCH: f32 = 21.0;
/// Prize name position of the first prize.
const PRIZE_NAME: Vec2 = Vec2::new(37.0, 172.0);
/// Rows between the prize names.
const PRIZE_NAME_PITCH: f32 = 20.0;
/// Runner name position of the ticket screen.
const RUNNER_NAME: Vec2 = Vec2::new(240.0, 88.0);
/// Name column of the finish list.
const RESULT_NAME_X: f32 = 220.0;
/// Runner number column of the finish list.
const RESULT_NUMBER_X: f32 = 298.0;
/// Bubble positions of the first two runners on the result screen.
const WINNER_POSITIONS: [Vec2; 2] = [Vec2::new(213.0, 10.0), Vec2::new(243.0, 10.0)];

/// Holds a text line: field-encoded bytes and the top-left position in HUD pixels.
pub(crate) type TextLine = (Vec<u8>, Vec2);

/// Adds the quads and text lines of a ticket screen frame.
pub(crate) fn ticket_screen(
    draws: &mut ScreenDraws,
    texts: &mut Vec<TextLine>,
    sim: &ChocoboSim,
    tickets: &Tickets,
) {
    let highlight = !sim.setup.player_rides;
    grid(draws, tickets, highlight);
    backgrounds(draws);
    let blended_class = sim.setup.class.blends_class_streams();
    for (index, panel) in TICKET_PANELS.iter().enumerate() {
        if blended_class && OPAQUE_PANELS.contains(&index) {
            draws.textured(
                stream::CLASS_OPAQUE_PANEL,
                Vec2::new(f32::from(panel.position[0]), f32::from(panel.position[1])),
                Vec2::new(f32::from(panel.size[0]), f32::from(panel.size[1])),
                Vec2::from(panel.uv),
                Vec2::from(panel.uv_size),
                panel.depth,
                0,
            );
        } else {
            draws.sprite(panel);
        }
    }
    for (index, label) in TICKET_LABELS.iter().enumerate() {
        // The translated titles need a wider label and leave less room for the class label.
        draws.sprite(match (index, &sim.language) {
            (_, Language::En | Language::Ja) => label,
            (0, _) => &TRANSLATED_TITLE,
            (10, _) => &TRANSLATED_CLASS,
            _ => label,
        });
    }
    let page = tickets.page.min(sim.runners.len() - 1);
    if let Some(number) = PAGE_NUMBERS.get(page) {
        draws.sprite(number);
    }
    number(
        draws,
        sim.gil.wrapping_sub(tickets.price(&sim.setup.class)),
        GIL_POSITION,
    );
    let runner = &sim.runners[page];
    number(
        draws,
        (runner.dash_speed / SPEED_DIVISOR) as u32,
        SPEED_POSITION,
    );
    number(
        draws,
        (runner.stamina / STAMINA_DIVISOR) as u32,
        STAMINA_POSITION,
    );
    prizes(draws, texts, sim, tickets);
    texts.push((runner.name.to_vec(), RUNNER_NAME));
}

/// Title of the ticket screen in the translated executables.
static TRANSLATED_TITLE: HudSprite = HudSprite {
    stream: 6,
    position: [14, 14],
    size: [128, 25],
    uv: [0.0, 0.0],
    uv_size: [0.998, 0.1953],
    depth: 0.9555,
};

/// Class label of the ticket screen in the translated executables.
static TRANSLATED_CLASS: HudSprite = HudSprite {
    stream: 7,
    position: [142, 14],
    size: [40, 24],
    uv: [0.0, 0.0],
    uv_size: [0.3125, 0.1875],
    depth: 0.9555,
};

/// Adds the quads and text lines of a result screen frame.
pub(crate) fn result_screen(
    draws: &mut ScreenDraws,
    texts: &mut Vec<TextLine>,
    sim: &ChocoboSim,
    tickets: &Tickets,
) {
    grid(draws, tickets, true);
    for (place, row) in RESULT_ROWS.iter().enumerate() {
        let rank = place as i32 + 1;
        for (number, runner) in sim.runners.iter().enumerate() {
            if runner.rank != rank {
                continue;
            }
            let row = f32::from(*row);
            texts.push((runner.name.to_vec(), Vec2::new(RESULT_NAME_X, row)));
            if let Some(sprite) = RANK_NUMBERS.get(number) {
                draws.sprite_at(sprite, Vec2::new(RESULT_NUMBER_X, row), 0);
            }
        }
    }
    backgrounds(draws);
    for (index, panel) in RESULT_PANELS.iter().enumerate() {
        let mut position = Vec2::new(f32::from(panel.position[0]), f32::from(panel.position[1]));
        let mut size = Vec2::new(f32::from(panel.size[0]), f32::from(panel.size[1]));
        let mut uv = Vec2::from(panel.uv);
        let mut uv_size = Vec2::from(panel.uv_size);
        let row = index.wrapping_sub(FIRST_ROW_PANEL);
        if row < RESULT_ROWS.len() {
            uv.y =
                (ROW_PANEL_FIRST_TEXEL + ROW_PANEL_TEXEL_STEP * row as f32) / RESULT_TEXTURE_SIZE;
        } else if index == GIFT_PANEL {
            // The panel maps one texel to one HUD pixel, so the extra texel
            // rows extend the quad upwards by the same count.
            let extra = (panel.uv[1] * RESULT_TEXTURE_SIZE - GIFT_PANEL_TEXEL).max(0.0);
            uv.y = GIFT_PANEL_TEXEL / RESULT_TEXTURE_SIZE;
            uv_size.y += extra / RESULT_TEXTURE_SIZE;
            position.y -= extra;
            size.y += extra;
        }
        draws.textured(panel.stream, position, size, uv, uv_size, panel.depth, 0);
    }
    for (index, label) in RESULT_LABELS.iter().enumerate() {
        if index == GIFT_LABEL {
            let position = Vec2::new(f32::from(label.position[0]), f32::from(label.position[1]));
            let size = Vec2::new(f32::from(label.size[0]), f32::from(label.size[1]));
            let uv = Vec2::new(label.uv[0], GIFT_LABEL_TEXEL / RESULT_TEXTURE_SIZE);
            draws.textured(
                label.stream,
                position,
                size,
                uv,
                Vec2::from(label.uv_size),
                label.depth,
                0,
            );
        } else {
            draws.sprite(label);
        }
    }
    for (runner, position) in [tickets.first_pair, tickets.second_pair]
        .into_iter()
        .zip(WINNER_POSITIONS)
    {
        if let Some(bubble) = WINNER_BUBBLES.get(runner) {
            draws.sprite_at(bubble, position, 0);
        }
    }
    prizes(draws, texts, sim, tickets);
}

/// Adds the background tiles.
fn backgrounds(draws: &mut ScreenDraws) {
    for tile in &BACKGROUNDS {
        draws.textured(
            tile.stream,
            Vec2::new(f32::from(tile.position[0]), f32::from(tile.position[1])),
            Vec2::new(f32::from(tile.size[0]), f32::from(tile.size[1])),
            Vec2::ZERO,
            BACKGROUND_UV_SIZE,
            tile.depth,
            0,
        );
    }
}

/// Adds the prize icons and names of the three prize tiers.
fn prizes(draws: &mut ScreenDraws, texts: &mut Vec<TextLine>, sim: &ChocoboSim, tickets: &Tickets) {
    for (tier, icon) in PRIZE_ICONS.iter().enumerate() {
        let row = PRIZE_ROW + tier as f32 * PRIZE_PITCH;
        draws.sprite_at(icon, Vec2::new(PRIZE_ICON_X, row), 0);
        let slot = tickets.prizes.get(tier).copied().unwrap_or(0);
        if let Some(name) = sim.text.prize_names.get(usize::from(slot)) {
            texts.push((
                name.to_vec(),
                PRIZE_NAME + Vec2::new(0.0, tier as f32 * PRIZE_NAME_PITCH),
            ));
        }
    }
}

/// Adds a number with its last digit at `position` and the other digits
/// to the left; `0` shows a single digit.
fn number(draws: &mut ScreenDraws, value: u32, position: Vec2) {
    if value == 0 {
        draws.sprite_at(&DIGITS[0], position, 0);
        return;
    }
    let mut value = value;
    for index in 0..MAX_DIGITS {
        if value == 0 {
            break;
        }
        let digit = value % 10;
        let (sprite, texel) = if digit < 7 {
            (&DIGITS[0], LOW_DIGIT_TEXEL + digit * 32)
        } else {
            (&DIGITS[1], HIGH_DIGIT_TEXEL + (digit - 7) * 32)
        };
        draws.textured(
            sprite.stream,
            position - Vec2::new(index as f32 * DIGIT_PITCH, 0.0),
            Vec2::new(f32::from(sprite.size[0]), f32::from(sprite.size[1])),
            Vec2::new(texel as f32 / DIGIT_TEXTURE_WIDTH, sprite.uv[1]),
            Vec2::from(sprite.uv_size),
            sprite.depth,
            0,
        );
        value /= 10;
    }
}

/// Adds the cards, the pair labels and the revealed prize tiers.
///
/// With `highlight` set, the cursor card blinks.
fn grid(draws: &mut ScreenDraws, tickets: &Tickets, highlight: bool) {
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let cell = &tickets.cells[row][column];
            let flip = cell.width;
            let center = column as i32 * CARD_PITCH + CARD_CENTER;
            let left = (center - flip) as f32;
            let right = (center + flip) as f32;
            let base = row as i32 * CARD_PITCH;
            // The card edge that turns toward the viewer grows by a quarter
            // of the flip offset at each end; the other edge shrinks.
            let quarter = flip / 4;
            let near = [base + 37 + quarter, base + 79 - quarter];
            let far = [base + 45 - quarter, base + 71 + quarter];
            let (left_edge, right_edge) = if cell.face { (near, far) } else { (far, near) };
            let corners = [
                Vec2::new(left, left_edge[0] as f32),
                Vec2::new(right, right_edge[0] as f32),
                Vec2::new(left, left_edge[1] as f32),
                Vec2::new(right, right_edge[1] as f32),
            ];
            let mut tint = CARD_COLOR;
            if highlight && row == tickets.row && column == tickets.column {
                tint = CURSOR_COLORS[usize::from(tickets.blink_frame & 8 != 0)];
            }
            // Card quads double their vertex color: `0x80` is untinted.
            let tint = (u16::from(tint) * 2).min(0xff) as u8;
            draws.quads.push(ScreenQuad {
                stream: if cell.face { CARD_FACE } else { CARD_BACK },
                corners,
                uv: Vec2::ZERO,
                uv_size: CARD_UV_SIZE,
                color: [tint, tint, tint, 0x80],
                depth: CARD_DEPTH,
                palette: 0,
            });
            draws.quads.push(ScreenQuad {
                stream: PAIR_LABELS,
                corners,
                uv: Vec2::new(
                    (column as i32 * CARD_PITCH) as f32,
                    row as f32 * CARD_PITCH as f32 + LABEL_TEXEL_ROW,
                ) / LABEL_TEXTURE,
                uv_size: LABEL_UV_SIZE,
                color: [0xff, 0xff, 0xff, 0x80],
                depth: LABEL_DEPTH,
                palette: 0,
            });
            if cell.revealed {
                draws.quads.push(ScreenQuad {
                    stream: TIERS,
                    corners,
                    uv: Vec2::new(0.0, TIER_V[usize::from(cell.tier.min(2))]),
                    uv_size: TIER_UV_SIZE,
                    color: [0xff, 0xff, 0xff, 0x80],
                    depth: TIER_DEPTH,
                    palette: 0,
                });
            }
        }
    }
}
