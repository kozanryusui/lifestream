//! Moves units on the walkmesh: steps, triangle changes, slides along the
//! border and arrival at the destination.
//!
//! A unit moves a step of its step vector per action. When the step
//! leaves its triangle the unit enters a neighbor; without one it slides
//! along the border edge or tries side headings from the position of the
//! action start.
//!
//! # Coordinate space
//!
//! Step vectors use map pixels in 1/256 pixels; triangle tests use walk
//! coordinates.

use super::{
    geometry::{self, angle_to_step, line_step, step_to_angle},
    unit::{self, Unit, UnitState, SLIDING},
    CondorSim,
};

/// Headings that a blocked unit tries in order.
const SIDE_STEPS: [i16; 6] = [-0x80, 0x80, -0x420, 0x420, -0x720, 0x720];

impl CondorSim {
    /// Moves a unit a step toward its destination and tests melee contacts.
    pub(crate) fn move_and_engage(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        if unit.destination != [0, 0] && unit.step[..2] != [0, 0] {
            self.move_unit_step(slot);
            self.move_on_walkmesh(slot);
        }
        if self.units.get(slot).is_some_and(Unit::melee) {
            self.test_engagement(slot);
        }
    }

    /// Moves a unit by its step vector with 8-bit fractions.
    pub(crate) fn move_unit_step(&mut self, slot: usize) {
        if let Some(unit) = self.units.get_mut(slot) {
            step_unit(unit);
        }
    }

