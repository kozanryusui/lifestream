//! Builds the HUD draws of a tick: sprites, digit rows, the banner, the side
//! gauges, the shop screen, damage numbers, rectangles and the selection
//! markers.
//!
//! The HUD keeps a copy of the sprite table: the draws change positions,
//! texel origins, sizes and palettes of the records, and later draws read
//! the changed values. A draw with an anchor adds the anchor position to
//! the stored position on every draw.
//!
//! # Coordinate space
//!
//! Sprite positions use map pixels; [`SpriteDraw::screen`] holds the
//! position minus the scroll in pixels of the 320 by 220 game view.
//! [`ScreenAnchor`] names the part of a wider view a draw stays with: the
//! side gauge keeps to the left edge, the speed lamps to the right edge, and
//! the banners, prompts and the shop screen to the center.

use super::{unit::Spawn, CondorSim, DigitRow, MapFade, Setup, UiMode};
use crate::{
    data::MARKER_HEIGHTS,
    tables::{SpriteAnchor, SpriteRecord},
};

use lifestream_formats::minigame::condor::UnitKind;
use rand::rngs::SmallRng;
use std::mem;

/// Rows that Lifestream moves the start prompt choices and cursor down.
///
/// The original draws "Yes" at `0x4b` and "No" at `0x59`; the letter art fills
/// the top of its 16-row cells, so "Yes" touches the window's top border and
/// seven empty rows remain under "No". Four rows center the choices in the
/// window. This differs from the original.
pub(super) const START_PROMPT_SHIFT: i16 = 4;

/// Digit glyph `0`; digits `0..=9` follow.
const SMALL_DIGITS: usize = 0x3b;
/// Glyph code offset of non-digit glyphs.
const GLYPHS: usize = 0x1b;
/// First message line sprite.
const MESSAGES: usize = 0x4b;
/// First unit name sprite.
const NAMES: usize = 0x5f;
/// First unit description sprite.
const DESCRIPTIONS: usize = 0x82;
/// First name digit sprite.
const NAME_DIGITS: usize = 0x91;
/// Slot of the cursor marker model.
pub(crate) const CURSOR_MARKER: usize = 0x45;
/// Slot of the throw range marker model.
pub(crate) const RANGE_MARKER: usize = 0x44;
/// Slot of the facing marker model.
pub(crate) const FACING_MARKER: usize = 0x43;
/// Map X that moves a hidden marker out of the view.
const HIDDEN_X: i16 = 0x400;

/// Names the sheets of an explosion frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExplosionSheet {
    /// Opaque texels.
    Opaque,
    /// Half source, half destination.
    Average,
    /// A quarter of the source added to the destination.
    Quarter,
}

/// Holds the draw of an explosion frame.
#[derive(Debug, Clone)]
pub(crate) struct ExplosionDraw {
    /// Texel origin in `eft00.tex`.
    pub uv: [u16; 2],
    /// Y offset from the walk position to the sprite top: `0x200` for blasts,
    /// `0x1fa` for frost.
    pub offset: i16,
    /// Sheet style.
    pub sheet: ExplosionSheet,
    /// Whether the vertices take the grey `0x20` instead of white.
    pub grey: bool,
}

/// Holds a sprite record and its changed values.
#[derive(Debug, Clone)]
pub(crate) struct SpriteState {
    /// Registered record; `None` for ids the module does not register.
    pub record: Option<SpriteRecord>,
    /// Stored position in map pixels.
    pub position: [i16; 2],
    /// Size in pixels.
    pub size: [u16; 2],
    /// Texel origin.
    pub uv: [u16; 2],
    /// Palette row.
    pub palette: u8,
}

/// Names the screen part a HUD draw stays with when the view is wider
/// than the 320 pixel game view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ScreenAnchor {
    /// The game view: the draw moves with the map.
    #[default]
    Game,
    /// The left view edge.
    Left,
    /// The right view edge.
    Right,
    /// The view center.
    Center,
}

/// Holds a sprite draw.
#[derive(Debug, Clone)]
pub(crate) struct SpriteDraw {
    /// Sprite id.
    pub id: usize,
    /// Position minus the scroll in pixels.
    pub screen: [i16; 2],
    /// Size in pixels.
    pub size: [u16; 2],
    /// Texel origin.
    pub uv: [u16; 2],
    /// Palette row.
    pub palette: u8,
    /// Whether the vertices take green instead of white.
    pub green: bool,
    /// Screen part that the draw stays with.
    pub anchor: ScreenAnchor,
}

