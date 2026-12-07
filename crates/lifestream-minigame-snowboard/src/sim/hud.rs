//! Builds the snowboard HUD: race time and speed, pause menus, result
//! panels, banners and fades.
//!
//! The phases and the course objects request panels, banners and fades
//! during a tick; [`SnowboardSim::hud_items`] turns them and the race state
//! into [`HudItem`]s for the view. Text uses the snowboard font codes:
//! `0x10..=0x19` digits, `0x1a` and `0x1b` minute and second marks, `0x1d`
//! the speed unit, `0x1e` the pause label.
//!
//! # Coordinate space
//!
//! Positions use pixels of the 640 by 480 frame, origin top left.

use super::{input, layout::SpeedLayout, sound::Sound, GhostOption, SnowboardSim};
use crate::data;

/// Holds a full-screen fade request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fade {
    /// Opaque color `0xRRGGBB`.
    Opaque(u32),
    /// White with alpha `0..=0xff`.
    White(i32),
    /// Black with alpha `0..=0xff`.
    Black(i32),
}

/// Names a banner of the Gold Saucer run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Banner {
    /// New record banner at the goal.
    NewRecord,
    /// Time attack start banner.
    TimeAttack,
    /// Speed boost banner.
    Boost,
}

/// Names a result panel and its opening counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Panel {
    /// Score rows of a practice run.
    Score(i32),
    /// Time records of a time attack.
    Records(i32),
}

/// Names a HUD texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HudTexture {
    /// Banner texture `time1.tex`.
    Time1,
    /// Translucent banner texture `time2.tex`.
    Time2,
    /// Stamp texture `estamp0.tex`.
    Stamp0,
    /// Stamp texture `estamp1.tex`.
    Stamp1,
}

/// Holds a HUD element.
#[derive(Debug, Clone)]
pub(crate) enum HudItem {
    /// Font text at a pen position with a color `0xAARRGGBB`.
    Text {
        /// Font codes.
        text: Vec<u8>,
        /// Pen X.
        x: i32,
        /// Pen Y.
        y: i32,
        color: u32,
    },
    /// Window frame with a translucent black inside.
    Window {
        /// Left, top, width and height.
        rect: [i32; 4],
    },
    /// Textured rectangle.
    Sprite {
        texture: HudTexture,
        /// Left, top, right and bottom.
        rect: [i32; 4],
        /// Texture coordinates: left, top, right and bottom.
        uv: [f32; 4],
        /// Color `0xAARRGGBB`.
        color: u32,
    },
    /// Full-screen fill with a color `0xAARRGGBB`.
    Fill(u32),
}

/// White text color.
const WHITE: u32 = 0xffff_ffff;

/// Holds the HUD requests and the menu state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hud {
    /// Fades of the tick.
    pub fades: Vec<Fade>,
    /// Banner of the tick.
    pub banner: Option<Banner>,
    /// Result panel of the tick.
    pub panel: Option<Panel>,
    /// Menu of the tick: menu index and cursor.
    pub menu: Option<(usize, i16)>,
    /// Whether the result stamp shows this tick.
    pub show_stamp: bool,
    /// Whether the run reached the goal and may save a ghost.
    pub record_saved: bool,
    /// Record list rank of the run, `5` for none.
    pub rank: usize,
    /// Result menu cursor.
    pub cursor: i16,
    /// Result stamp sprite.
    pub stamp: usize,
    /// Pause menu page.
    pub page: i16,
    /// Pause menu cursor.
    pub page_cursor: i16,
}

impl Hud {
    /// Clears the requests of a tick.
    pub(crate) fn clear(&mut self) {
        self.fades.clear();
        self.banner = None;
        self.panel = None;
        self.menu = None;
        self.show_stamp = false;
    }
}

/// Returns the blinking menu color of a frame: a gray from `0x8f` to
/// `0xff` and back over 16 frames.
pub(crate) fn blink(frame: u16) -> u32 {
    let mut level = u32::from(frame & 0xf);
    if level > 7 {
        level = 0xf - level;
    }
    let value = level * 0x10 + 0x8f;
    0xff00_0000 | value << 16 | value << 8 | value
}

/// Returns the digits of a time in milliseconds: minute tens and ones,
/// second tens and ones, then milliseconds by hundreds, tens and ones.
fn time_digits(milliseconds: u32) -> [u8; 7] {
    let minutes = milliseconds / 60000;
    let seconds = (milliseconds - minutes * 60000) / 1000;
    let rest = milliseconds - minutes * 60000 - seconds * 1000;
    [
        (minutes / 10) as u8,
        (minutes % 10) as u8,
        (seconds / 10) as u8,
        (seconds % 10) as u8,
        (rest / 100) as u8,
        (rest % 100 / 10) as u8,
        (rest % 10) as u8,
    ]
}

