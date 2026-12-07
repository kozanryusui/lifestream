//! Runs the battle frame: clocks, enemy waves, the shop request, the unit
//! update and the end tests.
//!
//! The frame runs after the input in every tick with frame code `0`. UI
//! modes that show a screen of their own (scroll moves, shop, facing, turn)
//! skip the unit update; the HUD draws in every frame.

use super::{
    unit::{SlotRange, Spawn},
    BattleEnd, CondorSim, MapFade, Setup, UiMode,
};
use rand::rngs::SmallRng;

/// Clock ticks per minute.
const CLOCK_MINUTE: i32 = 0xe10;
/// Wave clock units per second: 60 ticks at speed `1`.
const WAVE_SECOND: i32 = 60;
/// Maximum enemies alive.
const ENEMY_LIMIT: i32 = 20;
/// Maximum player units for the shop.
const SHOP_LIMIT: i32 = 0x15;

impl CondorSim {
    /// Runs the battle frame of frame code `0`.
    pub(crate) fn frame(&mut self, rng: &mut SmallRng) {
        self.advance_frame_counters();
        let skips = matches!(
            self.mode,
            UiMode::ScrollToEvent
                | UiMode::ScrollToCursor
                | UiMode::Shop
                | UiMode::Facing
                | UiMode::Turn
        );
        if self.mode == UiMode::Group {
            // The group select runs its own frames: only the animations run.
            self.animate_units();
        } else if !skips {
            if self.mode == UiMode::Field && !self.busy && self.level < 2 {
                self.clock += 1;
                if self.clock >= CLOCK_MINUTE {
                    self.clock = 0;
                    self.minutes += 1;
                }
                self.spawn_waves(rng);
                self.open_shop_on_request(rng);
            }
            if self.mode != UiMode::Pause && self.event == 0 {
                if self.setup == Setup::Preparation {
                    self.animate_units();
                } else {
                    self.update_units(rng);
                    self.update_projectiles();
                }
            }
        }
        if self.mode == UiMode::Field && self.event == 0 && self.setup != Setup::Preparation {
            if self.enemies_alive == 0 && self.end_state.is_none() {
                self.end_state = Some(BattleEnd::Victory);
            }
            if self.units_alive == 0 && self.end_state.is_none() && self.gil < super::MINIMUM_GIL {
                self.end_state = Some(BattleEnd::Defeat);
            }
        }
        if self.mode == UiMode::Field && self.event == 0 {
            if self.end_state == Some(BattleEnd::Victory) {
                self.start_end(2, 10, UiMode::Victory);
            }
            if self.end_state == Some(BattleEnd::Defeat) {
                let music = if self.battle == 6 { 0xb } else { 0xc };
                self.start_end(7, music, UiMode::Defeat);
            }
        }
        self.draw_hud();
    }

    /// Advances the tick counters, moves the queued message to the banner and
    /// steps the fade.
    fn advance_frame_counters(&mut self) {
        if self.queued_message != -1 {
            self.banner_message = i32::from(self.queued_message);
            self.queued_message = -1;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.blink = self.blink.wrapping_add(1);
        self.update_fade();
    }

    /// Starts an end screen: stops the sounds, dims the map, queues the
    /// message, plays the music and enters the screen's UI mode.
    fn start_end(&mut self, message: i16, music: u16, screen: UiMode) {
        for channel in 1..=4 {
            self.play_sound(0, channel);
        }
        self.selected = -1;
        self.busy = true;
        self.event_timer = 0;
        self.banner = -0x20;
        self.fade_to(MapFade::Dim);
        self.queued_message = message;
        self.play_music(music);
        self.mode = screen;
    }

    /// Spawns the next wave record of the battle once the wave clock reaches
    /// its time; the wave clock advances by the speed.
    fn spawn_waves(&mut self, rng: &mut SmallRng) {
        if self.setup == Setup::Preparation {
            return;
        }
        let record = self
            .tables
            .waves
            .get(usize::from(self.battle))
            .and_then(|wave| wave.get(self.enemies_spawned as usize))
            .cloned();
        let Some(record) = record else {
            return;
        };
        if self.enemies_alive >= ENEMY_LIMIT {
            return;
        }
        self.wave_clock += self.speed;
        self.wave_seconds = self.wave_clock / WAVE_SECOND;
        self.next_wave = record.time;
        if self.wave_seconds < i32::from(record.time) {
            return;
        }
        let Some(slot) = self.free_slot(SlotRange::Enemies.slots()) else {
            return;
        };
        if self.init_unit(slot, &Spawn::from_record(&record), false, rng) {
            self.enemies_alive += 1;
            self.update_unit_counts();
            self.assign_serial(slot);
            self.enemies_spawned += 1;
        }
    }

    /// Opens the shop when the cursor requested it this tick, the UI is free
    /// and fewer than 21 player units stand; otherwise plays the invalid
    /// sound.
    fn open_shop_on_request(&mut self, rng: &mut SmallRng) {
        if self.shop_request == 0 {
            return;
        }
        self.shop_request = 0;
        if self.mode != UiMode::Field || self.event != 0 {
            return;
        }
        if self.units_alive < SHOP_LIMIT {
            self.play_sound(0, 2);
            if self.open_shop(rng) {
                self.fade_to(MapFade::Normal);
                self.busy = false;
            }
        } else {
            self.play_sound(3, 4);
        }
    }

    /// Updates the unit count digits of the HUD.
    pub(crate) fn update_unit_counts(&mut self) {
        let digits = |value: i32| {
            let value = value.clamp(0, 99) as usize;
            [value / 10, value % 10]
        };
        self.counts = [digits(self.units_alive), digits(self.enemies_alive)];
    }
}