/// Names the untextured rectangles of the HUD.
#[derive(Debug, Clone)]
pub(crate) enum RectDraw {
    /// Red line at the deploy limit with the flash intensity as red.
    DeployLine {
        /// View Y of the line without the frame border.
        y: i16,
        /// Red intensity.
        red: u8,
    },
    /// Translucent black frame behind the group select.
    GroupFrame {
        /// View position without the frame border.
        position: [i16; 2],
        size: [i16; 2],
    },
}

/// Holds the sprite table and the draws of the tick.
#[derive(Debug, Clone)]
pub(crate) struct Hud {
    /// Sprite records by id.
    pub sprites: Vec<SpriteState>,
    /// Sprite draws in order.
    pub draws: Vec<SpriteDraw>,
    /// Rectangles of the tick.
    pub rects: Vec<RectDraw>,
    /// Screen anchor of the following draws.
    pub anchor: ScreenAnchor,
}

impl Hud {
    /// Builds the HUD from the registered sprite records.
    pub(crate) fn new(records: &[Option<SpriteRecord>]) -> Self {
        Self {
            sprites: records
                .iter()
                .map(|record| SpriteState {
                    record: record.clone(),
                    position: [0; 2],
                    size: record.as_ref().map_or([0; 2], |record| record.size),
                    uv: record.as_ref().map_or([0; 2], |record| record.uv),
                    palette: record.as_ref().map_or(0, |record| record.palette),
                })
                .collect(),
            draws: Vec::new(),
            rects: Vec::new(),
            anchor: ScreenAnchor::Game,
        }
    }

    /// Sets the stored position of a sprite.
    pub(crate) fn set_position(&mut self, id: usize, position: [i16; 2]) {
        if let Some(sprite) = self.sprites.get_mut(id) {
            sprite.position = position;
        }
    }

    /// Sets the stored Y of a sprite.
    pub(crate) fn set_y(&mut self, id: usize, y: i16) {
        if let Some(sprite) = self.sprites.get_mut(id) {
            sprite.position[1] = y;
        }
    }

    /// Sets the texel origin of a sprite.
    pub(crate) fn set_uv(&mut self, id: usize, uv: [u16; 2]) {
        if let Some(sprite) = self.sprites.get_mut(id) {
            sprite.uv = uv;
        }
    }

    /// Sets the palette row of a sprite.
    pub(crate) fn set_palette(&mut self, id: usize, palette: u8) {
        if let Some(sprite) = self.sprites.get_mut(id) {
            sprite.palette = palette;
        }
    }

    /// Sets the size of a sprite.
    fn set_size(&mut self, id: usize, size: [u16; 2]) {
        if let Some(sprite) = self.sprites.get_mut(id) {
            sprite.size = size;
        }
    }

    /// Returns the width of a sprite.
    fn width(&self, id: usize) -> i16 {
        self.sprites
            .get(id)
            .map_or(0, |sprite| sprite.size[0] as i16)
    }

    /// Returns the palette row of a sprite.
    fn palette(&self, id: usize) -> u8 {
        self.sprites.get(id).map_or(0, |sprite| sprite.palette)
    }
}

/// Returns the glyphs of a value over the place values: leading zeros give
/// the blank glyph `0xff`, except the ones place of a zero value.
pub(crate) fn digit_glyphs(value: u32, places: &[u32]) -> Vec<u8> {
    let mut rest = value;
    let mut emitted = false;
    places
        .iter()
        .map(|place| {
            let quotient = rest / place;
            if rest == 0 {
                if !emitted && *place != 1 {
                    0xff
                } else {
                    0
                }
            } else if quotient == 0 {
                if emitted {
                    0
                } else {
                    0xff
                }
            } else {
                emitted = true;
                rest -= quotient * place;
                quotient as u8
            }
        })
        .collect()
}

impl CondorSim {
    /// Draws a sprite: a position other than `None` replaces the stored
    /// position; an anchored sprite adds its anchor to the stored position.
    fn draw_sprite(&mut self, id: usize, position: Option<[i16; 2]>, green: bool) {
        let anchor = match self
            .hud
            .sprites
            .get(id)
            .and_then(|sprite| sprite.record.as_ref())
            .map(|record| record.anchor)
        {
            Some(SpriteAnchor::Cursor) => Some(self.cursor),
            Some(SpriteAnchor::Panel) => Some(self.panel),
            Some(SpriteAnchor::Target) => Some(self.target),
            _ => None,
        };
        let scroll = self.scroll;
        let Some(sprite) = self.hud.sprites.get_mut(id) else {
            return;
        };
        if sprite.record.is_none() {
            return;
        }
        if let Some(position) = position {
            sprite.position = position;
        }
        if let Some(anchor) = anchor {
            sprite.position[0] = sprite.position[0].wrapping_add(anchor[0]);
            sprite.position[1] = sprite.position[1].wrapping_add(anchor[1]);
        }
        self.hud.draws.push(SpriteDraw {
            id,
            screen: [
                sprite.position[0].wrapping_sub(scroll[0]),
                sprite.position[1].wrapping_sub(scroll[1]),
            ],
            size: sprite.size,
            uv: sprite.uv,
            palette: sprite.palette,
            green,
            anchor: self.hud.anchor,
        });
    }

