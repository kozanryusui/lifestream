//! Updates the HUD sprite records and the engine sound mix.
//!
//! The HUD is a list of the sprite records of a [`HudLanguage`]. Each tick
//! moves the needles, sets the digits, scrolls the compass, animates the
//! sonar, radar and lamps and fills the hull bar. Overlay bits select the
//! banner, pause, result and score texts. The sound mix sets the volume and
//! pan of the enemy engine loop (channel 2) and the torpedo loop (channel
//! 3) from the nearby enemies and torpedoes.
//!
//! # Overlay bits
//!
//! | Bit | Sprites |
//! | --- | --- |
//! | `0x001` | Mission banner |
//! | `0x002` | Pause menu |
//! | `0x004` | Pause text |
//! | `0x008` | Success text |
//! | `0x010` | Failure text |
//! | `0x020` | Time up text |
//! | `0x040` | Enemy tally |
//! | `0x080` | Score |
//! | `0x100` | Red screen fade |
//!
//! # Window edges
//!
//! Each sprite carries a [`HudEdge`] that tells the view which window edge
//! it keeps in windows wider than 4:3:
//!
//! | Edge | Sprites |
//! | --- | --- |
//! | Left | Depth scale, pitch gauge, radar, first and third lamp pairs, collision warning |
//! | Right | Speed scale, sonar, second lamp pair, timer, mine warning |
//! | Center | Compass, hull label, tubes, lock-on and torpedo warnings, overlays |
//!
//! # Coordinate space
//!
//! Sprite positions are pixels of the 640 by 480 frame relative to
//! `(320, 270)`; sizes and texture coordinates are pixels of the 320 by 240
//! frame and the 256 by 256 sheets.

use super::{
    enemy::{EnemyMotion, LockState},
    player::{TUBE_READY, TUBE_RELOADING},
    sound::Sound,
    torpedo::{TorpedoState, PLAYER_TORPEDOES},
    Pause, SubmarineSim,
};
use crate::{
    data,
    tables::{HudLanguage, HudSprite},
};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_vfs::Language;

/// Names the window edge that a HUD sprite keeps in wide windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HudEdge {
    /// Keeps the distance to the left window edge.
    Left,
    /// Keeps the distance to the right window edge.
    Right,
    /// Stays centered.
    Center,
}

/// Window edges of the warnings: collision, mine, lock-on and torpedo.
const WARNING_EDGES: [HudEdge; 4] = [
    HudEdge::Left,
    HudEdge::Right,
    HudEdge::Center,
    HudEdge::Center,
];

/// Hull bar width at full hull in pixels.
const BAR_WIDTH: i32 = 0x7f;
/// Digit blank of the score: texture column `0xe`.
const BLANK_DIGIT: i32 = 0xe;
/// Distance in world units within which enemies and torpedoes count for the sound mix.
const HEARING_RANGE: i32 = 0x140;
/// Palette of a highlighted pause option.
const HIGHLIGHT: i16 = 5;
/// Palette of a plain pause option.
const PLAIN: i16 = 6;
/// X of the second line T in the German and French time up text, in overlay
/// pixels: the I at 8 draws 22 pixels wide, so 8 + 22 = 30.
const TIME_UP_T_X: i16 = 30;

/// Holds the HUD state.
#[derive(Debug, Clone)]
pub(crate) struct Hud {
    /// Sprite records with the values of the last tick.
    pub sprites: Vec<HudSprite>,
    /// Text groups of the language that the run latches when it starts.
    pub records: &'static HudLanguage,
    /// Overlay bits, see the module documentation.
    pub overlay: u32,
    /// Radar sweep position.
    pub radar_sweep: i32,
    /// Sonar sweep position `0..=0x27`.
    pub sonar_sweep: i32,
    /// Sonar sweep frame `0..=5`.
    pub sonar_frame: usize,
    /// Lamp counters.
    pub lamps: [i32; 3],
    /// Hull bar: position, size, corner colors and depth.
    pub bar: ([i32; 2], [i32; 2], [u32; 4], f32),
    /// Visible warnings: collision, mine, lock-on, torpedo.
    pub warnings: [bool; 4],
    /// Warning loop volume `0..=0x7f`.
    pub warning_volume: u8,
}