/// Fills a time template with the digits of a time plus `base`; the story
/// run shows two millisecond digits.
fn fill_time(template: &[u8], milliseconds: u32, base: u8, story: bool) -> Vec<u8> {
    let digits = time_digits(milliseconds);
    let mut text = template.to_vec();
    for (slot, digit) in [0usize, 1, 3, 4, 6, 7, 8].iter().zip(digits.iter()) {
        if let Some(byte) = text.get_mut(*slot) {
            *byte = digit + base;
        }
    }
    if story {
        text.truncate(8);
    }
    text
}

/// Returns a three-digit number with leading zeros as spaces.
fn number(value: u16, base: u8) -> Vec<u8> {
    let hundreds = value / 100;
    let tens = (value % 100) / 10;
    let ones = value % 10;
    let mut text = vec![b' ', b' ', b' '];
    if hundreds != 0 {
        text[0] = hundreds as u8 + base;
    }
    if hundreds != 0 || tens != 0 {
        text[1] = tens as u8 + base;
    }
    text[2] = ones as u8 + base;
    text
}

impl SnowboardSim {
    /// Runs the pause input after a race tick: the story run toggles the
    /// pause; the Gold Saucer run opens the pause menu and moves through its
    /// pages.
    pub(crate) fn pause_input(&mut self) {
        let pressed = self.pressed_bits;
        if self.run.story {
            if pressed & input::START != 0 {
                self.paused = !self.paused;
                self.sounds.push(Sound::PauseAll(self.paused));
            }
            return;
        }
        if !self.paused {
            if pressed & input::START != 0 {
                self.paused = true;
                self.hud.page = i16::from(self.time_attack);
                self.hud.page_cursor = i16::from(self.time_attack);
                self.sounds.push(Sound::PauseAll(true));
            }
            return;
        }
        if pressed & input::UP != 0 {
            self.hud.page_cursor -= 1;
        }
        if pressed & input::DOWN != 0 {
            self.hud.page_cursor += 1;
        }
        let page = usize::try_from(self.hud.page).unwrap_or(0);
        let last = self
            .text
            .menus
            .get(page)
            .map_or(0, |labels| labels.len() as i16 - 1);
        self.hud.page_cursor = self.hud.page_cursor.clamp(0, last);
        match page {
            3 => self.ghost_kind = GhostOption::from_cursor(self.hud.page_cursor),
            4 => self.checked_surface = self.hud.page_cursor != 0,
            _ => {}
        }
        self.hud.menu = Some((page, self.hud.page_cursor));
        if pressed & input::CONFIRM != 0 {
            self.confirm_pause();
        }
        if !self.paused && self.phase == super::Phase::Race {
            self.sounds.push(Sound::PauseAll(false));
        }
    }

    /// Confirms the pause menu entry.
    fn confirm_pause(&mut self) {
        let mut cursor = self.hud.page_cursor;
        match self.hud.page {
            0 | 1 => {
                if self.hud.page == 1 {
                    if cursor == 0 {
                        self.hud.page = 2;
                        self.hud.page_cursor = 0;
                        return;
                    }
                    cursor -= 1;
                }
                match cursor {
                    0 => self.paused = false,
                    1 => {
                        self.phase = super::Phase::RetryFade;
                        self.counter = 0;
                        self.sounds.push(Sound::StopMusic);
                        self.paused = false;
                    }
                    2 => {
                        self.phase = super::Phase::QuitFade;
                        self.counter = 0;
                        self.sounds.push(Sound::StopMusic);
                        self.paused = false;
                    }
                    _ => {}
                }
            }
            2 => {
                if cursor == 0 {
                    self.hud.page = 3;
                    self.hud.page_cursor = self.ghost_kind.cursor();
                } else {
                    self.hud.page = 4;
                    self.hud.page_cursor = i16::from(self.checked_surface);
                }
            }
            3 => {
                self.ghost_kind = GhostOption::from_cursor(cursor);
                self.paused = false;
            }
            _ => {
                self.checked_surface = cursor != 0;
                self.paused = false;
            }
        }
    }