    /// Draws a sprite at its stored position without its anchor.
    fn draw_plain(&mut self, id: usize) {
        let position = self
            .hud
            .sprites
            .get(id)
            .map_or([0; 2], |sprite| sprite.position);
        self.draw_sprite_anchored(id, position, [0, 0]);
    }

    /// Draws a sprite at a position relative to the scroll.
    fn draw_at(&mut self, id: usize, offset: [i16; 2]) {
        let position = [self.scroll[0] + offset[0], self.scroll[1] + offset[1]];
        self.draw_sprite(id, Some(position), false);
    }

    /// Builds the HUD draws of the tick and advances the HUD state.
    pub(crate) fn draw_hud(&mut self) {
        self.hud.rects.clear();
        self.draw_deploy_line();
        self.hide_markers();
        self.panel = [self.scroll[0] + 0xc6, self.scroll[1] - 0xe];
        if self.warning_blink > 0xf {
            self.warning_blink = -1;
        }
        self.warning_blink += 1;
        if self.cursor_shake != 0 {
            self.cursor_shake -= 1;
            self.draw_sprite(10, None, false);
        }
        match self.mode {
            UiMode::Intro if self.setup != Setup::Preparation => self.draw_banner(self.banner),
            UiMode::Defeat => {
                if self.banner == 0x40 {
                    self.draw_arrows(0x4f);
                }
                self.draw_banner(self.banner);
            }
            UiMode::Victory => self.draw_banner(self.banner),
            // The other modes draw their own windows below, or nothing here.
            UiMode::Intro
            | UiMode::Field
            | UiMode::ScrollToEvent
            | UiMode::ScrollToCursor
            | UiMode::MeleeAttack
            | UiMode::MeleeCounter
            | UiMode::Shop
            | UiMode::Facing
            | UiMode::Pause
            | UiMode::StartPrompt
            | UiMode::Help
            | UiMode::Group
            | UiMode::Turn
            | UiMode::Banner => {}
        }
        if self.mode == UiMode::Pause {
            if self.blink & 0x20 != 0 {
                let previous = self.anchor_draws(ScreenAnchor::Center);
                self.draw_at(0x2c, [0x88, 0x68]);
                self.hud.anchor = previous;
            }
        } else {
            self.hud.set_uv(1, [0x20, 0x30]);
            self.draw_level_hud();
        }
        self.draw_side_hud();
        self.draw_damage_numbers();
        if self.mode == UiMode::Group {
            self.hud.rects.push(RectDraw::GroupFrame {
                position: [
                    self.group_frame.0[0] - self.scroll[0] - 0x14,
                    self.group_frame.0[1] - self.scroll[1],
                ],
                size: [self.group_frame.1[0] + 0x1e, self.group_frame.1[1] + 0xf],
            });
        }
        self.update_explosions();
    }

    /// Draws the cursor, the panels and the markers of the command level.
    fn draw_level_hud(&mut self) {
        match self.level {
            1 => {
                if self.end_state.is_some()
                    || self.mode == UiMode::StartPrompt
                    || self.mode == UiMode::Help
                {
                    return;
                }
                if self.selected == -1 {
                    if self.mode == UiMode::MeleeAttack || self.mode == UiMode::MeleeCounter {
                        self.place_markers();
                    } else {
                        if !self.placeable {
                            self.draw_sprite_anchored(5, [-4, -0x20], self.cursor);
                        }
                        self.draw_sprite(1, Some([-4, -0x20]), false);
                    }
                } else if !self
                    .selected_unit()
                    .is_some_and(|unit| unit.active() && unit.death == 0)
                {
                    self.selected = -1;
                } else if self.event == 0 {
                    self.side = u8::from(self.selected > 0x13);
                    self.draw_unit_panel(-0x28, 0x10);
                    self.place_markers();
                }
            }
            2 => {
                if self.end_state.is_none() {
                    self.side = u8::from(self.selected > 0x13);
                    self.place_markers();
                    self.draw_command_menu();
                }
            }
            3 => {
                if self.mode == UiMode::Group {
                    if self.selected != -1 {
                        self.side = u8::from(self.selected > 0x13);
                        self.draw_unit_panel(-0x28, 0x10);
                        self.place_markers();
                    }
                } else {
                    if !self.placeable {
                        self.draw_sprite_anchored(5, [-4, -0x20], self.target);
                    }
                    self.hud.set_uv(9, [0x90, self.target_icon.texel_row()]);
                    self.draw_sprite(9, Some([0xe, -0x20]), false);
                    self.draw_sprite(0x2e, Some([-4, -0x20]), false);
                }
            }
            _ => {}
        }
    }

