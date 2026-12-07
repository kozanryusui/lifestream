//! Runs the input of the battle: the cursor, the scroll, the commands and
//! the UI modes.
//!
//! [`CondorSim::handle_input`] runs first in a tick. In [`UiMode::Field`] it moves
//! the cursor, selects units, runs the command menu and the target select,
//! and opens the pause menu, the help image and the start prompt. Other UI
//! modes run their own update through [`CondorSim::run_mode`].
//!
//! The command level `1` moves the cursor, level `2` runs the command menu
//! of the selected unit and level `3` moves the target cursor.
//!
//! # Coordinate space
//!
//! The cursor and the scroll use map pixels. The cursor stays within the 320
//! by 220 view: `x 0..=0x140` and `y 0..=0xcc` from the scroll.

use super::{
    geometry::line_step,
    group::GroupChoice,
    group::GroupPurpose,
    hud::START_PROMPT_SHIFT,
    input::{
        CIRCLE, CROSS, DIRECTIONS, DOWN, L1, L2, LEFT, R1, R2, RIGHT, SELECT, SQUARE, START,
        TRIANGLE, UP,
    },
    unit,
    unit::MeleeStep,
    CondorSim, MapFade, Phase, Setup, TargetIcon, UiMode,
};

use lifestream_formats::minigame::condor::{UnitClass, UnitKind};
use rand::rngs::SmallRng;

/// Maximum scroll X.
const SCROLL_MAX_X: i16 = 0xc0;
/// Maximum scroll Y.
const SCROLL_MAX_Y: i16 = 0x324;
/// Scroll Y where the intro ends.
const INTRO_END: i16 = 0x147;
/// Ticks of an event message before it closes.
const EVENT_TICKS: i32 = 0x1e0;
/// Ticks of the victory screen.
const VICTORY_TICKS: i32 = 0x168;
/// Ticks of the defeat screen.
const DEFEAT_TICKS: i32 = 600;

impl CondorSim {
    /// Reads the pad and runs the input of the UI mode; returns the frame
    /// code: the phase when it is set, [`Phase::Restart`] for the restart
    /// combination, else [`Phase::Running`].
    pub(crate) fn handle_input(&mut self, held: u32, pressed: u32, rng: &mut SmallRng) -> Phase {
        let restart = self.read_pad(held, pressed);
        let code = if self.phase != Phase::Running {
            self.phase
        } else if restart {
            Phase::Restart
        } else {
            Phase::Running
        };
        if self.mode != UiMode::Field {
            self.run_mode(rng);
            return code;
        }
        if self.event != 0 {
            self.event_input();
            return code;
        }
        if self.pressed & CIRCLE != 0 {
            self.confirm();
        }
        if self.pressed & CROSS != 0 {
            self.cancel();
        }
        match self.level {
            0 | 1 => self.move_cursor(),
            2 => self.move_menu_cursor(),
            _ => self.move_target_cursor(),
        }
        if self.pressed & START != 0
            && self.mode == UiMode::Field
            && self.setup != Setup::Preparation
        {
            self.open_pause();
        }
        if self.pressed & SELECT != 0
            && self.level < 2
            && self.mode == UiMode::Field
            && self.setup != Setup::Preparation
        {
            self.open_help();
        }
        for (bit, raise) in [(L2, false), (R2, true), (L1, false), (R1, true)] {
            if self.pressed & bit == 0 {
                continue;
            }
            self.play_sound(1, 4);
            if raise && self.speed < 4 {
                self.speed += 1;
            } else if !raise && self.speed > 1 {
                self.speed -= 1;
            }
        }
        code
    }

    /// Runs circle in [`UiMode::Field`].
    fn confirm(&mut self) {
        match self.level {
            1 => {
                if self.selected == -1 {
                    self.deploy_flash = 0xc0;
                    if self.placeable {
                        self.shop_request += 1;
                    } else {
                        self.play_sound(3, 4);
                    }
                } else {
                    self.play_sound(1, 4);
                    self.pick_units_at(self.cursor);
                    match self.group.len() {
                        0 => {}
                        1 => {
                            if !self.selected_unit().is_some_and(|unit| unit.enemy()) {
                                self.open_command_menu();
                            }
                        }
                        _ => self.start_group_select(GroupPurpose::Select),
                    }
                }
            }
            2 => {
                self.play_sound(1, 4);
                for channel in 1..=3 {
                    self.play_sound(0, channel);
                }
                self.run_command();
            }
            3 => {
                if !self.placeable {
                    self.play_sound(3, 4);
                    return;
                }
                self.placeable = false;
                self.play_sound(1, 4);
                self.group_result = None;
                if !self.apply_target_command() {
                    self.continue_target_confirm();
                }
            }
            _ => {}
        }
    }