impl Hud {
    /// Creates the HUD from the start records of `language`.
    pub(crate) fn new(language: &Language) -> Self {
        let records: &'static HudLanguage = match language {
            Language::En | Language::Ja => &data::ENGLISH,
            Language::Fr => &data::FRENCH,
            Language::De => &data::GERMAN,
            Language::Es => &data::SPANISH,
        };
        let mut sprites = records.sprites.to_vec();
        for (index, palette) in [
            (data::SONAR_LABEL, 2),
            (data::SONAR_SWEEP, 1),
            (data::RADAR_LABEL, 2),
            (data::RADAR_SWEEP, 1),
        ] {
            if let Some(sprite) = sprites.get_mut(index) {
                sprite.palette = palette;
            }
        }
        // The translated records place this T as if the I before it were wider,
        // which leaves a gap in German and overlaps the next letter in French.
        // This differs from the original.
        let misplaced_t = match language {
            Language::Fr => Some(9),
            Language::De => Some(3),
            Language::En | Language::Es | Language::Ja => None,
        };
        if let Some(sprite) =
            misplaced_t.and_then(|letter| sprites.get_mut(records.time_up_text.0 + letter))
        {
            sprite.position[0] = TIME_UP_T_X;
        }
        Self {
            records,
            sprites,
            overlay: 0,
            radar_sweep: 0,
            sonar_sweep: 0,
            sonar_frame: 0,
            lamps: [0; 3],
            bar: data::HULL_BAR,
            warnings: [false; 4],
            warning_volume: 0,
        }
    }

    /// Returns the mutable sprite at an index.
    fn sprite(&mut self, index: usize) -> Option<&mut HudSprite> {
        self.sprites.get_mut(index)
    }

    /// Sets the texture U of a sprite.
    fn set_u(&mut self, index: usize, u: i32) {
        if let Some(sprite) = self.sprite(index) {
            sprite.uv[0] = u as i16;
        }
    }

    /// Sets the texture V of a sprite.
    fn set_v(&mut self, index: usize, v: i32) {
        if let Some(sprite) = self.sprite(index) {
            sprite.uv[1] = v as i16;
        }
    }

    /// Sets the Y of a sprite.
    fn set_y(&mut self, index: usize, y: i32) {
        if let Some(sprite) = self.sprite(index) {
            sprite.position[1] = y as i16;
        }
    }

    /// Sets the banner texture by mission and the enemy count digits of the tally.
    pub(crate) fn set_banner(&mut self, story: bool, enemies: i32) {
        self.set_u(data::BANNER, if story { 0 } else { 0x80 });
        self.set_v(data::BANNER, 0x60);
        let [tens, ones] = self.records.enemy_digits;
        self.set_u(tens, ((enemies / 10) << 4) & 0xff);
        self.set_u(ones, ((enemies % 10) << 4) & 0xff);
    }

    /// Sets the sunk enemy digits of the tally.
    pub(crate) fn set_tally(&mut self, sunk: i32) {
        let [tens, ones] = self.records.sunk_digits;
        self.set_u(tens, ((sunk / 10) << 4) & 0xff);
        self.set_u(ones, ((sunk % 10) << 4) & 0xff);
    }

    /// Sets the score digits; leading zeros above the hundreds show blank.
    pub(crate) fn set_score(&mut self, score: i32) {
        let digits = [
            score / 10000,
            score % 10000 / 1000,
            score % 1000 / 100,
            score % 100 / 10,
            score % 10,
        ];
        let mut leading = true;
        for (place, digit) in digits.into_iter().enumerate() {
            let blank = leading && digit == 0 && place < 4;
            leading = blank;
            let shown = if blank { BLANK_DIGIT } else { digit };
            self.set_u(self.records.first_score_digit + place, (shown << 4) & 0xff);
        }
    }
}

/// Returns the digit sprite U of a gauge digit: `digit * 4 + 200`, wrapped to a byte.
fn gauge_digit(digit: i32) -> i32 {
    (digit * 4 - 0x38) & 0xff
}