    /// Draws sprite 5 (the invalid marker) relative to a cursor; the module
    /// points its anchor at the cursor of the command level.
    fn draw_sprite_anchored(&mut self, id: usize, offset: [i16; 2], anchor: [i16; 2]) {
        let scroll = self.scroll;
        let Some(sprite) = self.hud.sprites.get_mut(id) else {
            return;
        };
        sprite.position = [offset[0] + anchor[0], offset[1] + anchor[1]];
        self.hud.draws.push(SpriteDraw {
            id,
            screen: [
                sprite.position[0] - scroll[0],
                sprite.position[1] - scroll[1],
            ],
            size: sprite.size,
            uv: sprite.uv,
            palette: sprite.palette,
            green: false,
            anchor: self.hud.anchor,
        });
    }

    /// Draws the panel of the selected unit: name, HP, status lamps and the
    /// frame in the palette of its side.
    fn draw_unit_panel(&mut self, x: i16, y: i16) {
        let requests = self.selected_unit().map_or(0, |unit| unit.requests);
        let lamps = 0xffffu16.wrapping_sub(u16::from(requests));
        let anchor = self.panel;
        self.draw_info_name(x + anchor[0], y + 2 + anchor[1]);
        self.draw_row(x + 10 + anchor[0], y + 0x15 + anchor[1], 2);
        self.hud.set_palette(0x16, (lamps & 1) as u8);
        self.draw_sprite(0x16, Some([x, y + 0x20]), false);
        let lamps = lamps >> 1;
        self.hud.set_palette(0x17, (lamps & 1) as u8);
        self.draw_sprite(0x17, Some([x + 0x10, y + 0x20]), false);
        self.hud.set_palette(0x18, ((lamps >> 1) & 1) as u8);
        self.draw_sprite(0x18, Some([x + 0x20, y + 0x20]), false);
        self.hud.set_palette(4, self.side + 2);
        self.draw_sprite(4, Some([x, y]), false);
    }

    /// Draws the command menu of the selected unit next to its panel.
    fn draw_command_menu(&mut self) {
        if self.menu_rows == 0 {
            self.draw_unit_panel(-0x28, 0x10);
            return;
        }
        self.draw_sprite(6, Some([-8 + 0x38, self.menu_y + 0x10]), false);
        self.draw_unit_panel(-0x28, 0x10);
        let palette = self.side + 2;
        let rows = [(0xb, 0xe, 0x10), (0xc, 0xf, 0x20), (0xd, 0x10, 0x30)];
        for (row, (word, frame, y)) in rows.into_iter().enumerate() {
            if row >= usize::from(self.menu_rows) {
                break;
            }
            let command = self.menu.get(row).copied().unwrap_or(0);
            self.hud.set_uv(word, [0xc0, u16::from(command) << 4]);
            self.draw_sprite(word, Some([0x40, y]), false);
            self.hud.set_palette(frame, palette);
            self.draw_sprite(frame, Some([0x38, y]), false);
        }
    }

    /// Draws the message banner at a Y offset: the message line over the
    /// banner frame.
    fn draw_banner(&mut self, offset: i16) {
        let previous = self.anchor_draws(ScreenAnchor::Center);
        self.banner_rest = offset;
        let [x, y] = self.scroll;
        self.hud.set_position(0x11, [x + 0x20, y - 8 + self.banner]);
        self.hud.set_position(0x12, [x + 0x20, y + 6 + self.banner]);
        self.hud.set_size(0x12, [0x100, 0x10]);
        self.hud.set_size(0x11, [0x100, 0x20]);
        if self.banner_message > -1 {
            self.hud.set_uv(0x11, [0, 0x88]);
            let id = MESSAGES + self.banner_message as usize;
            self.draw_sprite(id, Some([x + 0x20, y + 6 + self.banner]), false);
            self.draw_sprite(0x11, None, false);
        }
        self.hud.anchor = previous;
    }

