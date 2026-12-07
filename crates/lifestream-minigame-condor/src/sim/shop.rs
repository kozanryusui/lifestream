//! Runs the shop wheel, the purchase, the facing of shooters and the unit
//! commands.
//!
//! The shop places the purchasable types on a wheel of shop model slots
//! (`52..`) and three enemy models (slots `64..=66`) that show the strengths
//! of the chosen type. Left and right spin the wheel to the next type;
//! circle buys the type at the cursor.
//!
//! # Coordinate space
//!
//! Wheel models stand in the shop view: walk X and Z on a circle of radius
//! `0x8c` around the view axis, angles `0x1000` per turn.

use super::{
    geometry::polar_step,
    group::GroupChoice,
    group::GroupPurpose,
    input::{CIRCLE, CROSS, LEFT, RIGHT},
    unit::{MeleeStep, SlotRange, Spawn, UnitState, MAP_HEIGHT},
    CondorSim, MapFade, Setup, TargetIcon, UiMode,
};

use lifestream_formats::minigame::condor::UnitKind;
use rand::rngs::SmallRng;

/// First shop model slot.
pub(crate) const WHEEL_SLOT: usize = 0x34;
/// Slots of the enemy models: Barbarian, Beast and Wyvern.
pub(crate) const STRENGTH_SLOTS: [usize; 3] = [0x40, 0x41, 0x42];
const WHEEL_RADIUS: i32 = 0x8c;
/// Spin speed in angle units per tick.
const SPIN: i32 = 0x30;

/// Holds the shop state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shop {
    /// Purchasable types.
    pub types: Vec<UnitKind>,
    /// Angle per wheel slot.
    pub step: i32,
    /// First list index on the wheel; resets keep it at `0`.
    pub start: usize,
    /// Wheel slot at the front.
    pub current: usize,
    /// Wheel angle.
    pub angle: i32,
    /// Spin per tick; `0` at rest.
    pub spin: i32,
    /// Spin of the wheel models about their own axis.
    pub model_spin: i16,
    /// Spin of the enemy models.
    pub strength_spin: i16,
    /// Row of the strength table: type minus one for types `2..=4`.
    pub strength_row: u8,
    /// Shop view rotation about X, Y and Z.
    pub view_rotation: [i16; 3],
    /// Shop view depth.
    pub view_depth: i32,
    /// Slot of the last purchase.
    pub bought: usize,
    /// Range of the bought shooter for the facing markers.
    pub facing_range: u8,
    /// Facing angle `0..=0x400`.
    pub facing: i32,
    /// Heading before a turn command.
    pub saved_heading: u16,
}

impl CondorSim {
    /// Opens the shop at the cursor; returns `true` when the first wheel
    /// model finds no place.
    pub(crate) fn open_shop(&mut self, rng: &mut SmallRng) -> bool {
        let mut types = vec![
            UnitKind::Fighter,
            UnitKind::Attacker,
            UnitKind::Defender,
            UnitKind::Shooter,
            UnitKind::Repairer,
            UnitKind::Worker,
            UnitKind::Stoner,
        ];
        if self.unlocks.tristoner {
            types.push(UnitKind::Tristoner);
        }
        types.push(UnitKind::Catapult);
        if self.unlocks.fire_catapult {
            types.push(UnitKind::FireCatapult);
        }
        // The wheel divides its full turn of 0x1000 angle units among the
        // slots, truncated: 0x200, 0x1c7 or 0x199.
        self.shop.step = 0x1000 / types.len() as i32;
        self.shop.types = types;
        self.busy = true;
        self.fade_to(MapFade::Dim);
        self.shop.current = 0;
        self.shop.angle = 0;
        self.shop.spin = 0;
        self.shop.strength_spin = 0;
        self.shop.model_spin = 0;
        self.shop.strength_row = 0;
        self.shop.view_rotation = [0xb8, 0, 0];
        let position = [self.cursor[0], MAP_HEIGHT - self.cursor[1]];
        let count = self.shop.types.len();
        let first = self
            .shop
            .types
            .get(self.shop.start)
            .cloned()
            .unwrap_or(UnitKind::Fighter);
        if !self.init_unit(WHEEL_SLOT, &Spawn::at(first, position), true, rng) {
            self.play_sound(3, 4);
            if let Some(unit) = self.units.get_mut(WHEEL_SLOT) {
                unit.flags = 0;
            }
            return true;
        }
        self.play_sound(1, 4);
        let depth = self.units.get(WHEEL_SLOT).map_or(0, |unit| unit.walk[2]);
        self.shop.view_depth = i32::from(depth) - 0x118;
        self.prepare_wheel_model(WHEEL_SLOT, 0);
        self.mode = UiMode::Shop;
        self.set_info_unit(Some(&first), self.shop.bought as i16 + 1);
        self.set_stats_panel(&first);
        for index in 1..count {
            let kind = self
                .shop
                .types
                .get((index + self.shop.start) % count)
                .cloned()
                .unwrap_or(UnitKind::Fighter);
            self.init_unit(WHEEL_SLOT + index, &Spawn::at(kind, position), false, rng);
            self.prepare_wheel_model(WHEEL_SLOT + index, index);
        }
        let scale = i32::from(self.focal) / i32::from(self.depth_divisor);
        for (slot, kind, position) in [
            (STRENGTH_SLOTS[2], UnitKind::Wyvern, [0xc, 0x18]),
            (STRENGTH_SLOTS[1], UnitKind::Beast, [0x22, 0x18]),
            (STRENGTH_SLOTS[0], UnitKind::Barbarian, [0x38, 0x18]),
        ] {
            self.init_unit(
                slot,
                &Spawn::at(kind, [self.cursor[0], MAP_HEIGHT - self.cursor[1]]),
                false,
                rng,
            );
            if let Some(unit) = self.units.get_mut(slot) {
                unit.walk = [position[0], position[1], -0x40];
                unit.scale = [scale; 3];
                unit.step = [0; 3];
                unit.rotation = [0; 3];
                unit.frame = 0;
            }
        }
        self.mode = UiMode::Shop;
        false
    }