    /// Returns the cursor to the unit after a target order: the cursor
    /// shakes, then the view scrolls back from the target. A group select
    /// left with cross keeps the target select.
    pub(crate) fn continue_target_confirm(&mut self) {
        if self.group_result == Some(GroupChoice::Cross) {
            return;
        }
        self.clear_selection();
        self.busy = true;
        self.cursor_shake = 0x1e;
        self.hud.set_position(10, [-8, -0x19]);
        self.mode = UiMode::ScrollToCursor;
        self.level = 1;
        self.start_scroll_path(self.target, self.cursor);
    }

    /// Runs cross in [`UiMode::Field`].
    fn cancel(&mut self) {
        if self.setup == Setup::Preparation {
            self.play_sound(1, 4);
            self.mode = UiMode::StartPrompt;
            self.busy = true;
            self.selected = -1;
            self.fade_to(MapFade::Dim);
            self.menu_y = 0x10;
            self.hud.set_position(
                6,
                [
                    self.scroll[0] + 0x30,
                    self.scroll[1] + 0x5c + START_PROMPT_SHIFT,
                ],
            );
            self.banner_message = 0xd;
        } else if self.level == 2 {
            self.play_sound(4, 4);
            self.level = 1;
            self.fade_to(MapFade::Normal);
        } else if self.level == 3 {
            self.play_sound(4, 4);
            self.mode = UiMode::ScrollToEvent;
            self.start_scroll_path(self.target, self.cursor);
        }
    }

    /// Runs the cursor of command levels `0` and `1`.
    fn move_cursor(&mut self) {
        self.placeable = false;
        if self.pad & DIRECTIONS == 0 {
            self.cursor_accel = 0;
            if self.snap {
                self.snap = false;
                self.selected = self.pick_units_at(self.cursor);
                self.update_hp_panel();
                if self.selected != -1 && !self.selected_unit().is_some_and(|unit| unit.active()) {
                    self.selected = -1;
                }
                if self.selected != -1 {
                    self.side = u8::from(self.selected > 0x13);
                }
                self.follow_selected();
            }
            self.test_cursor_placement();
            self.follow_selected();
        } else {
            self.move_cursor_accelerated();
            if self.pad & SQUARE != 0 {
                self.move_cursor_accelerated();
            }
            self.test_cursor_placement();
            self.clear_selection();
            self.snap = true;
        }
    }

    /// Scrolls toward the selected unit and moves the cursor onto it.
    fn follow_selected(&mut self) {
        let Some([x, y]) = self
            .selected_unit()
            .map(|unit| [unit.position[0], unit.position[1]])
        else {
            return;
        };
        let mut bits = 0;
        if x < self.cursor[0] {
            bits |= LEFT;
        }
        if self.cursor[0] < x {
            bits |= RIGHT;
        }
        if y < self.cursor[1] {
            bits |= UP;
        }
        if self.cursor[1] < y {
            bits |= DOWN;
        }
        if bits != 0 {
            self.move_active_cursor(bits);
        }
        self.cursor = [x, y];
    }

    /// Runs the command menu cursor of command level `2`.
    fn move_menu_cursor(&mut self) {
        if self.repeat & UP != 0 {
            self.play_sound(1, 4);
            if self.menu_row == 0 {
                self.menu_row = u16::from(self.menu_rows);
                self.menu_y = 1 + i16::from(self.menu_rows) * 0x10;
            }
            self.menu_row = self.menu_row.wrapping_sub(1);
            self.menu_y -= 0x10;
        }
        if self.repeat & DOWN != 0 {
            self.play_sound(1, 4);
            if i32::from(self.menu_row) == i32::from(self.menu_rows) - 1 {
                self.menu_row = u16::MAX;
                self.menu_y = 1 - 0x10;
            }
            self.menu_row = self.menu_row.wrapping_add(1);
            self.menu_y += 0x10;
        }
    }