/// Returns the sprite U of a timer digit: `digit * 8 + 0x78`, wrapped to a byte.
fn timer_digit(digit: i32) -> i32 {
    (digit * 8 + 0x78) & 0xff
}

impl SubmarineSim {
    /// Moves the gauges and animates the HUD.
    pub(crate) fn update_hud(&mut self) {
        let player = &self.player;
        let depth = Q12(player.position[1]).floor();
        let speed = player.speed;
        let scale = player.speed_scale;
        let pitch = i32::from(player.angles[0]);
        let yaw = i32::from(player.angles[1]);
        let hull = player.hull.max(0);
        let tubes = player.tubes;
        let remaining = self.remaining.max(0);
        let hud = &mut self.hud;
        let offset = i32::from(((depth * 0xb) / 100) as i16) * 2;
        hud.set_y(data::DEPTH_NEEDLE, offset - 0xd6);
        for digit in 0..4 {
            hud.set_y(data::DEPTH_DIGITS + digit, offset - 0xd0);
        }
        hud.set_u(data::DEPTH_DIGITS + 3, gauge_digit(depth % 10));
        hud.set_u(data::DEPTH_DIGITS + 2, gauge_digit(depth / 10 % 10));
        hud.set_u(data::DEPTH_DIGITS + 1, gauge_digit(depth / 100 % 10));
        hud.set_u(data::DEPTH_DIGITS, gauge_digit(depth / 1000 % 10));
        let divisor = (scale << 1).max(1);
        let offset = i32::from(((speed << 6) / divisor) as i16) * -2;
        hud.set_y(data::SPEED_NEEDLE, offset - 0x56);
        hud.set_y(data::SPEED_SIGN, offset - 0x50);
        for digit in 0..3 {
            hud.set_y(data::SPEED_DIGITS + digit, offset - 0x50);
        }
        let mut shown = speed * 200 / divisor;
        let sign = if shown > 0 {
            0xf0
        } else if shown < 0 {
            shown = -shown;
            0xf4
        } else {
            0xf8
        };
        hud.set_u(data::SPEED_SIGN, sign);
        hud.set_u(data::SPEED_DIGITS + 2, gauge_digit(shown % 10));
        hud.set_u(data::SPEED_DIGITS + 1, gauge_digit(shown / 10 % 10));
        hud.set_u(data::SPEED_DIGITS, gauge_digit(shown / 100 % 10));
        // The compass strip wraps: the main part shows up to 0x7d pixels from
        // the heading, the second part continues from the strip start.
        let column = (((yaw + 0xc00) & 0xfff) >> 4) + 0xcb;
        let rest = 0x100 - (column & 0xff);
        if rest < 0x7d {
            if let Some(sprite) = hud.sprite(data::COMPASS) {
                sprite.size[0] = rest as i16;
            }
            if let Some(sprite) = hud.sprite(data::COMPASS + 1) {
                sprite.position[0] = (rest * 2 - 0x7c) as i16;
                sprite.uv[0] = 0;
                sprite.size[0] = (0x7d - rest) as i16;
            }
        } else {
            if let Some(sprite) = hud.sprite(data::COMPASS) {
                sprite.size[0] = 0x7d;
            }
            if let Some(sprite) = hud.sprite(data::COMPASS + 1) {
                sprite.size[0] = 0;
            }
        }
        hud.set_u(data::COMPASS, column & 0xff);
        if let Some(sprite) = hud.sprite(data::PITCH_LAMP) {
            sprite.palette = if pitch != 0 { 7 } else { 0 };
        }
        hud.set_y(data::PITCH_NEEDLE, (pitch / 32) * -2 - 0x50);
        let mut width = (hull * BAR_WIDTH) >> 14;
        if width == 0 && hull > 0 {
            width = 1;
        }
        hud.bar.1[0] = width;
        let green = ((hull * 0xff) >> 14) as u32 & 0xff;
        let red = 0xff - green;
        for corner in 2..4 {
            let color = hud.bar.2[corner];
            hud.bar.2[corner] = (color & 0xff00_00ff) | (red << 16) | (green << 8);
        }
        hud.sonar_sweep += 1;
        if hud.sonar_sweep > 0x27 {
            hud.sonar_sweep = 0;
            hud.sonar_frame = (hud.sonar_frame + 1) % 6;
        }
        let frame = data::SWEEP_FRAMES
            .get(hud.sonar_frame)
            .map_or(0, |frame| i32::from(*frame));
        let sweep = hud.sonar_sweep;
        if let Some(sprite) = hud.sprite(data::SONAR_SWEEP) {
            sprite.position[0] = (sweep * 2 + 0xa4) as i16;
            sprite.uv = [((frame & 0xff) + sweep) as i16, (frame >> 8) as i16];
        }
        hud.radar_sweep += 1;
        if hud.radar_sweep > 0x7b {
            hud.radar_sweep = 0x56;
        }
        let mut position = hud.radar_sweep;
        for _ in 0..3 {
            if position > 0x28 {
                position -= 0x29;
            }
        }
        let sweep = hud.radar_sweep;
        if let Some(sprite) = hud.sprite(data::RADAR_SWEEP) {
            sprite.position[0] = (position * 2 - 0xfd) as i16;
            sprite.uv[0] = (sweep + 0x70) as i16;
        }
        let limits = [0x1f, 0x1f, 0xf];
        for (counter, limit) in hud.lamps.iter_mut().zip(limits) {
            *counter += 1;
            if *counter > limit {
                *counter = 0;
            }
        }
        let lamps = hud.lamps;
        hud.set_u(data::LAMPS + 1, ((lamps[0] / 8) * 0x10 + 0x50) & 0xff);
        hud.set_v(data::LAMPS_SECOND + 1, ((lamps[1] / 8) * 0x18) & 0xff);
        hud.set_v(data::LAMPS_THIRD + 1, ((lamps[2] / 4) * 0x18 + 0x81) & 0xff);
        for (index, tube) in tubes.iter().enumerate() {
            let v = if tube & TUBE_RELOADING != 0 {
                0x18
            } else if tube & TUBE_READY != 0 {
                0x10
            } else {
                0x20
            };
            hud.set_v(data::TUBES + 4 + index, v);
        }
        let seconds = remaining / 60;
        hud.set_u(data::TIMER + 2, timer_digit(seconds / 600));
        hud.set_u(data::TIMER + 3, timer_digit(seconds % 600 / 60));
        hud.set_u(data::TIMER + 4, timer_digit(seconds % 60 / 10));
        hud.set_u(data::TIMER + 5, timer_digit(seconds % 10));
    }