    /// Keeps a moved unit on the walkmesh: it changes triangles, slides
    /// along a border or stops at its destination.
    pub(crate) fn move_on_walkmesh(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        let current = usize::from(unit.triangle);
        let inside = self
            .walkmesh
            .get(current)
            .is_some_and(|triangle| geometry::inside(triangle, unit::walk(unit)));
        if unit.flags & SLIDING == 0 {
            if !inside {
                self.change_triangle(slot);
            }
        } else if inside {
            self.retarget_after_slide(slot);
            self.move_unit_step(slot);
            if self.change_triangle(slot) {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.flags &= !SLIDING;
                }
            }
        } else {
            self.change_triangle(slot);
        }
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        if unit.destination[0] as i16 == unit.position[0] {
            unit.step[0] = 0;
        }
        if unit.destination[1] as i16 == unit.position[1] {
            unit.step[1] = 0;
        }
        if unit.step[0] != 0 || unit.step[1] != 0 {
            return;
        }
        unit.destination = [0; 2];
        if !unit.enemy() {
            unit.state = UnitState::idle(&unit.class);
            unit.requests &= !1;
            unit.step = [0; 3];
            if self.selected == -1 {
                self.selected = slot as i16;
                self.update_hp_panel();
                self.selected = -1;
            }
            self.start_event(3, slot);
        } else {
            let mut unit = unit.clone();
            self.next_path_node(&mut unit);
            if let Some(target) = self.units.get_mut(slot) {
                *target = unit;
            }
        }
    }

    /// Moves a unit into a neighbor triangle or slides it; returns whether a
    /// triangle holds the new position.
    fn change_triangle(&mut self, slot: usize) -> bool {
        match self.near_triangle(slot) {
            Some(triangle) => {
                self.enter_triangle(slot, triangle);
                true
            }
            None => {
                self.slide_unit(slot);
                false
            }
        }
    }

    /// Returns the triangle near a unit that holds its walk position.
    pub(crate) fn near_triangle(&self, slot: usize) -> Option<usize> {
        let unit = self.units.get(slot)?;
        geometry::find_near_triangle(&self.walkmesh, usize::from(unit.triangle), unit::walk(unit))
    }

    /// Moves a unit into a triangle and takes its tilt.
    pub(crate) fn enter_triangle(&mut self, slot: usize, triangle: usize) {
        let Some(mut unit) = self.units.get(slot).cloned() else {
            return;
        };
        unit.triangle = triangle as u16;
        self.set_tilt(&mut unit);
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
    }

    /// Restores the position of a unit at the start of its action.
    pub(crate) fn restore_position(&mut self, slot: usize) {
        let saved = self.saved;
        if let Some(unit) = self.units.get_mut(slot) {
            unit.fraction = saved.fraction;
            unit.position = saved.position;
            unit.walk = saved.walk;
        }
    }

    /// Slides a blocked unit: two more steps, then along the border edge or
    /// along a side heading.
    fn slide_unit(&mut self, slot: usize) {
        self.move_unit_step(slot);
        self.move_unit_step(slot);
        match self.near_triangle(slot) {
            None => {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.flags |= SLIDING;
                }
                self.restore_position(slot);
                let moved = self.slide_along_edge(slot) || self.try_side_steps(slot);
                if moved {
                    self.move_unit_step(slot);
                } else {
                    self.restore_position(slot);
                }
            }
            Some(triangle) => {
                self.enter_triangle(slot, triangle);
                self.restore_position(slot);
                self.move_unit_step(slot);
            }
        }
    }

    /// Turns a unit along the border edge of its triangle; returns whether
    /// the triangle has a border edge.
    fn slide_along_edge(&mut self, slot: usize) -> bool {
        let Some(unit) = self.units.get(slot) else {
            return false;
        };
        let Some(edge) = self
            .walkmesh
            .get(usize::from(unit.triangle))
            .and_then(geometry::border_angle)
        else {
            return false;
        };
        let heading = i32::from(step_to_angle([unit.step[0], unit.step[1]]));
        let edge = i32::from(edge);
        let angle = if ((0x1400 - (heading & 0xfff)) + edge) & 0xfff < 0x800 {
            edge + 0x40
        } else {
            ((edge + 0x800) & 0xfff) - 0x40
        };
        let step = angle_to_step(angle as u16);
        if let Some(unit) = self.units.get_mut(slot) {
            unit.step[0] = step[0] as i16;
            unit.step[1] = step[1] as i16;
        }
        true
    }

    /// Tries the side headings from the saved position; returns whether a heading
    /// leads into a triangle other than triangle `0`.
    fn try_side_steps(&mut self, slot: usize) -> bool {
        for turn in SIDE_STEPS {
            self.restore_position(slot);
            let Some(unit) = self.units.get_mut(slot) else {
                return false;
            };
            let angle = (unit.heading as i16).wrapping_add(turn) as u16 & 0xfff;
            let step = angle_to_step(angle);
            unit.step[0] = step[0] as i16;
            unit.step[1] = step[1] as i16;
            self.move_unit_step(slot);
            self.move_unit_step(slot);
            // A found triangle 0 reads as a failure.
            if let Some(triangle) = self.near_triangle(slot) {
                return triangle != 0;
            }
        }
        false
    }

    /// Re-aims a sliding unit back inside its triangle: player units at their
    /// destination, enemies at their path node.
    pub(crate) fn retarget_after_slide(&mut self, slot: usize) {
        let Some(mut unit) = self.units.get(slot).cloned() else {
            return;
        };
        if !unit.enemy() {
            unit.step = [0; 3];
            if unit.destination != [0, 0] {
                let step = line_step(
                    unit.map(),
                    [
                        i32::from(unit.destination[0] as i16),
                        i32::from(unit.destination[1] as i16),
                    ],
                );
                unit.step[0] = step[0] as i16;
                unit.step[1] = step[1] as i16;
            }
            unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
        } else {
            if unit.path & 0xff != 0 {
                unit.path -= 1;
            }
            self.next_path_node(&mut unit);
        }
        unit.flags &= !8;
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
    }
}

/// Moves a unit by its step vector: each axis adds its step to an 8-bit
/// fraction and moves the map and walk positions by the carry.
pub(crate) fn step_unit(unit: &mut Unit) {
    for axis in 0..2 {
        let sum = u16::from(unit.fraction[axis]).wrapping_add(unit.step[axis] as u16);
        unit.fraction[axis] = sum as u8;
        let mut carry = sum >> 8;
        if carry != 0 {
            if carry > 0x7f {
                carry |= 0xff00;
            }
            unit.position[axis] = unit.position[axis].wrapping_add(carry as i16);
            unit.walk[axis] = unit.walk[axis].wrapping_add(carry as i16);
        }
    }
}