    /// Draws the two blinking arrows at a Y offset.
    fn draw_arrows(&mut self, y: i16) {
        let previous = self.anchor_draws(ScreenAnchor::Center);
        let blink = (self.blink >> 4) & 1 == 0;
        self.hud
            .set_uv(0x15, [0xf0, if blink { 0xb8 } else { 0xa8 }]);
        self.hud
            .set_uv(0x33, [0xe0, if blink { 0xa8 } else { 0xb8 }]);
        self.draw_at(0x15, [0x88, y]);
        self.draw_at(0x33, [0x98, y]);
        self.hud.anchor = previous;
    }

    /// Sets the screen anchor of the following draws; returns the anchor
    /// before.
    fn anchor_draws(&mut self, anchor: ScreenAnchor) -> ScreenAnchor {
        mem::replace(&mut self.hud.anchor, anchor)
    }

    /// Draws a digit row: digits from the first significant one, other
    /// glyphs where they stand.
    fn draw_row(&mut self, x: i16, y: i16, row: usize) {
        let Some(DigitRow { glyphs, active }) = self.rows.get(row).cloned() else {
            return;
        };
        if !active {
            return;
        }
        let mut drawn = false;
        let last = glyphs.len().saturating_sub(1);
        for (index, glyph) in glyphs.into_iter().enumerate() {
            if glyph == 0 && index != last && !drawn {
                continue;
            }
            let position = Some([x + index as i16 * 8, y]);
            if glyph < 0x10 {
                self.draw_sprite(SMALL_DIGITS + usize::from(glyph), position, false);
                drawn = true;
            } else {
                self.draw_sprite(usize::from(glyph) + GLYPHS, position, false);
            }
        }
    }

    /// Draws the unit name and serial number of the info box.
    fn draw_info_name(&mut self, x: i16, y: i16) {
        let Some((kind, digits)) = self.info else {
            return;
        };
        let name = NAMES + kind;
        self.draw_sprite(name, Some([x + 8, y + 4]), false);
        let tens = NAME_DIGITS + digits[0];
        let after_name = x + 8 + self.hud.width(name);
        self.draw_sprite(tens, Some([after_name, y + 4]), false);
        let ones = NAME_DIGITS + digits[1];
        self.draw_sprite(
            ones,
            Some([after_name + self.hud.width(tens), y + 4]),
            false,
        );
    }

    /// Draws the unit counts: tens without a leading zero, then ones.
    fn draw_unit_counts(&mut self, players: [i16; 2], enemies: [i16; 2]) {
        for (counts, [x, y]) in [(self.counts[0], players), (self.counts[1], enemies)] {
            if counts[0] != 0 {
                self.draw_sprite(SMALL_DIGITS + counts[0], Some([x, y]), false);
            }
            self.draw_sprite(SMALL_DIGITS + counts[1], Some([x + 8, y]), false);
        }
    }

    /// Draws the side gauges, the speed lamps, the event banner and the shop
    /// or preparation screens.
    fn draw_side_hud(&mut self) {
        let [x, y] = self.scroll;
        if self.setup != Setup::Preparation && self.mode != UiMode::Help {
            let previous = self.anchor_draws(ScreenAnchor::Left);
            if self.danger > 0x57 && self.end_state.is_none() && self.warning_blink & 8 != 0 {
                if self.warning_blink & 7 == 0 {
                    self.play_sound(0xde, 1);
                }
                self.draw_at(0x1e, [0xc, 0x53]);
            }
            self.draw_at(0x1b, [0xc, 0x50]);
            self.draw_at(0x1c, [0x10, 0x42]);
            self.draw_at(0x1d, [0x10, 0xb5]);
            self.draw_unit_counts([x + 0x10, y + 0x42], [x + 0x10, y + 0xbd]);
            for id in 0x1f..=0x24 {
                if let Some(sprite) = self.hud.sprites.get_mut(id) {
                    sprite.position[0] = x + 0xc;
                }
            }
            let mut level = self.danger;
            if level < 0x10 {
                if level > 1 {
                    self.hud.set_uv(0x1f, [0x10, 0x2f]);
                    self.draw_bar(0x1f, 0xb2);
                }
                self.hud.set_uv(0x24, [0x10, level as u16]);
                self.draw_bar(0x24, 0xa3);
            } else {
                self.hud.set_uv(0x1f, [0x10, 0x20]);
                self.draw_bar(0x1f, 0xa3);
                self.hud.set_uv(0x24, [0x10, 0x10]);
                self.draw_bar(0x24, 0xb3 - level);
            }
            for id in 0x20..=0x22 {
                level -= 0x10;
                if level > 0xf {
                    self.draw_bar(id, 0xb3 - level);
                }
            }
            if level - 0x10 > 0xf {
                self.draw_bar(0x23, 0xb3 - (level - 0x10));
            }
            self.hud.anchor = ScreenAnchor::Right;
            for (id, threshold) in [(0x35, 2), (0x36, 3), (0x37, 4)] {
                self.hud
                    .set_palette(id, if self.speed < threshold { 2 } else { 0 });
            }
            for (id, offset) in [
                (0x38, [0x110, 0x88]),
                (0x34, [0x118, 0xb0]),
                (0x35, [0x118, 0xa8]),
                (0x36, [0x118, 0xa0]),
                (0x37, [0x118, 0x98]),
                (0x39, [0x110, 0xb8]),
            ] {
                self.draw_at(id, offset);
            }
            self.hud.anchor = previous;
        }
        if self.event != 0 {
            self.advance_event_banner();
        }
        if self.mode == UiMode::Shop {
            self.draw_shop_screen();
        } else if self.setup == Setup::Preparation {
            if self.mode == UiMode::StartPrompt {
                let previous = self.anchor_draws(ScreenAnchor::Center);
                self.draw_plain(6);
                self.draw_at(0x31, [0x1c, 0x40]);
                self.draw_at(0x2a, [0x40, 0x4b + START_PROMPT_SHIFT]);
                self.draw_at(0x2b, [0x40, 0x59 + START_PROMPT_SHIFT]);
                self.hud.anchor = previous;
                self.draw_banner(0x30);
                self.banner = self.banner_rest;
            } else {
                if self.fade.brightness > 8 {
                    self.draw_arrows(0xc0);
                }
                if self.fade.brightness < 9 {
                    self.banner_rest = 0xb0;
                } else {
                    self.draw_banner(0xb0);
                }
                self.banner = self.banner_rest;
            }
        }
    }

