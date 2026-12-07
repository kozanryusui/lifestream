//! Runs the group select: the units under a cursor spread into a grid, the
//! player picks one, and the units return.
//!
//! The selection runs as [`UiMode::Group`] over several ticks. During it the
//! units only animate. At its end the purpose decides what follows: a pick
//! of the cursor opens the command menu of the chosen unit, a pick of the
//! target cursor completes the pending order.
//!
//! # Coordinate space
//!
//! The grid uses walk coordinates; the frame around it uses map pixels.

use super::{
    geometry::line_step,
    input::{CIRCLE, CROSS, LEFT, RIGHT},
    CondorSim, GroupEntry, MapFade, TargetIcon, UiMode,
};

use std::mem;

/// Grid spacing in pixels.
const CELL: i16 = 0x20;

/// Names what follows a group select.
#[derive(Debug, Clone, Default)]
pub(crate) enum GroupPurpose {
    /// Selection with the cursor.
    #[default]
    Select,
    /// Target of an order of `slot` with a target icon.
    Order {
        /// Ordered unit slot.
        slot: usize,
        /// Target icon.
        icon: TargetIcon,
    },
}

/// Names the step of the group select.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GroupStep {
    /// No group select runs.
    #[default]
    Idle,
    /// The entries spread out.
    Spread,
    /// The player chooses an entry.
    Choose,
    /// The entries slide back.
    Return,
}

/// Names how the player left the group select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupChoice {
    /// Circle chose the entry.
    Circle,
    /// Cross left without a choice.
    Cross,
}

impl CondorSim {
    /// Starts the group select of the units in [`CondorSim::group`].
    pub(crate) fn start_group_select(&mut self, purpose: GroupPurpose) {
        let count = self.group.len() as i16;
        self.group_purpose = purpose;
        self.group_result = None;
        self.group_index = 0;
        self.group_state = GroupStep::Spread;
        let (left, width, height) = if count < 8 {
            if count & 1 == 0 {
                ((count / 2) * CELL - 0x10, count * CELL + 0x10, 0x30)
            } else {
                ((count / 2) * CELL, count * CELL + 0x20, 0x30)
            }
        } else {
            (0x60, 0x100, (count / 7 + 1) * CELL + 0x10)
        };
        let mut anchor = if self.level == 3 {
            self.target
        } else {
            self.cursor
        };
        if anchor[0] - self.scroll[0] - left < 0x41 {
            anchor[0] = self.scroll[0] + 0x40 + left;
        } else if anchor[0] + width - self.scroll[0] - left > 0x10f {
            anchor[0] = self.scroll[0] - width + 0x138 + left;
        }
        let start_x = anchor[0] - 0x100 - left;
        let mut grid = [start_x, anchor[1] - 0x1f0];
        self.group_frame = ([anchor[0] - left - 0x10, anchor[1] - 0x10], [width, height]);
        self.group_entries.clear();
        for (index, slot) in self.group.clone().into_iter().enumerate() {
            if slot as i16 == self.selected {
                self.group_index = index;
            }
            let Some(unit) = self.units.get_mut(slot) else {
                continue;
            };
            let step = line_step(
                unit.map(),
                [i32::from(grid[0]) + 0x100, i32::from(grid[1]) + 0x200],
            );
            self.group_entries.push(GroupEntry {
                position: [unit.walk[0], unit.walk[1]],
                origin: unit.walk,
                grid,
                slot,
                rotation: unit.rotation[1],
                heading: unit.heading,
                step: [step[0] as i16, step[1] as i16],
                fraction: [0; 2],
            });
            unit.walk[2] = self.focal - 0x50;
            unit.rotation[1] = 0;
            // The row breaks after the seventh entry without a column step
            // and after the fourteenth entry with one.
            if index == 6 {
                grid[1] += CELL;
                grid[0] = start_x;
            } else {
                grid[0] += CELL;
                if index == 0xd {
                    grid[1] += CELL;
                    grid[0] = start_x;
                }
            }
        }
        self.mode = UiMode::Group;
        self.busy = true;
        self.fade_to(MapFade::Dim);
        self.group_previous = self.selected;
        self.select_group_entry();
    }

    /// Selects the unit of the chosen entry and shows it in the panels.
    fn select_group_entry(&mut self) {
        let slot = self
            .group_entries
            .get(self.group_index)
            .map_or(-1, |entry| entry.slot as i16);
        self.selected = slot;
        let kind = self.selected_unit().map(|unit| unit.kind);
        self.set_info_unit(kind.as_ref(), slot);
        self.update_hp_panel();
    }