    /// Runs the target cursor of command level `3`.
    fn move_target_cursor(&mut self) {
        self.placeable = false;
        if self.pad & DIRECTIONS == 0 {
            self.cursor_accel = 0;
            self.target_unit = self.pick_units_at(self.target);
            match usize::try_from(self.target_unit)
                .ok()
                .and_then(|slot| self.units.get(slot))
            {
                None => self.target_icon = TargetIcon::Ground,
                Some(target) => {
                    self.target = [target.position[0], target.position[1]];
                    let repairer = self
                        .selected_unit()
                        .is_some_and(|unit| unit.kind == UnitKind::Repairer);
                    self.target_icon = if self.selected == self.target_unit {
                        TargetIcon::Itself
                    } else if !target.enemy() {
                        if repairer {
                            TargetIcon::Ally
                        } else {
                            TargetIcon::Ground
                        }
                    } else {
                        TargetIcon::Enemy
                    };
                }
            }
        } else {
            self.move_cursor_accelerated();
            if self.pad & SQUARE != 0 {
                self.move_cursor_accelerated();
            }
            self.target_icon = TargetIcon::Ground;
        }
        if self.mode == UiMode::Field {
            self.test_target_placement();
        }
    }

    /// Runs square, circle, cross and triangle while an event message shows.
    fn event_input(&mut self) {
        if self.pressed & (SQUARE | CIRCLE) != 0 {
            self.event_square = self.pressed & CIRCLE == 0;
            let unit = usize::try_from(self.event_unit)
                .ok()
                .and_then(|slot| self.units.get(slot))
                .map(|unit| unit.map());
            if let Some(position) = unit {
                let step = line_step(
                    [i32::from(self.cursor[0]), i32::from(self.cursor[1])],
                    position,
                );
                self.set_scroll_path(
                    step,
                    [
                        (position[0] - i32::from(self.cursor[0])).abs(),
                        (position[1] - i32::from(self.cursor[1])).abs(),
                    ],
                );
            }
            self.mode = UiMode::ScrollToEvent;
        }
        if self.pressed & (CROSS | TRIANGLE) != 0 {
            self.busy = false;
            self.event = 0;
            self.fade_to(MapFade::Normal);
            self.refresh_info_of_selected();
        }
    }

    /// Opens the pause menu.
    fn open_pause(&mut self) {
        self.play_sound(1, 4);
        self.mode = UiMode::Pause;
        self.pause_toggle = !self.pause_toggle;
        self.fade_to(MapFade::Dark);
        self.pause_battle = self.battle;
        self.update_unit_counts();
        for channel in 1..=3 {
            self.play_sound(0, channel);
        }
        self.pause_cursor = [
            self.cursor[0].wrapping_sub(self.scroll[0]),
            self.cursor[1].wrapping_sub(self.scroll[1]),
        ];
        self.cursor = [self.scroll[0] + 0xa0, self.scroll[1] + 0x68];
    }

    /// Opens the help image.
    fn open_help(&mut self) {
        self.play_sound(1, 4);
        for channel in 1..=3 {
            self.play_sound(0, channel);
        }
        self.help_scroll = self.scroll;
        self.mode = UiMode::Help;
        self.scroll = [0, 6];
    }

    /// Returns the selected unit.
    pub(crate) fn selected_unit(&self) -> Option<&unit::Unit> {
        usize::try_from(self.selected)
            .ok()
            .and_then(|slot| self.units.get(slot))
    }

    /// Clears the selection.
    pub(crate) fn clear_selection(&mut self) {
        self.selected = -1;
    }

    /// Closes the command menu and returns to the cursor.
    pub(crate) fn close_command_menu(&mut self) {
        self.level = 1;
        self.fade_to(MapFade::Normal);
        self.selected = -1;
        self.snap = true;
    }

    /// Opens the command menu of the selected player unit; the preparation
    /// has no command menu.
    pub(crate) fn open_command_menu(&mut self) -> bool {
        if self.setup == Setup::Preparation {
            return true;
        }
        if self.selected != -1 {
            self.update_hp_panel();
            self.level = 2;
            self.menu_row = 0;
            self.menu_y = 1;
            self.fade_to(MapFade::Dim);
            self.set_command_list();
        }
        false
    }