    /// Places a wheel model on the wheel at its index.
    fn prepare_wheel_model(&mut self, slot: usize, index: usize) {
        let angle = (-(self.shop.step * index as i32)) & 0xfff;
        let offset = polar_step(angle as u16, WHEEL_RADIUS);
        if let Some(unit) = self.units.get_mut(slot) {
            unit.step = [0; 3];
            unit.rotation = [0; 3];
            unit.frame = 0;
            unit.walk = [offset[0] as i16, 0, (-offset[1]) as i16];
        }
    }

    /// Returns the wheel slot of a wheel angle.
    fn wheel_slot_of(&self, angle: i32) -> usize {
        let angle = angle & 0xfff;
        let slot = if angle == 0 || self.shop.step == 0 {
            0
        } else {
            (angle / self.shop.step) as usize
        };
        if slot == self.shop.types.len() {
            0
        } else {
            slot
        }
    }

    /// Runs the shop wheel of [`UiMode::Shop`].
    pub(crate) fn update_shop(&mut self, rng: &mut SmallRng) {
        self.shop.model_spin = self.shop.model_spin.wrapping_add(0x20);
        self.shop.strength_spin = self.shop.strength_spin.wrapping_add(0x10);
        let count = self.shop.types.len();
        for index in 0..count {
            if let Some(unit) = self.units.get_mut(WHEEL_SLOT + index) {
                unit.rotation[1] = self.shop.model_spin;
            }
        }
        for slot in STRENGTH_SLOTS {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.rotation[1] = self.shop.strength_spin.wrapping_neg();
            }
        }
        if self.pad & LEFT != 0 {
            self.shop.spin = -SPIN;
        }
        if self.pad & RIGHT != 0 {
            self.shop.spin = SPIN;
        }
        if self.shop.spin != 0 {
            let spin = self.shop.spin;
            if self.pad & (LEFT | RIGHT) == 0 {
                let angle = self.shop.angle & 0xfff;
                let from = self.wheel_slot_of(angle);
                let to = self.wheel_slot_of(angle + spin);
                if spin < 1 {
                    if from == to {
                        self.turn_wheel(spin);
                    } else {
                        if from == 0 {
                            self.shop.angle = 0;
                            self.shop.view_rotation[1] = 0;
                        } else {
                            let rest = angle % self.shop.step.max(1);
                            self.turn_wheel(-rest);
                        }
                        self.shop.spin = 0;
                    }
                } else {
                    let mut turn = spin;
                    if from != to {
                        self.shop.spin = 0;
                        turn = (from as i32 + 1) * self.shop.step - angle;
                    }
                    self.turn_wheel(turn);
                }
            } else {
                self.turn_wheel(spin);
            }
        }
        let mut index = self.wheel_slot_of(self.shop.angle);
        if index != self.shop.current {
            self.shop.current = index;
            self.play_sound(1, 1);
            index = (index + self.shop.start) % count.max(1);
            let kind = self
                .shop
                .types
                .get(index)
                .cloned()
                .unwrap_or(UnitKind::Fighter);
            self.set_info_unit(Some(&kind), self.shop.bought as i16 + 1);
            self.set_stats_panel(&kind);
        }
        let kind = self
            .shop
            .types
            .get(index)
            .cloned()
            .unwrap_or(UnitKind::Fighter);
        if self.pad & (LEFT | RIGHT) == 0 {
            if let Some(unit) = self.units.get_mut(WHEEL_SLOT + index) {
                unit.rotation[1] = 0;
            }
            // The strength row shows the enemy that prefers the unit.
            self.shop.strength_row = match kind {
                UnitKind::Attacker => 1,
                UnitKind::Defender => 2,
                UnitKind::Shooter => 3,
                _ => 0,
            };
        } else {
            self.shop.strength_row = 0;
        }
        if self.pressed & CIRCLE != 0 {
            if self.gil < self.price {
                self.play_sound(3, 4);
            } else {
                self.clear_shop();
                self.buy_unit(kind, rng);
                self.update_unit_counts();
            }
        }
        if self.pressed & CROSS != 0 {
            self.play_sound(4, 4);
            self.clear_shop();
            self.fade_to(MapFade::Normal);
            self.busy = false;
            self.mode = UiMode::Field;
        }
    }

    /// Turns the wheel and the shop view by an angle.
    fn turn_wheel(&mut self, turn: i32) {
        self.shop.angle += turn;
        self.shop.view_rotation[1] = self.shop.view_rotation[1].wrapping_add(turn as i16);
    }

    /// Clears the wheel models; the preparation queues its message again.
    fn clear_shop(&mut self) {
        for index in 0..self.shop.types.len() {
            if let Some(unit) = self.units.get_mut(WHEEL_SLOT + index) {
                unit.flags = 0;
            }
        }
        if self.setup == Setup::Preparation {
            self.queued_message = 0xc;
        }
    }

    /// Buys a unit type at the cursor; shooters then choose their facing.
    fn buy_unit(&mut self, kind: UnitKind, rng: &mut SmallRng) {
        let Some(slot) = self.free_slot(SlotRange::Players.slots()) else {
            self.fade_to(MapFade::Normal);
            self.busy = false;
            self.mode = UiMode::Field;
            return;
        };
        self.mode = UiMode::Facing;
        self.shop.bought = slot;
        let position = [self.cursor[0], MAP_HEIGHT - self.cursor[1]];
        if !self.init_unit(slot, &Spawn::at(kind, position), false, rng) {
            self.play_sound(3, 4);
            if let Some(unit) = self.units.get_mut(slot) {
                unit.flags = 0;
            }
            self.mode = UiMode::Field;
            return;
        }
        self.play_sound(1, 4);
        self.gil -= self.price;
        if let Some(unit) = self.units.get_mut(slot) {
            unit.step[0] = 0;
            unit.step[1] = 0;
        }
        self.units_alive += 1;
        self.assign_serial(slot);
        self.selected = slot as i16;
        self.update_hp_panel();
        if self.units.get(slot).is_some_and(|unit| unit.class.throws()) {
            self.mode = UiMode::Facing;
            self.shop.facing_range = self.units.get(slot).map_or(0, |unit| unit.range);
            self.shop.facing = 0x200;
            self.shop.current = 0;
        } else {
            self.fade_to(MapFade::Normal);
            self.busy = false;
            self.clear_shop();
            self.mode = UiMode::Field;
        }
    }

    /// Turns the facing of the selected unit by left and right within
    /// `-0x200..=0x200` of up.
    fn turn_facing(&mut self) {
        if self.pad & LEFT != 0 {
            self.shop.facing = (self.shop.facing + 0x20).min(0x400);
        }
        if self.pad & RIGHT != 0 {
            self.shop.facing = (self.shop.facing - 0x20).max(0);
        }
        let heading = (self.shop.facing - 0x200) as u16;
        if let Some(unit) = usize::try_from(self.selected)
            .ok()
            .and_then(|slot| self.units.get_mut(slot))
        {
            unit.heading = heading;
            unit.draw_heading = heading;
        }
    }

    /// Runs the facing of a bought shooter: circle keeps it, cross refunds
    /// the unit.
    pub(crate) fn update_facing(&mut self) {
        self.turn_facing();
        if self.pressed & CIRCLE != 0 {
            self.play_sound(1, 4);
            self.fade_to(MapFade::Normal);
            self.mode = UiMode::Field;
            self.busy = false;
        }
        if self.pressed & CROSS != 0 {
            self.play_sound(4, 4);
            self.fade_to(MapFade::Normal);
            self.mode = UiMode::Field;
            self.busy = false;
            self.gil += self.price;
            let slot = usize::try_from(self.selected).unwrap_or(0);
            let kind = self.units.get(slot).map(|unit| unit.kind.index());
            if let Some(unit) = self.units.get_mut(slot) {
                unit.flags = 0;
            }
            self.units_alive -= 1;
            if let Some(serial) = kind.and_then(|kind| self.serials.get_mut(kind)) {
                *serial = serial.wrapping_sub(1);
                if *serial == 0 {
                    *serial = 99;
                }
            }
            self.update_unit_counts();
        }
    }

    /// Runs the turn command of [`UiMode::Turn`]: circle keeps the heading and
    /// the throw distance, cross restores the heading.
    pub(crate) fn update_turn(&mut self) {
        self.turn_facing();
        let slot = usize::try_from(self.selected).unwrap_or(0);
        if self.pressed & CIRCLE != 0 {
            self.play_sound(1, 4);
            self.fade_to(MapFade::Normal);
            self.mode = UiMode::Field;
            self.busy = false;
            let range = self.shop.facing_range;
            if let Some(unit) = self.units.get_mut(slot) {
                unit.range = range;
            }
            self.close_command_menu();
        }
        if self.pressed & CROSS != 0 {
            self.play_sound(4, 4);
            self.fade_to(MapFade::Normal);
            self.mode = UiMode::Field;
            self.busy = false;
            let heading = self.shop.saved_heading;
            if let Some(unit) = self.units.get_mut(slot) {
                unit.heading = heading;
                unit.draw_heading = heading;
            }
            self.close_command_menu();
        }
    }

    /// Runs the command of the chosen command menu row.
    pub(crate) fn run_command(&mut self) {
        if self.menu_rows == 0 {
            self.menu[0] = 7;
        }
        let command = match self.menu_row {
            1 => self.menu[1],
            2 => self.menu[2],
            _ => self.menu[0],
        };
        let slot = usize::try_from(self.selected).unwrap_or(0);
        match command {
            0 => {
                let placed = self
                    .units
                    .get(slot)
                    .is_some_and(|unit| unit.path & 0x80 != 0);
                if placed {
                    self.play_sound(3, 4);
                } else {
                    if let Some(unit) = self.units.get_mut(slot) {
                        unit.state = UnitState::PlaceBomb;
                        unit.heading = 0;
                        unit.destination = [0; 2];
                        unit.step[0] = 0;
                        unit.step[1] = 0;
                    }
                    self.close_command_menu();
                }
            }
            2 => {
                self.dismiss_selected();
                self.close_command_menu();
            }
            3 => {
                self.level = 3;
                self.target = self.cursor;
                self.target_icon = TargetIcon::Ground;
            }
            5 => {
                let Some(unit) = self.units.get(slot) else {
                    return;
                };
                self.shop.saved_heading = unit.draw_heading;
                self.shop.current = 0;
                self.shop.facing = i32::from(unit.draw_heading.wrapping_add(0x200) & 0xfff);
                self.shop.facing_range = unit.range;
                self.mode = UiMode::Turn;
            }
            _ => self.close_command_menu(),
        }
    }

    /// Marks the selected unit dead: the dismiss command.
    fn dismiss_selected(&mut self) {
        let slot = usize::try_from(self.selected).unwrap_or(0);
        if let Some(unit) = self.units.get_mut(slot) {
            unit.death = 0xff;
        }
        self.units_alive -= 1;
        self.update_unit_counts();
    }

    /// Applies the target command of command level `3` by the target icon;
    /// returns whether a group select started, which completes the order at
    /// its end.
    pub(crate) fn apply_target_command(&mut self) -> bool {
        if self.menu_rows == 0 {
            self.menu[0] = 7;
        }
        let command = match self.menu_row {
            1 => self.menu[1],
            2 => self.menu[2],
            _ => self.menu[0],
        };
        if command != 3 {
            return false;
        }
        let slot = usize::try_from(self.selected).unwrap_or(0);
        let icon = self.target_icon;
        if icon.picks_unit() {
            self.pick_units_at(self.target);
            if self.group.len() > 1 {
                self.start_group_select(GroupPurpose::Order { slot, icon });
                return true;
            }
        }
        self.finish_order(slot, icon);
        false
    }

    /// Gives a unit the order of a target icon: attack, repair, move or stop.
    ///
    /// A group select that the player left with cross gives no order.
    pub(crate) fn finish_order(&mut self, slot: usize, icon: TargetIcon) {
        if icon.picks_unit() && self.group_result == Some(GroupChoice::Cross) {
            return;
        }
        let target_unit = self.target_unit as u8;
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        match icon {
            TargetIcon::Enemy => {
                unit.state = UnitState::Attack;
                unit.requests = 3;
                unit.order_target = target_unit;
            }
            TargetIcon::Ally => {
                unit.state = UnitState::Repair;
                unit.requests = 5;
                unit.order_target = target_unit;
            }
            TargetIcon::Ground => {
                unit.state = UnitState::Move;
                unit.requests = 1;
            }
            TargetIcon::Itself => {
                unit.state = UnitState::Stop;
                unit.requests = 0;
                unit.destination = [0; 2];
                unit.order_target = 0xff;
                return;
            }
        }
        self.aim_at_target_cursor(slot);
        if icon == TargetIcon::Ground {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.flags &= 0xd3;
                unit.melee_target = 0xff;
                unit.melee_step = MeleeStep::Wait;
                unit.cooldown = 0;
                unit.order_target = 0xff;
            }
        }
    }
}