    /// Shows the warnings of the tick and sets the warning loop volume.
    pub(crate) fn update_warnings(&mut self) {
        let bits = self.player.warnings;
        let mut volume = 0u32;
        let mut shown = [false; 4];
        if bits & 3 != 0 {
            shown[0] = true;
            let palette = if bits & 2 != 0 { 1 } else { 3 };
            if let Some(sprite) = self.hud.sprite(self.hud.records.warnings) {
                sprite.palette = palette;
            }
            volume += 0x20;
        }
        if bits & 4 != 0 {
            shown[1] = true;
            if let Some(sprite) = self.hud.sprite(self.hud.records.warnings + 1) {
                sprite.palette = 1;
            }
            volume += 0x2a;
        }
        if bits & 0x400 != 0 {
            shown[2] = true;
            if let Some(sprite) = self.hud.sprite(self.hud.records.warnings + 2) {
                sprite.palette = 3;
            }
            volume += 0x30;
        }
        if bits & 0x800 != 0 {
            shown[3] = true;
            if let Some(sprite) = self.hud.sprite(self.hud.records.warnings + 3) {
                sprite.palette = 3;
            }
            volume += 0x3a;
        }
        self.hud.warnings = shown;
        // The sum wraps as a byte before the limit applies.
        let volume = (volume & 0xff).min(0x7f) as u8;
        if volume == 0 {
            if self.warning_playing {
                self.sounds.push(Sound::WarningLoop(None));
                self.warning_playing = false;
            }
        } else {
            self.sounds.push(Sound::WarningLoop(Some(volume)));
            self.warning_playing = true;
        }
        self.hud.warning_volume = volume;
    }