    /// Sets the command menu rows of the selected unit by its class.
    pub(crate) fn set_command_list(&mut self) {
        let class = self.selected_unit().map(|unit| &unit.class);
        let (rows, menu) = match class {
            Some(UnitClass::Fort) => (1, [2, 0, 0]),
            Some(UnitClass::Melee | UnitClass::Gunner | UnitClass::Repairer) => (1, [3, 0, 0]),
            Some(UnitClass::Stoner | UnitClass::Catapult) => (2, [5, 2, 0]),
            Some(UnitClass::Worker) => (2, [3, 0, 0]),
            Some(UnitClass::Enemy | UnitClass::Bomb) | None => (0, [0, 0, 0]),
        };
        self.menu_rows = rows;
        // Rows above the count keep their last command.
        for (row, command) in menu.iter().enumerate().take(usize::from(rows)) {
            if let Some(entry) = self.menu.get_mut(row) {
                *entry = *command;
            }
        }
    }

    /// Returns the units at a map position within `x +-0xd` and
    /// `y -10..=0xe`, alive and not dying; fills [`CondorSim::group`] and
    /// returns the nearest slot by `min(|dx|, |dy|)`, or `-1`.
    pub(crate) fn pick_units_at(&mut self, at: [i16; 2]) -> i16 {
        self.group.clear();
        let mut best = 0x4000;
        let mut nearest = -1;
        for (slot, unit) in self.units.iter().enumerate().take(40) {
            if !unit.active() || unit.death != 0 {
                continue;
            }
            let [x, y] = [unit.position[0], unit.position[1]];
            if !(i32::from(at[0]) - 0xd < i32::from(x) && i32::from(x) < i32::from(at[0]) + 0xd) {
                continue;
            }
            if !(i32::from(at[1]) - 10 < i32::from(y) && i32::from(y) < i32::from(at[1]) + 0xe) {
                continue;
            }
            self.group.push(slot);
            let distance = (x - at[0]).abs().min((y - at[1]).abs());
            if distance < best {
                best = distance;
                nearest = slot as i16;
            }
        }
        nearest
    }

    /// Moves the cursor by the held directions with acceleration: one pixel,
    /// a second pixel from tick 3 and two more from tick 4.
    fn move_cursor_accelerated(&mut self) {
        self.cursor_accel = (self.cursor_accel + 1).min(0x10);
        let bits = self.pad;
        self.move_active_cursor(bits);
        if self.cursor_accel >= 3 {
            self.move_active_cursor(bits);
            if self.cursor_accel >= 4 {
                self.move_active_cursor(bits);
                self.move_active_cursor(bits);
            }
        }
    }

    /// Moves the cursor of the command level by a pixel per direction bit.
    ///
    /// The target cursor moves in command level `3` and during an event;
    /// otherwise the main cursor moves.
    pub(crate) fn move_active_cursor(&mut self, bits: u32) {
        let target = !(self.level != 3 && self.mode == UiMode::Field) && self.event == 0;
        let mut cursor = if target { self.target } else { self.cursor };
        self.move_cursor_and_scroll(bits, &mut cursor);
        if target {
            self.target = cursor;
        } else {
            self.cursor = cursor;
        }
    }