    /// Runs a tick of the group select.
    pub(crate) fn update_group_select(&mut self) {
        let state = self.group_state;
        match state {
            GroupStep::Spread => {
                if self.slide_group() {
                    self.group_state = GroupStep::Choose;
                }
            }
            GroupStep::Choose => self.choose_group_entry(),
            GroupStep::Return if self.slide_group() => self.end_group_select(),
            GroupStep::Return | GroupStep::Idle => {}
        }
    }

    /// Slides the entries up to 8 pixels toward their goal and moves the
    /// units along; returns whether all entries arrived.
    fn slide_group(&mut self) -> bool {
        let mut moving = 0;
        for index in 0..self.group_entries.len() {
            let Some(entry) = self.group_entries.get_mut(index) else {
                continue;
            };
            if entry.step == [0, 0] {
                continue;
            }
            moving += 1;
            for _ in 0..8 {
                for axis in 0..2 {
                    if entry.position[axis] == entry.grid[axis] {
                        entry.step[axis] = 0;
                        continue;
                    }
                    let sum = u16::from(entry.fraction[axis]).wrapping_add(entry.step[axis] as u16);
                    entry.fraction[axis] = sum as u8;
                    let mut carry = sum >> 8;
                    if carry != 0 {
                        if carry > 0x7f {
                            carry |= 0xff00;
                        }
                        entry.position[axis] = entry.position[axis].wrapping_add(carry as i16);
                    }
                }
            }
            let (slot, position) = (entry.slot, entry.position);
            if let Some(unit) = self.units.get_mut(slot) {
                unit.walk[0] = position[0];
                unit.walk[1] = position[1];
            }
        }
        moving == 0
    }

    /// Cycles the entries with left and right; circle picks, cross keeps the
    /// previous selection. Both send the units back.
    fn choose_group_entry(&mut self) {
        let count = self.group_entries.len().max(1);
        if self.repeat & RIGHT != 0 {
            self.play_sound(1, 4);
            self.group_index = (self.group_index + 1) % count;
            self.select_group_entry();
        }
        if self.repeat & LEFT != 0 {
            self.play_sound(1, 4);
            self.group_index = (self.group_index + count - 1) % count;
            self.select_group_entry();
        }
        if self.pressed & (CIRCLE | CROSS) == 0 {
            return;
        }
        if self.pressed & CIRCLE == 0 {
            self.group_result = Some(GroupChoice::Cross);
            self.play_sound(4, 4);
        } else {
            self.group_result = Some(GroupChoice::Circle);
            self.play_sound(1, 4);
        }
        for index in 0..self.group_entries.len() {
            let Some(entry) = self.group_entries.get(index).cloned() else {
                continue;
            };
            let Some(unit) = self.units.get_mut(entry.slot) else {
                continue;
            };
            let step = line_step(
                [i32::from(unit.walk[0]), i32::from(unit.walk[1])],
                [i32::from(entry.origin[0]), i32::from(entry.origin[1])],
            );
            unit.walk[2] = entry.origin[2];
            if let Some(entry) = self.group_entries.get_mut(index) {
                entry.step = [step[0] as i16, step[1] as i16];
                entry.fraction = [0; 2];
                entry.grid = [entry.origin[0], entry.origin[1]];
            }
        }
        self.group_state = GroupStep::Return;
    }

    /// Restores the units and runs the purpose of the group select.
    fn end_group_select(&mut self) {
        for entry in self.group_entries.clone() {
            if let Some(unit) = self.units.get_mut(entry.slot) {
                unit.walk = entry.origin;
                unit.rotation[1] = entry.rotation;
                unit.heading = entry.heading;
            }
        }
        if self.group_result == Some(GroupChoice::Circle) {
            self.selected = self
                .group_entries
                .get(self.group_index)
                .map_or(-1, |entry| entry.slot as i16);
        } else {
            self.selected = self.group_previous;
        }
        let kind = self.selected_unit().map(|unit| unit.kind);
        self.set_info_unit(kind.as_ref(), self.selected);
        self.update_hp_panel();
        self.mode = UiMode::Field;
        self.busy = false;
        self.group_state = GroupStep::Idle;
        if self.level == 1 {
            let player = self.selected_unit().is_some_and(|unit| !unit.enemy());
            if self.group_result == Some(GroupChoice::Circle) && player {
                self.open_command_menu();
            } else {
                self.fade_to(MapFade::Normal);
            }
        }
        if self.level == 3 {
            if self.group_result == Some(GroupChoice::Circle) {
                self.target_unit = self.selected;
            }
            self.selected = self.group_previous;
        }
        if let GroupPurpose::Order { slot, icon } = mem::take(&mut self.group_purpose) {
            self.finish_order(slot, icon);
            self.continue_target_confirm();
        }
    }
}