    /// Sets the torpedo loop volume and pan from the torpedoes nearby and
    /// raises the torpedo warnings.
    pub(crate) fn mix_torpedo_sound(&mut self) {
        let mut count = 0;
        let mut pan_sum = 0i32;
        let mut volume_sum = 0i32;
        for (slot, torpedo) in self.torpedoes.iter().enumerate() {
            if !matches!(torpedo.state, TorpedoState::Running | TorpedoState::Lost) {
                continue;
            }
            if slot >= PLAYER_TORPEDOES {
                self.player.warnings |= 0x800;
            }
            let closeness = HEARING_RANGE - torpedo.distance;
            if closeness < 0 {
                continue;
            }
            count += 1;
            if torpedo.ahead < -0x800 && torpedo.state == TorpedoState::Running {
                self.player.warnings |= 0x200;
            }
            let mut pan = Trig::DegreesF64Trunc
                .cos(Angle((torpedo.ahead.abs() / 4) & 0xfff))
                .0
                >> 1;
            if torpedo.side < 0 {
                pan = -pan;
            }
            pan_sum = pan_sum.wrapping_add(pan.wrapping_mul(closeness));
            volume_sum = volume_sum.wrapping_add(closeness * closeness);
        }
        if count == 0 {
            self.sounds.extend([
                Sound::VolumeTransition {
                    channel: 3,
                    ticks: 8,
                    volume: 1,
                },
                Sound::PanTransition {
                    channel: 3,
                    ticks: 2,
                    pan: 0x40,
                },
            ]);
            return;
        }
        let (pan, volume) = mix(pan_sum, volume_sum, count);
        let volume = if volume == 0 { 1 } else { volume.min(0x7f) };
        self.sounds.extend([
            Sound::VolumeTransition {
                channel: 3,
                ticks: 2,
                volume: volume as u16,
            },
            Sound::PanTransition {
                channel: 3,
                ticks: 2,
                pan: (pan + 0x40) as u16,
            },
        ]);
    }

    /// Sets the enemy engine loop volume and pan from the enemies nearby and
    /// raises the enemy warnings.
    pub(crate) fn mix_enemy_sound(&mut self) {
        let mut count = 0;
        let mut pan_sum = 0i32;
        let mut volume_sum = 0i32;
        for enemy in &self.enemies {
            if !enemy.afloat() {
                continue;
            }
            if enemy.lock != LockState::Unseen {
                self.player.warnings |= 0x400;
            }
            let closeness = HEARING_RANGE - enemy.distance;
            if closeness < 0 {
                continue;
            }
            count += 1;
            if enemy.ahead < -0x800 && enemy.facing {
                self.player.warnings |= 0x100;
            }
            let mut pan = Trig::DegreesF64Trunc
                .cos(Angle((enemy.ahead.abs() / 4) & 0xfff))
                .0
                >> 1;
            if enemy.side < 0 {
                pan = -pan;
            }
            pan_sum = pan_sum.wrapping_add(pan.wrapping_mul(closeness));
            volume_sum = volume_sum.wrapping_add(closeness * closeness);
        }
        let (pan, volume) = if count == 0 {
            (0, 0)
        } else {
            mix(pan_sum, volume_sum, count)
        };
        let volume = (volume + 0x18).min(0x7f);
        self.sounds.extend([
            Sound::VolumeTransition {
                channel: 2,
                ticks: 2,
                volume: volume as u16,
            },
            Sound::PanTransition {
                channel: 2,
                ticks: 2,
                pan: (pan + 0x40) as u16,
            },
        ]);
    }