    /// Moves a cursor by a pixel per direction bit; near the view edges the
    /// view scrolls instead while the scroll allows it.
    pub(crate) fn move_cursor_and_scroll(&mut self, bits: u32, cursor: &mut [i16; 2]) {
        let mut x = cursor[0].wrapping_sub(self.scroll[0]);
        let mut y = cursor[1].wrapping_sub(self.scroll[1]);
        if bits & UP != 0 {
            let mut moves = true;
            if y < 0x69 {
                if self.scroll[1] > 0 {
                    self.scroll[1] -= 1;
                    moves = false;
                } else {
                    self.scroll[1] = 0;
                }
            }
            if moves {
                y = (y - 1).max(0);
            }
        }
        if bits & DOWN != 0 {
            let mut moves = true;
            if y >= 0x68 {
                self.scroll[1] += 1;
                if self.scroll[1] <= SCROLL_MAX_Y {
                    moves = false;
                } else {
                    self.scroll[1] = SCROLL_MAX_Y;
                }
            }
            if moves {
                y += 1;
                if y > 0xcb {
                    y = 0xcc;
                }
            }
        }
        if bits & LEFT != 0 {
            let mut moves = true;
            if x < 0xa1 {
                if self.scroll[0] > 0 {
                    self.scroll[0] -= 1;
                    moves = false;
                } else {
                    self.scroll[0] = 0;
                }
            }
            if moves {
                x = (x - 1).max(0);
            }
        }
        if bits & RIGHT != 0 {
            let mut moves = true;
            if x >= 0xa0 {
                self.scroll[0] += 1;
                if self.scroll[0] <= SCROLL_MAX_X {
                    moves = false;
                } else {
                    self.scroll[0] = SCROLL_MAX_X;
                }
            }
            if moves {
                x += 1;
                if x > 0x13f {
                    x = 0x140;
                }
            }
        }
        *cursor = [x + self.scroll[0], y + self.scroll[1]];
    }

    /// Scrolls the view by a pixel per direction bit within the scroll range.
    pub(crate) fn scroll_view(&mut self, bits: u32) {
        if bits & UP != 0 {
            self.scroll[1] = (self.scroll[1] - 1).max(0);
        }
        if bits & DOWN != 0 {
            self.scroll[1] = (self.scroll[1] + 1).min(SCROLL_MAX_Y);
        }
        if bits & LEFT != 0 {
            self.scroll[0] = (self.scroll[0] - 1).max(0);
        }
        if bits & RIGHT != 0 {
            self.scroll[0] = (self.scroll[0] + 1).min(SCROLL_MAX_X);
        }
    }

    /// Tests whether the cursor stands on placeable ground: in the deploy
    /// zone, with fewer than 20 units, on the walkmesh and free of units.
    fn test_cursor_placement(&mut self) {
        if self.mode != UiMode::Field || self.event != 0 || self.selected != -1 {
            return;
        }
        if self.units_alive >= 0x14 {
            return;
        }
        if self.setup == Setup::Preparation {
            if self.cursor[1] > 0x29f {
                return;
            }
        } else if i32::from(self.cursor[1]) >= self.deploy_limit {
            return;
        }
        let position = [self.cursor[0], unit::MAP_HEIGHT - self.cursor[1]];
        if self.placement_free(0, position) {
            self.placeable = true;
        }
    }

    /// Tests whether the target cursor stands on the walkmesh.
    fn test_target_placement(&mut self) {
        let position = [self.target[0], unit::MAP_HEIGHT - self.target[1]];
        if self.placement_on_walkmesh(0, position) {
            self.placeable = true;
        }
    }

    /// Returns whether a unit of `kind` fits at `position` (Y counted up):
    /// no unit overlaps it and a triangle holds it.
    pub(crate) fn placement_free(&self, kind: usize, position: [i16; 2]) -> bool {
        let probe = self.probe(kind, position);
        self.count_overlaps(&probe, 0..0x27) == 0
            && super::geometry::find_triangle(&self.walkmesh, unit::walk(&probe)).is_some()
    }

    /// Returns whether a triangle holds `position` (Y counted up).
    fn placement_on_walkmesh(&self, kind: usize, position: [i16; 2]) -> bool {
        let probe = self.probe(kind, position);
        super::geometry::find_triangle(&self.walkmesh, unit::walk(&probe)).is_some()
    }

    /// Returns a placement probe of `kind` at `position` (Y counted up).
    fn probe(&self, kind: usize, position: [i16; 2]) -> unit::Unit {
        let (width, depth) = self
            .tables
            .unit_types
            .get(kind)
            .map_or((0, 0), |kind| (kind.width, kind.depth));
        unit::Unit {
            position: [position[0], unit::MAP_HEIGHT - position[1], self.focal],
            walk: [
                position[0] - unit::WALK_OFFSET[0],
                unit::WALK_OFFSET[1] - position[1],
                self.focal,
            ],
            width,
            depth,
            ..unit::Unit::default()
        }
    }