    /// Draws a danger gauge segment at a Y offset.
    fn draw_bar(&mut self, id: usize, y: i16) {
        let x = self
            .hud
            .sprites
            .get(id)
            .map_or(0, |sprite| sprite.position[0]);
        self.draw_sprite(id, Some([x, self.scroll[1] + y]), false);
    }

    /// Advances the event message and draws its banner.
    fn advance_event_banner(&mut self) {
        let [x, y] = self.scroll;
        if !self.busy {
            self.busy = true;
            self.fade_to(MapFade::Dim);
        }
        if self.mode != UiMode::Banner {
            self.draw_arrows(0x3f);
        }
        let previous = self.anchor_draws(ScreenAnchor::Center);
        self.hud
            .set_position(0x13, [x + 0x20, y - 0x18 + self.banner]);
        self.draw_info_name(x + 0x20, y - 0x15 + self.banner);
        self.draw_sprite(0x13, None, false);
        self.hud.anchor = previous;
        self.draw_banner(0x30);
        self.advance_event();
    }

    /// Draws the shop screen: gil, price, the frame, the stats and the
    /// description of the type.
    fn draw_shop_screen(&mut self) {
        let previous = self.anchor_draws(ScreenAnchor::Center);
        let [x, y] = self.scroll;
        self.draw_row(x + 0x88, y + 0x15, 0);
        self.draw_row(x + 0x88, y + 0x21, 1);
        self.hud.set_position(0x11, [x + 0x68, y + 0x10]);
        self.hud.set_size(0x11, [0x70, 0x20]);
        self.hud.set_uv(0x11, [0, 200]);
        self.draw_sprite(0x11, None, false);
        self.draw_info_name(x + 0x40, y + 0x8d);
        self.draw_row(x - self.row_offsets[0] + 0x84, y + 0x9f, 2);
        self.draw_row(x - self.row_offsets[1] + 0x88, y + 0xac, 3);
        self.draw_row(x + 0x84, y + 0xb9, 4);
        if let Some(kind) = &self.stats_type {
            self.draw_sprite(
                DESCRIPTIONS + kind.index(),
                Some([x + 0xa6, y + 0xaa]),
                false,
            );
        }
        self.draw_at(0x25, [0x40, 0x88]);
        self.draw_at(0x26, [0x40, 0xa8]);
        self.draw_at(0x2f, [0xa0, 0x88]);
        let mut frame = (self.blink >> 3) & 3;
        if frame == 3 {
            frame = 1;
        }
        self.hud.set_uv(0x3a, [0x60, frame * 0x20 + 0x10]);
        self.draw_at(0x3a, [0x90, 100]);
        self.hud.anchor = previous;
    }