    /// Returns the HUD sprites of the tick in submission order with their
    /// window edges: warnings, the gauges and the overlays.
    pub(crate) fn hud_sprites(&self) -> Vec<(HudEdge, HudSprite)> {
        let hud = &self.hud;
        let sprite = |index: usize| hud.sprites.get(index).cloned();
        let centered = |index: usize| Some((HudEdge::Center, sprite(index)?));
        let mut list = Vec::new();
        for ((index, shown), edge) in hud.warnings.iter().enumerate().zip(WARNING_EDGES) {
            if *shown && !self.outcome.ended() {
                list.extend(sprite(hud.records.warnings + index).map(|sprite| (edge, sprite)));
            }
        }
        // The gauges in the order the original submits them.
        let gauges = [
            (data::FRAME, 8, HudEdge::Left),
            (data::FRAME_LOWER, 8, HudEdge::Right),
            (data::PITCH_LAMP, 1, HudEdge::Left),
            (data::PITCH_SCALE, 2, HudEdge::Left),
            (data::PITCH_NEEDLE, 1, HudEdge::Left),
            (data::DEPTH_NEEDLE, 1, HudEdge::Left),
            (data::DEPTH_DIGITS, 4, HudEdge::Left),
            (data::SPEED_NEEDLE, 1, HudEdge::Right),
            (data::SPEED_SIGN, 1, HudEdge::Right),
            (data::SPEED_DIGITS, 3, HudEdge::Right),
            (data::COMPASS, 3, HudEdge::Center),
            (data::HULL_LABEL, 1, HudEdge::Center),
            (data::SONAR_LABEL, 1, HudEdge::Right),
            (data::SONAR_SCREEN, 1, HudEdge::Right),
            (data::SONAR_SWEEP, 1, HudEdge::Right),
            (data::RADAR_LABEL, 1, HudEdge::Left),
            (data::RADAR_SCREEN, 1, HudEdge::Left),
            (data::RADAR_SWEEP, 1, HudEdge::Left),
            (data::RADAR_FRAME, 1, HudEdge::Left),
            (data::LAMPS, 2, HudEdge::Left),
            (data::LAMPS_SECOND, 2, HudEdge::Right),
            (data::LAMPS_THIRD, 2, HudEdge::Left),
            (data::TUBES, 8, HudEdge::Center),
            (data::TIMER, 6, HudEdge::Right),
        ];
        for (first, count, edge) in gauges {
            list.extend((first..first + count).filter_map(|index| Some((edge, sprite(index)?))));
        }
        let overlay = hud.overlay;
        if overlay & 1 != 0 {
            list.extend(centered(data::BANNER));
        }
        if overlay & 2 != 0 {
            let (first, count) = hud.records.pause_menu;
            list.extend((first..first + count).filter_map(centered));
            let cursor = hud.records.pause_cursor;
            list.extend(centered(cursor + 1));
            let (quit, keep) = if self.pause == (Pause::Menu { quit: true }) {
                (HIGHLIGHT, PLAIN)
            } else {
                (PLAIN, HIGHLIGHT)
            };
            for (index, palette) in [(cursor, quit), (cursor + 2, keep)] {
                if let Some(mut option) = sprite(index) {
                    option.palette = palette;
                    list.push((HudEdge::Center, option));
                }
            }
        } else if overlay & 4 != 0 {
            let (first, count) = hud.records.pause_text;
            list.extend((first..first + count).filter_map(centered));
        }
        for (bit, (first, count)) in [
            (8, hud.records.success_text),
            (0x10, hud.records.failure_text),
            (0x20, hud.records.time_up_text),
            (0x40, hud.records.tally_text),
            (0x80, hud.records.score_text),
        ] {
            if overlay & bit != 0 {
                list.extend((first..first + count).filter_map(centered));
            }
        }
        list
    }

    /// Returns whether an enemy shows on screen: sinking, or in lock range
    /// with a lock state.
    pub(crate) fn enemy_visible(&self, index: usize) -> bool {
        self.enemies.get(index).is_some_and(|enemy| {
            enemy.motion == EnemyMotion::Sinking
                || (enemy.afloat() && enemy.in_range && enemy.lock != LockState::Unseen)
        })
    }
}

/// Returns the pan offset `-0x40..=0x3f` and the volume of a sound mix.
fn mix(pan_sum: i32, volume_sum: i32, count: i32) -> (i32, i32) {
    // `(sum / 256) / count`, each division truncated toward zero.
    let pan = (pan_sum / 256) / count;
    let volume = (volume_sum / 256) / count;
    ((pan / 32).clamp(-0x40, 0x3f), volume / 4)
}