    /// Starts a scroll path between two map positions.
    pub(crate) fn start_scroll_path(&mut self, from: [i16; 2], to: [i16; 2]) {
        let from = [i32::from(from[0]), i32::from(from[1])];
        let to = [i32::from(to[0]), i32::from(to[1])];
        let step = line_step(from, to);
        self.set_scroll_path(step, [(to[0] - from[0]).abs(), (to[1] - from[1]).abs()]);
    }

    /// Sets the scroll path step and pixel counts and resets its speed.
    fn set_scroll_path(&mut self, step: [i32; 2], remaining: [i32; 2]) {
        let path = &mut self.scroll_path;
        path.step = step;
        path.fraction = [0; 2];
        path.remaining = remaining;
        path.negative = [step[0] < 0, step[1] < 0];
        path.speed = 1;
        path.speed_limit = 0x10;
    }

    /// Runs a scroll path step: moves the cursor and the view by the whole
    /// pixels of the step; returns to [`UiMode::Field`] when both axes arrived.
    fn step_scroll_path(&mut self) {
        let path = &mut self.scroll_path;
        let mut bits = 0;
        path.fraction[0] += path.step[0];
        path.fraction[1] += path.step[1];
        if path.step[0] == 0 {
            path.remaining[0] = 0;
        } else if path.fraction[0] & 0xff00 != 0 {
            bits = if path.negative[0] { LEFT } else { RIGHT };
            if path.remaining[0] == 0 {
                path.fraction[0] = 0;
                path.step[0] = 0;
            } else {
                path.remaining[0] -= 1;
            }
        }
        if path.step[1] == 0 {
            path.remaining[1] = 0;
        } else if path.fraction[1] & 0xff00 != 0 {
            bits |= if path.negative[1] { UP } else { DOWN };
            if path.remaining[1] == 0 {
                path.fraction[1] = 0;
                path.step[1] = 0;
            } else {
                path.remaining[1] -= 1;
            }
        }
        path.fraction[0] &= 0xff;
        path.fraction[1] &= 0xff;
        let done = path.remaining == [0, 0];
        self.move_active_cursor(bits);
        if done {
            self.mode = UiMode::Field;
        }
    }

    /// Runs the scroll path steps of a tick; the steps per tick grow by one
    /// each tick up to the limit.
    fn advance_scroll_speed(&mut self) -> i32 {
        let path = &mut self.scroll_path;
        if path.speed < path.speed_limit {
            path.speed += 1;
        } else {
            path.speed = path.speed_limit;
        }
        path.speed
    }

    /// Runs a UI mode other than [`UiMode::Field`].
    fn run_mode(&mut self, rng: &mut SmallRng) {
        match self.mode {
            UiMode::ScrollToEvent => self.scroll_to_event(),
            UiMode::ScrollToCursor => self.scroll_to_cursor(),
            UiMode::Intro => self.update_intro(),
            UiMode::MeleeAttack => self.update_melee_attack(rng),
            UiMode::MeleeCounter => self.update_melee_counter(rng),
            UiMode::Shop => self.update_shop(rng),
            UiMode::Facing => self.update_facing(),
            UiMode::Pause => self.update_pause(),
            UiMode::StartPrompt => self.update_start_prompt(),
            UiMode::Defeat => self.update_defeat_screen(),
            UiMode::Victory => self.update_victory_screen(),
            UiMode::Help => self.update_help(),
            UiMode::Group => self.update_group_select(),
            UiMode::Turn => self.update_turn(),
            UiMode::Banner => {
                self.banner += 4;
                if self.banner >= self.banner_rest {
                    self.banner = self.banner_rest;
                    self.mode = UiMode::Field;
                }
            }
            // The cursor mode has no mode step.
            UiMode::Field => {}
        }
    }

    /// Scrolls to the event unit, then opens its command menu, starts the
    /// melee or returns to the cursor.
    fn scroll_to_event(&mut self) {
        let speed = self.advance_scroll_speed();
        for _ in 0..speed {
            self.step_scroll_path();
            if self.mode == UiMode::Field {
                break;
            }
        }
        if self.mode != UiMode::Field {
            return;
        }
        self.selected = self.event_unit;
        self.set_command_list();
        self.update_hp_panel();
        match self.event {
            0 => {
                self.selected = -1;
                self.snap = true;
                self.selected = self.pick_units_at(self.cursor);
                self.open_command_menu();
            }
            1 => {
                self.mode = UiMode::MeleeAttack;
                if let Some(unit) = usize::try_from(self.attacker)
                    .ok()
                    .and_then(|slot| self.units.get_mut(slot))
                {
                    unit.melee_step = MeleeStep::Swing;
                }
                self.level = 1;
            }
            _ => {
                self.mode = UiMode::Field;
                self.event = 0;
                self.level = 2;
                self.busy = false;
            }
        }
    }