    /// Returns the HUD items of the tick in draw order; they draw after the
    /// items of [`SnowboardSim::race_items`].
    pub(crate) fn hud_items(&self) -> Vec<HudItem> {
        let mut items = Vec::new();
        if let Some(banner) = &self.hud.banner {
            items.push(self.banner_item(banner));
        }
        match &self.hud.panel {
            Some(Panel::Score(counter)) => self.score_panel(*counter, &mut items),
            Some(Panel::Records(counter)) => self.records_panel(*counter, &mut items),
            None => {}
        }
        if self.hud.show_stamp {
            if let Some(sprite) = data::HUD_SPRITES.get(self.hud.stamp) {
                items.push(HudItem::Sprite {
                    texture: if sprite.stream == 0 {
                        HudTexture::Stamp0
                    } else {
                        HudTexture::Stamp1
                    },
                    rect: [
                        sprite.rect[0],
                        sprite.rect[1],
                        sprite.rect[0] + sprite.rect[2],
                        sprite.rect[1] + sprite.rect[3],
                    ],
                    uv: sprite.uv,
                    color: WHITE,
                });
            }
        }
        if let Some((menu, cursor)) = self.hud.menu {
            self.menu_items(menu, cursor, &mut items);
        }
        if self.run.story && self.paused {
            items.push(HudItem::Text {
                text: self.text.pause.to_vec(),
                x: 0x10c,
                y: 0xe5,
                color: blink(self.frame),
            });
            items.push(HudItem::Fill(0x8000_0000));
        }
        for fade in &self.hud.fades {
            items.push(HudItem::Fill(match fade {
                Fade::Opaque(color) => 0xff00_0000 | color,
                Fade::White(alpha) => ((*alpha as u32 & 0xff) << 24) | 0x00ff_ffff,
                Fade::Black(alpha) => (*alpha as u32 & 0xff) << 24,
            }));
        }
        items
    }

    /// Returns the race HUD items: the race time and the best time at the
    /// left frame edge, and the speed at the right frame edge.
    ///
    /// The view keeps the two groups at the window edges in wide windows.
    pub(crate) fn race_items(&self) -> (Vec<HudItem>, Vec<HudItem>) {
        let mut items = Vec::new();
        items.push(HudItem::Text {
            text: data::TIME_LABEL.to_vec(),
            x: 0x10,
            y: 0x30,
            color: WHITE,
        });
        let time = if self.run.story || self.course_id != 0 {
            fill_time(data::TIME_TEMPLATE, self.time_ms, 0x10, self.run.story)
        } else {
            data::TIME_PRACTICE.to_vec()
        };
        items.push(HudItem::Text {
            text: time,
            x: self.layout.time_value_x,
            y: 0x30,
            color: WHITE,
        });
        if !self.run.story {
            items.push(HudItem::Text {
                text: self.text.best.to_vec(),
                x: 0x10,
                y: 0x4e,
                color: WHITE,
            });
            let best = self.records.best_time(self.course_id);
            let text = if self.course_id == 0 || best == 0 {
                data::RECORD_EMPTY.to_vec()
            } else {
                fill_time(data::RECORD_TEMPLATE, best, b'0', false)
            };
            items.push(HudItem::Text {
                text,
                x: self.layout.time_value_x,
                y: 0x4e,
                color: WHITE,
            });
        }
        // The speed reads `$ HTO  unit` with leading zeros as spaces.
        let digits = number(self.shown_speed.max(0) as u16, 0x10);
        let value = [digits[0], digits[1], digits[2], b' ', 0x1d];
        let speed = match self.layout.speed {
            SpeedLayout::Row { x } => vec![HudItem::Text {
                text: [b"$ ", value.as_slice()].concat(),
                x,
                y: 0x30,
                color: WHITE,
            }],
            SpeedLayout::Rows {
                label_x,
                digits_x,
                digits_dy,
            } => vec![
                HudItem::Text {
                    text: [b"  ", value.as_slice()].concat(),
                    x: digits_x,
                    y: 0x30 + digits_dy,
                    color: WHITE,
                },
                HudItem::Text {
                    text: vec![b'$'],
                    x: label_x,
                    y: 0x30,
                    color: WHITE,
                },
            ],
        };
        (items, speed)
    }

    /// Returns a banner sprite with the blinking translucent color.
    fn banner_item(&self, banner: &Banner) -> HudItem {
        let color = blink(self.frame) & 0xd0ff_ffff;
        match banner {
            Banner::NewRecord => HudItem::Sprite {
                texture: HudTexture::Time1,
                rect: self.layout.new_record_rect,
                uv: [0.0, 0.395_161_3, 1.0, self.layout.new_record_v],
                color,
            },
            Banner::TimeAttack => HudItem::Sprite {
                texture: HudTexture::Time1,
                rect: [0x84, 0x80, 0x1fc, 0xe2],
                uv: [0.0, 0.0, 0.817_391_3, 0.395_161_3],
                color,
            },
            Banner::Boost => HudItem::Sprite {
                texture: HudTexture::Time2,
                rect: self.layout.boost_rect,
                uv: [0.0, 0.0, self.layout.boost_uv[0], self.layout.boost_uv[1]],
                color,
            },
        }
    }