    /// Draws the damage and repair numbers rising above their units.
    fn draw_damage_numbers(&mut self) {
        for index in 0..self.popups.len() {
            let Some(popup) = self.popups.get_mut(index) else {
                continue;
            };
            if popup.age == 0 {
                continue;
            }
            popup.age = popup.age.wrapping_add(1);
            let age = popup.age & 0x7fff;
            let repair = popup.age & 0x8000 != 0;
            let (position, digits) = (popup.position, popup.digits);
            if age >= 0x24 {
                popup.age = 0;
                continue;
            }
            // The palette change addresses the digit sprite of the number's
            // index, so a later number with that digit shares its color.
            if age == 2 {
                self.hud
                    .set_palette(SMALL_DIGITS + index, if repair { 4 } else { 0 });
            }
            let rise = (age as i16) >> 1;
            let y = position[1] - rise;
            if digits[0] != 0 {
                let id = SMALL_DIGITS + digits[0];
                let green = self.hud.palette(SMALL_DIGITS + index) != 0;
                self.draw_sprite(id, Some([position[0], y]), green);
            }
            let id = SMALL_DIGITS + digits[1];
            let green = self.hud.palette(SMALL_DIGITS + index) != 0;
            self.draw_sprite(id, Some([position[0] + 8, y]), green);
        }
    }

    /// Draws the deploy limit line while the deploy flash lasts.
    fn draw_deploy_line(&mut self) {
        if self.deploy_flash == 0 {
            return;
        }
        self.deploy_flash -= 2;
        let limit = if self.setup == Setup::Preparation {
            0x2a0
        } else {
            self.deploy_limit as i16
        };
        let y = limit - self.scroll[1];
        if y > 0 && y < 0xf0 {
            self.hud.rects.push(RectDraw::DeployLine {
                y,
                red: self.deploy_flash as u8,
            });
        }
    }

    /// Fills the HP row from the selected unit and refreshes its info box.
    pub(crate) fn update_hp_panel(&mut self) {
        let Some(unit) = self.selected_unit() else {
            return;
        };
        let (hp, max_hp, kind) = (unit.hp, unit.max_hp, unit.kind);
        let mut glyphs = vec![0, 0, 0];
        glyphs.extend(digit_glyphs(u32::from(hp), &[100, 10, 1]));
        glyphs.push(0xc);
        glyphs.extend(digit_glyphs(u32::from(max_hp), &[100, 10, 1]));
        if let Some(row) = self.rows.get_mut(2) {
            *row = DigitRow {
                glyphs,
                active: true,
            };
        }
        self.set_info_unit(Some(&kind), self.selected);
    }

    /// Sets the info box to a unit type and the serial of a slot: the next
    /// serial of the type in the shop, `11 11` without a slot.
    pub(crate) fn set_info_unit(&mut self, kind: Option<&UnitKind>, slot: i16) {
        let Some(kind) = kind.map(UnitKind::index) else {
            return;
        };
        let digits = if slot == -1 {
            [0xb, 0xb]
        } else {
            let serial = if self.mode == UiMode::Shop {
                self.serials.get(kind).copied().unwrap_or(0)
            } else {
                usize::try_from(slot)
                    .ok()
                    .and_then(|slot| self.units.get(slot))
                    .map_or(0, |unit| unit.serial)
            };
            let glyphs = digit_glyphs(u32::from(serial), &[10, 1]);
            let tens = glyphs.first().copied().unwrap_or(0);
            let tens = if tens == 0xff { 0 } else { tens };
            [
                usize::from(tens),
                usize::from(glyphs.get(1).copied().unwrap_or(0)),
            ]
        };
        self.info = Some((kind, digits));
    }

    /// Fills the stats rows of a unit type: HP, attack and range, then the
    /// gil and price rows.
    pub(crate) fn set_stats_panel(&mut self, kind: &UnitKind) {
        self.stats_type = Some(*kind);
        let Some(record) = self.tables.unit_types.get(kind.index()).cloned() else {
            return;
        };
        self.rows[2] = DigitRow {
            glyphs: digit_glyphs(u32::from(record.hp), &[100, 10, 1]),
            active: true,
        };
        self.row_offsets[0] = 0;
        if record.attack == 0 {
            self.rows[3] = DigitRow {
                glyphs: vec![0, 0xe],
                active: true,
            };
            self.row_offsets[1] = 0;
        } else {
            let glyphs = digit_glyphs(u32::from(record.attack), &[100, 10, 1]);
            self.row_offsets[1] = if glyphs.first() != Some(&0xff) {
                0
            } else if glyphs.get(1) != Some(&0xff) {
                4
            } else {
                8
            };
            self.rows[3] = DigitRow {
                glyphs,
                active: true,
            };
        }
        self.rows[4] = DigitRow {
            glyphs: if record.range < 2 {
                vec![0, 0, if record.range == 0 { 0xe } else { 1 }]
            } else {
                vec![1, 0xd, record.range]
            },
            active: true,
        };
        let mut gil = digit_glyphs(
            self.gil.max(0) as u32,
            &[1_000_000, 100_000, 10_000, 1000, 100, 10, 1],
        );
        gil.extend([0x8b, 0x8c, 0x8d]);
        self.rows[0] = DigitRow {
            glyphs: gil,
            active: true,
        };
        self.price = i32::from(record.price);
        let mut price = vec![0, 0, 0];
        price.extend(digit_glyphs(u32::from(record.price), &[1000, 100, 10, 1]));
        price.extend([0x8b, 0x8c, 0x8d]);
        self.rows[1] = DigitRow {
            glyphs: price,
            active: true,
        };
    }