    /// Shakes the cursor, then scrolls back to it.
    fn scroll_to_cursor(&mut self) {
        if self.cursor_shake != 0 {
            let shake = -0x20 - (((self.cursor_shake >> 2) % 3) as i16);
            self.hud.set_position(10, [-8, shake]);
            return;
        }
        let speed = self.advance_scroll_speed();
        for _ in 0..speed {
            if self.target_icon == TargetIcon::Itself {
                self.mode = UiMode::Field;
            } else {
                self.step_scroll_path();
            }
            if self.mode == UiMode::Field {
                self.fade_to(MapFade::Normal);
                self.busy = false;
                self.selected = -1;
                self.snap = true;
                self.selected = self.pick_units_at(self.cursor);
                self.update_hp_panel();
                return;
            }
        }
    }

    /// Fades the map in, slides the banner in battle and scrolls down to the
    /// start view.
    fn update_intro(&mut self) {
        self.busy = true;
        if self.event_timer == 0 {
            if self.fade.brightness < 0x80 {
                self.fade.brightness += self.fade.intro_step;
                self.fade.intro_step += 2;
                if self.fade.brightness > 0x80 {
                    self.fade.brightness = 0x80;
                }
            } else {
                self.fade.brightness = 0x80;
                self.fade_to(MapFade::Normal);
                self.event_timer += 1;
            }
        } else if self.event_timer == 1 {
            if self.setup == Setup::Preparation {
                self.event_timer = 2;
            } else {
                self.banner -= 2;
                if self.banner == -0x18 {
                    self.event_timer = 2;
                }
            }
        } else {
            let mut cursor = self.cursor;
            for _ in 0..3 {
                self.move_cursor_and_scroll(DOWN, &mut cursor);
            }
            self.cursor = cursor;
            if self.scroll[1] > INTRO_END {
                self.mode = UiMode::Field;
                self.busy = false;
            }
        }
    }

    /// Runs the pause menu: start resumes or restarts with a changed battle,
    /// triangle returns to the preparation and cross changes the battle.
    fn update_pause(&mut self) {
        self.busy = true;
        if self.pad & DIRECTIONS != 0 {
            for _ in 0..4 {
                self.scroll_view(self.pad);
            }
            if self.pad & SQUARE != 0 {
                for _ in 0..4 {
                    self.scroll_view(self.pad);
                }
            }
        }
        if self.pressed & START != 0 {
            self.play_sound(1, 4);
            if self.battle == self.pause_battle || self.pause_toggle {
                self.mode = UiMode::Field;
                self.busy = false;
                self.pause_toggle = !self.pause_toggle;
                self.fade_to(MapFade::Normal);
                self.update_unit_counts();
                self.selected = -1;
                self.snap = true;
                self.cursor = [
                    self.pause_cursor[0] + self.scroll[0],
                    self.pause_cursor[1] + self.scroll[1],
                ];
            } else {
                self.phase = Phase::Restart;
            }
        }
        if self.pressed & TRIANGLE != 0 {
            self.play_sound(1, 4);
            self.phase = Phase::ToggleSetup;
        }
        if self.pressed & CROSS != 0 {
            self.play_sound(1, 4);
            self.battle = if self.battle >= 6 { 0 } else { self.battle + 1 };
            self.update_unit_counts();
        }
    }

    /// Runs the start prompt of the preparation: "Yes" ends the preparation.
    fn update_start_prompt(&mut self) {
        if self.pressed & CIRCLE != 0 {
            if self.menu_y == 0 {
                self.play_sound(1, 4);
                self.phase = Phase::StartBattle;
            } else {
                self.close_start_prompt();
            }
        }
        if self.pressed & CROSS != 0 {
            self.close_start_prompt();
        }
        if self.pressed & UP != 0 {
            self.play_sound(1, 4);
            self.menu_y -= 0x10;
            if self.menu_y < 0 {
                self.menu_y = 0x10;
            }
        }
        if self.pressed & DOWN != 0 {
            self.play_sound(1, 4);
            self.menu_y += 0x10;
            if self.menu_y > 0x10 {
                self.menu_y = 0;
            }
        }
        self.hud
            .set_y(6, self.scroll[1] + 0x4c + START_PROMPT_SHIFT + self.menu_y);
    }