    /// Adds the window that opens over 16 ticks of `counter`.
    fn opening_window(counter: i32, width: i32, items: &mut Vec<HudItem>) {
        let step = (counter << 4).min(0x100) >> 4;
        if step != 0 {
            items.push(HudItem::Window {
                rect: [
                    0x140 - width * step,
                    200 - 6 * step,
                    width * 2 * step,
                    12 * step,
                ],
            });
        }
    }

    /// Adds the score panel; a row appears every 16 ticks after 16 ticks.
    fn score_panel(&self, counter: i32, items: &mut Vec<HudItem>) {
        Self::opening_window(counter, 11, items);
        if counter <= 0xf {
            return;
        }
        let rows = (((counter - 0x10) >> 4) + 1).min(5) as usize;
        let best = usize::try_from(self.course_id - 1)
            .ok()
            .and_then(|course| self.records.best_scores.get(course))
            .copied()
            .unwrap_or(0);
        let values = [
            self.scores[0],
            self.scores[1],
            self.scores[2],
            self.scores[3],
            i16::from(best),
        ];
        let rows_y = [0x7c, 0x9a, 0xb8, 0xe0, 0xfe];
        for row in 0..rows {
            let color = if row == 3 { blink(self.frame) } else { WHITE };
            let y = rows_y[row];
            items.push(HudItem::Text {
                text: self.text.result_labels[row].to_vec(),
                x: 0xaa,
                y,
                color,
            });
            items.push(HudItem::Text {
                text: number(values[row].max(0) as u16, b'0'),
                x: 0x158 - 0x1c,
                y,
                color,
            });
            items.push(HudItem::Text {
                text: self.text.result_suffixes[row].to_vec(),
                x: 0x168,
                y,
                color,
            });
        }
    }

    /// Adds the record list; a row appears every 4 ticks after 16 ticks.
    fn records_panel(&self, counter: i32, items: &mut Vec<HudItem>) {
        Self::opening_window(counter, 8, items);
        let rows = ((counter - 0x10) >> 2).min(5);
        if rows <= 0 {
            return;
        }
        let course = usize::try_from(self.course_id - 1).unwrap_or(0);
        let mut title = self.text.course_record.to_vec();
        // The title holds the course letter as the standalone word `A`, at a
        // position that differs per language.
        let position = title.iter().enumerate().position(|(index, byte)| {
            *byte == b'A'
                && index > 0
                && title.get(index - 1) == Some(&b' ')
                && title.get(index + 1).is_none_or(|next| *next == b' ')
        });
        if let Some(letter) = position.and_then(|index| title.get_mut(index)) {
            *letter = b'A' + course as u8;
        }
        items.push(HudItem::Text {
            text: title,
            x: self.layout.record_title_x,
            y: 0x78,
            color: WHITE,
        });
        let top = self
            .records
            .top_times
            .get(course)
            .copied()
            .unwrap_or([0; 5]);
        let rows = self.text.ranks.iter().zip(top).take(rows as usize);
        for (row, (label, time)) in rows.enumerate() {
            let color = if row == self.hud.rank {
                blink(self.frame)
            } else {
                WHITE
            };
            let y = 0x96 + 0x1c * row as i32;
            items.push(HudItem::Text {
                text: label.to_vec(),
                x: 0xdc,
                y,
                color,
            });
            let text = if time == 0 {
                data::RECORD_EMPTY.to_vec()
            } else {
                fill_time(data::RECORD_TEMPLATE, time, b'0', false)
            };
            items.push(HudItem::Text {
                text,
                x: 0x11c,
                y,
                color,
            });
        }
    }

    /// Adds a menu: its labels, the cursor and its window.
    fn menu_items(&self, menu: usize, cursor: i16, items: &mut Vec<HudItem>) {
        let (Some(layout), Some(shift)) = (data::MENUS.get(menu), self.layout.menu_shift.get(menu))
        else {
            return;
        };
        let x = i32::from(layout.x) + shift;
        let color = blink(self.frame);
        let mut y = i32::from(layout.y);
        let labels = self.text.menus.get(menu).copied().unwrap_or_default();
        for (index, label) in labels.iter().enumerate() {
            items.push(HudItem::Text {
                text: label.to_vec(),
                x,
                y,
                color: if index as i16 == cursor { color } else { WHITE },
            });
            y += 0x20;
        }
        items.push(HudItem::Text {
            text: data::CURSOR.to_vec(),
            x: x - 0x12,
            y: i32::from(cursor) * 0x20 + i32::from(layout.y),
            color,
        });
        items.push(HudItem::Window {
            rect: layout.frame.map(i32::from),
        });
    }
}