    /// Spawns the marker models: the cursor marker and the two range
    /// markers, then hides them.
    pub(crate) fn reset_markers(&mut self, rng: &mut SmallRng) {
        self.init_unit(
            CURSOR_MARKER,
            &Spawn::at(UnitKind::CursorMarker, [0, 0]),
            false,
            rng,
        );
        self.init_unit(
            RANGE_MARKER,
            &Spawn::at(UnitKind::RangeMarker, [0, 0]),
            false,
            rng,
        );
        if let Some(unit) = self.units.get_mut(RANGE_MARKER) {
            unit.frame = 0;
        }
        self.init_unit(
            FACING_MARKER,
            &Spawn::at(UnitKind::RangeMarker, [0, 0]),
            false,
            rng,
        );
        if let Some(unit) = self.units.get_mut(FACING_MARKER) {
            unit.frame = 1;
        }
        self.hide_markers();
    }

    /// Moves the marker models out of the view.
    fn hide_markers(&mut self) {
        for slot in [CURSOR_MARKER, RANGE_MARKER, FACING_MARKER] {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.walk[0] = HIDDEN_X;
                unit.position[0] = HIDDEN_X;
                unit.rotation = [0; 3];
            }
        }
    }

    /// Places the marker models at the selected unit; facing and turning
    /// shooters show their throw range.
    fn place_markers(&mut self) {
        let Some(unit) = self.selected_unit().cloned() else {
            self.hide_markers();
            return;
        };
        let height = MARKER_HEIGHTS.get(unit.kind.index()).copied().unwrap_or(0);
        if let Some(marker) = self.units.get_mut(CURSOR_MARKER) {
            marker.position[0] = unit.position[0];
            marker.position[1] = unit.position[1];
            marker.walk[0] = unit.walk[0];
            marker.heading = unit.heading;
            marker.position[2] = unit.position[2] - 10;
            marker.walk[2] = unit.walk[2] - 10;
            marker.walk[1] = unit.walk[1] - i16::from(height);
            marker.rotation = [0; 3];
            marker.draw_heading = unit.heading;
        }
        if self.mode != UiMode::Facing && self.mode != UiMode::Turn {
            return;
        }
        let scale = i32::from(self.focal) / i32::from(self.depth_divisor);
        let slot = match unit.kind {
            UnitKind::Stoner | UnitKind::Tristoner => {
                if let Some(marker) = self.units.get_mut(RANGE_MARKER) {
                    marker.frame = 0;
                    marker.scale[2] = if unit.kind == UnitKind::Stoner {
                        scale
                    } else {
                        scale * 100 / 0x4b
                    };
                }
                RANGE_MARKER
            }
            _ => {
                if let Some(marker) = self.units.get_mut(FACING_MARKER) {
                    marker.frame = 1;
                }
                FACING_MARKER
            }
        };
        let range = i32::from(self.shop.facing_range);
        let Some(marker) = self.units.get_mut(slot) else {
            return;
        };
        marker.position = unit.position;
        marker.walk = unit.walk;
        marker.heading = unit.heading;
        marker.position[2] -= 10;
        marker.walk[2] -= 10;
        marker.rotation = [0x400, 0, 0];
        marker.draw_heading = 0;
        if slot == RANGE_MARKER {
            marker.rotation[1] = unit.heading as i16;
        } else {
            let offset = super::geometry::polar_step(unit.draw_heading, range);
            marker.walk[0] = unit.walk[0].wrapping_add(offset[0] as i16);
            marker.walk[1] = unit.walk[1]
                .wrapping_sub(0x28)
                .wrapping_add(offset[1] as i16);
            marker.scale[0] = if unit.kind == UnitKind::FireCatapult {
                scale * 2
            } else {
                scale
            };
        }
    }
}