    /// Closes the start prompt.
    fn close_start_prompt(&mut self) {
        self.play_sound(4, 4);
        self.mode = UiMode::Field;
        self.busy = false;
        self.fade_to(MapFade::Normal);
        self.queued_message = 0xc;
    }

    /// Counts the defeat screen; the phase becomes `4` after 600 ticks or
    /// when the banner rests and circle or cross is pressed.
    fn update_defeat_screen(&mut self) {
        self.event_timer += 1;
        let mut done = self.event_timer > DEFEAT_TICKS;
        self.banner += 1;
        if self.banner > 0x3f {
            self.banner = 0x40;
            if self.pressed & (CIRCLE | CROSS) != 0 {
                done = true;
            }
        }
        if done {
            self.phase = Phase::Defeat;
        }
    }

    /// Counts the victory screen; the phase becomes [`Phase::Victory`] after `0x168` ticks.
    fn update_victory_screen(&mut self) {
        if self.event_timer < VICTORY_TICKS {
            self.event_timer += 1;
            self.banner += 1;
            if self.banner > 0x3f {
                self.banner = 0x40;
            }
        } else {
            self.phase = Phase::Victory;
        }
    }

    /// Shows the help image; select returns to the battle view.
    fn update_help(&mut self) {
        self.busy = true;
        if self.pressed & SELECT != 0 {
            self.play_sound(1, 4);
            self.scroll = self.help_scroll;
            self.mode = UiMode::Field;
            self.busy = false;
        }
    }

    /// Advances the event message timer; at its end the event closes.
    pub(crate) fn advance_event(&mut self) {
        if self.event == 0 {
            return;
        }
        if !self.busy {
            self.busy = true;
            self.fade_to(MapFade::Dim);
        }
        self.event_timer += 1;
        if self.event_timer >= EVENT_TICKS {
            self.event = 0;
            self.busy = false;
            self.fade_to(MapFade::Normal);
            self.refresh_info_of_selected();
        }
    }

    /// Starts an event message about a unit: the banner shows the message,
    /// the sounds stop and the map dims.
    pub(crate) fn start_event(&mut self, message: u16, slot: usize) {
        self.event = message + 1;
        self.event_timer = 0;
        self.event_unit = slot as i16;
        self.queued_message = message as i16;
        let kind = self.units.get(slot).map(|unit| unit.kind);
        self.set_info_unit(kind.as_ref(), slot as i16);
        self.play_sound(2, 1);
        for channel in 2..=4 {
            self.play_sound(0, channel);
        }
        self.busy = true;
        self.event_timer = 0;
        self.banner = -0x20;
        self.fade_to(MapFade::Dim);
        self.mode = UiMode::Banner;
    }

    /// Refreshes the info box from the selected unit.
    fn refresh_info_of_selected(&mut self) {
        let kind = self.selected_unit().map(|unit| unit.kind);
        self.set_info_unit(kind.as_ref(), self.selected);
    }

    /// Starts a fade of the map to normal, dim or dark brightness.
    ///
    /// The map brightness follows the fade mode at once; the fade itself
    /// only moves the brightness value that the intro and the HUD read.
    pub(crate) fn fade_to(&mut self, target: MapFade) {
        self.fade.mode = target;
    }

    /// Advances the brightness value of the running fade.
    ///
    /// A fade completes only after two buffer flips, and the 640 by 480
    /// renderer never flips the flag the test reads, so the fade mode stays
    /// set until the next fade starts. Fades to dim compare against the mode
    /// before the fade, which stays `0`, and leave the value unchanged.
    pub(crate) fn update_fade(&mut self) {
        match self.fade.mode {
            MapFade::Normal if self.fade.brightness < 0x80 => self.fade.brightness += 0x10,
            MapFade::Dark if self.fade.brightness >= 0x31 => self.fade.brightness -= 0x10,
            _ => {}
        }
    }
}
