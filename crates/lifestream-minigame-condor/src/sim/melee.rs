//! Runs the melee: contacts, engagement, the exchange of blows, deaths and
//! the melee events.
//!
//! Contact tests compare the boxes of two units: Y within the depth of the
//! unit further down, X within half the summed widths. An exchange runs in
//! steps: the attack animation, the damage number, the hit animation of the
//! target and the damage.

use super::{
    geometry::{line_step, step_to_angle},
    unit::{MeleeStep, Unit, ACTIVE, ENGAGED},
    CondorSim, MapFade, UiMode,
};

use lifestream_formats::minigame::condor::UnitKind;
use rand::rngs::SmallRng;

impl CondorSim {
    /// Engages a melee unit with the nearest opposing unit in contact; the
    /// first contact starts the encounter event.
    pub(crate) fn test_engagement(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        let other = if !unit.enemy() {
            if unit.melee() {
                self.find_contact(&unit, Some(slot), 0x14..0x28)
            } else {
                None
            }
        } else {
            self.find_contact(&unit, Some(slot), 0..0x14)
        };
        let Some(other_slot) = other else {
            return;
        };
        let Some(other) = self.units.get(other_slot).cloned() else {
            return;
        };
        let fresh = (unit.flags | other.flags) & ENGAGED == 0;
        if unit.melee() {
            if let Some(unit) = self.units.get_mut(slot) {
                face(unit, other.map());
                if unit.melee_target == 0xff {
                    unit.melee_target = other_slot as u8;
                }
            }
        }
        if other.melee() {
            if let Some(other) = self.units.get_mut(other_slot) {
                face(other, unit.map());
                if other.melee_target == 0xff {
                    other.melee_target = slot as u8;
                }
            }
        }
        let event_slot = if !unit.enemy() {
            self.target = [unit.position[0], unit.position[1]];
            self.attacker = slot as i16;
            slot
        } else {
            self.target = [other.position[0], other.position[1]];
            self.attacker = other_slot as i16;
            other_slot
        };
        if fresh {
            self.start_event(0, event_slot);
        }
    }

    /// Runs the melee of an engaged unit: it ends when the partner left the
    /// contact, otherwise the unit attacks when the partner waits.
    pub(crate) fn update_engaged_unit(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        let partner = usize::from(unit.melee_target);
        if self.test_contact(slot, partner).is_none() {
            let Some(mut unit) = self.units.get(slot).cloned() else {
                return;
            };
            unit.flags = ACTIVE;
            unit.melee_target = 0xff;
            unit.melee_step = MeleeStep::Wait;
            unit.cooldown = 0;
            if !unit.enemy() {
                unit.heading = 0;
            } else {
                if unit.path & 0xff != 0 {
                    unit.path -= 1;
                }
                self.next_path_node(&mut unit);
            }
            if let Some(target) = self.units.get_mut(slot) {
                *target = unit;
            }
        } else if unit.melee_step == MeleeStep::Wait {
            let partner_waits = self
                .units
                .get(partner)
                .is_some_and(|partner| partner.melee_step == MeleeStep::Wait);
            if partner_waits {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.melee_step = MeleeStep::Swing;
                }
            }
        } else if self.mode == UiMode::Field && self.melee_exchange(slot, partner, rng) == 1 {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.melee_step = MeleeStep::Wait;
                unit.cooldown = 0x78;
            }
        }
    }

    /// Runs a step of the melee exchange of `attacker` against `target`.
    ///
    /// Returns `2` when the target died, `1` when the exchange ended and `0`
    /// while it runs.
    pub(crate) fn melee_exchange(
        &mut self,
        attacker: usize,
        target: usize,
        rng: &mut SmallRng,
    ) -> u8 {
        let Some(step) = self.units.get(attacker).map(|unit| unit.melee_step) else {
            return 0;
        };
        match step {
            MeleeStep::Swing => {
                let Some(unit) = self.units.get_mut(attacker) else {
                    return 0;
                };
                unit.animation = 2;
                unit.requests |= 2;
                self.restart_animation(attacker);
                if let Some(unit) = self.units.get_mut(attacker) {
                    unit.melee_step = MeleeStep::SwingAnimation;
                }
                self.play_attack_sound(attacker);
                if let Some(unit) = self.units.get_mut(attacker) {
                    unit.effect = None;
                }
                let kind = self
                    .units
                    .get(attacker)
                    .map(|unit| unit.kind)
                    .unwrap_or_default();
                if let Some(effect) = self.spawn_attack_effect(attacker, kind, rng) {
                    if let Some(unit) = self.units.get_mut(attacker) {
                        unit.effect = Some(effect);
                    }
                    if let Some(effect_unit) = self.units.get_mut(effect) {
                        effect_unit.animation = 7;
                        effect_unit.timer = 1;
                        effect_unit.period = 1;
                        effect_unit.damage_row = attacker as u8;
                    }
                    if self.restart_animation(effect) == 0 {
                        if let Some(effect_unit) = self.units.get_mut(effect) {
                            effect_unit.flags = 0;
                        }
                    }
                }
                0
            }
            MeleeStep::SwingAnimation => {
                let Some(unit) = self.units.get(attacker) else {
                    return 0;
                };
                let effect = unit.effect;
                if unit.frame_ticks == 0xff {
                    if let Some(unit) = self.units.get_mut(attacker) {
                        unit.animation = 0;
                    }
                    self.restart_animation(attacker);
                    if let Some(unit) = self.units.get_mut(attacker) {
                        unit.melee_step = MeleeStep::Strike;
                    }
                    if self.mode == UiMode::MeleeAttack {
                        if let Some(effect) = effect.and_then(|slot| self.units.get_mut(slot)) {
                            effect.flags = 0;
                        }
                    }
                } else if self.mode == UiMode::MeleeAttack {
                    if let Some(effect) = effect {
                        if self.units.get(effect).is_some_and(Unit::active) {
                            self.step_unit_animation(effect);
                        }
                    }
                }
                0
            }
            MeleeStep::Strike => {
                let damage = self.damage(attacker, target);
                if let Some(target_unit) = self.units.get(target) {
                    let position = [target_unit.position[0], target_unit.position[1]];
                    self.add_popup(u16::from(damage), position, false);
                }
                let Some(target_unit) = self.units.get_mut(target) else {
                    return 0;
                };
                target_unit.requests |= 2;
                let next = if matches!(target_unit.animation, 2 | 3) {
                    MeleeStep::Finish
                } else {
                    target_unit.animation = 3;
                    self.restart_animation(target);
                    MeleeStep::Reaction
                };
                if let Some(unit) = self.units.get_mut(attacker) {
                    unit.melee_step = next;
                }
                0
            }
            MeleeStep::Reaction => {
                let Some(target_unit) = self.units.get(target) else {
                    return 0;
                };
                if target_unit.frame_ticks == 0xff || target_unit.animation != 3 {
                    if !matches!(target_unit.animation, 2 | 3) {
                        if let Some(target_unit) = self.units.get_mut(target) {
                            target_unit.animation = 0;
                        }
                        self.restart_animation(target);
                    }
                    if let Some(unit) = self.units.get_mut(attacker) {
                        unit.melee_step = MeleeStep::Finish;
                    }
                }
                0
            }
            MeleeStep::Finish => self.finish_melee_step(attacker, target),
            MeleeStep::Wait => 0,
        }
    }

    /// Runs the last melee step: the damage lands and a target at `0` HP
    /// dies.
    fn finish_melee_step(&mut self, attacker: usize, target: usize) -> u8 {
        // The restart clears the cooldown that the step sets before it.
        if let Some(unit) = self.units.get_mut(attacker) {
            unit.melee_step = MeleeStep::Wait;
            unit.animation = 0;
        }
        self.restart_animation(attacker);
        let damage = self.damage(attacker, target);
        let Some(target_unit) = self.units.get_mut(target) else {
            return 0;
        };
        let hp = target_unit.hp.saturating_sub(damage);
        target_unit.hp = hp;
        let target_enemy = target_unit.enemy();
        if self.selected != -1 {
            self.update_hp_panel();
        }
        if hp != 0 {
            let animation = self.units.get(target).map_or(0, |unit| unit.animation);
            if !matches!(animation, 2 | 3) {
                if let Some(target_unit) = self.units.get_mut(target) {
                    target_unit.animation = 0;
                }
                self.restart_animation(target);
            }
            return 1;
        }
        if target_enemy {
            if self.selected == -1 {
                self.selected = attacker as i16;
                self.update_hp_panel();
                self.selected = -1;
            }
            self.start_event(10, attacker);
        }
        if let Some(unit) = self.units.get_mut(attacker) {
            if usize::from(unit.melee_target) == target {
                unit.melee_target = 0xff;
                unit.destination = [0; 2];
                unit.step[0] = 0;
                unit.step[1] = 0;
                unit.requests &= 0xfc;
            }
        }
        self.kill(target);
        2
    }

    /// Marks a unit dead and lowers its side's count.
    pub(crate) fn kill(&mut self, slot: usize) {
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        if unit.death != 0 {
            return;
        }
        unit.death = 0xff;
        if unit.enemy() {
            self.enemies_alive -= 1;
        } else {
            self.units_alive -= 1;
        }
        self.update_unit_counts();
    }

    /// Returns the damage of `attacker` on `target`: the attacker's attack
    /// times the damage table percentage of the two damage rows.
    pub(crate) fn damage(&self, attacker: usize, target: usize) -> u8 {
        let (Some(attacker), Some(target)) = (self.units.get(attacker), self.units.get(target))
        else {
            return 0;
        };
        damage_of(
            &self.tables.damage,
            attacker.attack,
            attacker.damage_row,
            target.damage_row,
        )
    }

    /// Plays the attack sound of a unit type.
    pub(crate) fn play_attack_sound(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        let sound = match unit.kind {
            UnitKind::Shooter => 0xe4,
            UnitKind::Repairer | UnitKind::Worker | UnitKind::Beast => 0xe1,
            UnitKind::Wyvern => 0xe8,
            UnitKind::Barbarian => 0xe3,
            _ => 0xe2,
        };
        let x = unit.position[0];
        self.restart_sound_at(sound, 3, x);
    }

    /// Runs the melee event of [`UiMode::MeleeAttack`]: the attacker strikes,
    /// then the target strikes back in [`UiMode::MeleeCounter`].
    pub(crate) fn update_melee_attack(&mut self, rng: &mut SmallRng) {
        self.event = 0;
        let attacker = usize::try_from(self.attacker).unwrap_or(0);
        let Some(unit) = self.units.get(attacker) else {
            return;
        };
        let target = usize::from(unit.melee_target);
        let result = if unit.melee() {
            self.melee_exchange(attacker, target, rng)
        } else {
            1
        };
        if result == 2 {
            self.end_melee(attacker, target);
        }
        if result == 1 {
            self.mode = UiMode::MeleeCounter;
            let target = self
                .units
                .get(attacker)
                .map_or(0xff, |unit| usize::from(unit.melee_target));
            if let Some(target) = self.units.get_mut(target) {
                target.melee_step = MeleeStep::Swing;
            }
        }
    }

    /// Runs the counter attack of [`UiMode::MeleeCounter`].
    pub(crate) fn update_melee_counter(&mut self, rng: &mut SmallRng) {
        let attacker = usize::try_from(self.attacker).unwrap_or(0);
        let Some(unit) = self.units.get(attacker) else {
            return;
        };
        let target = usize::from(unit.melee_target);
        if !unit.melee() {
            self.end_melee(target, attacker);
            return;
        }
        if self.melee_exchange(target, attacker, rng) != 0 {
            self.end_melee(target, attacker);
        }
    }

    /// Ends the melee event: circle opens the attacker's command menu,
    /// square returns to the cursor.
    fn end_melee(&mut self, first: usize, second: usize) {
        self.mode = UiMode::Field;
        self.busy = false;
        for slot in [first, second] {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.melee_step = MeleeStep::Wait;
            }
        }
        if !self.event_square {
            self.selected = self.attacker;
            let usable = self
                .selected_unit()
                .is_some_and(|unit| unit.active() && unit.death == 0);
            if !usable {
                self.fade_to(MapFade::Normal);
            } else {
                self.snap = false;
                if self.selected_unit().is_some_and(Unit::melee) {
                    self.open_command_menu();
                } else {
                    self.fade_to(MapFade::Normal);
                }
            }
        } else {
            self.level = 1;
            self.selected = -1;
            self.fade_to(MapFade::Normal);
        }
        self.event_square = false;
    }

    /// Returns the nearest active, living unit of `slots` other than `own`
    /// whose contact box meets `unit`'s: Y within the depth of the unit
    /// further down, X within half the summed widths. Fills
    /// [`CondorSim::group`].
    pub(crate) fn find_contact(
        &mut self,
        unit: &Unit,
        own: Option<usize>,
        slots: std::ops::Range<usize>,
    ) -> Option<usize> {
        self.group.clear();
        let mut best = 0x4000;
        let mut nearest = None;
        for slot in slots {
            let Some(other) = self.units.get(slot) else {
                continue;
            };
            if !other.active() || other.death != 0 || own == Some(slot) {
                continue;
            }
            if !boxes_meet(unit, other, i32::from(unit.depth), i32::from(other.depth)) {
                continue;
            }
            let half = (i32::from(other.width) + i32::from(unit.width)) >> 1;
            if !within(unit.position[0], other.position[0], half) {
                continue;
            }
            self.group.push(slot);
            let distance = (other.position[0] - unit.position[0])
                .abs()
                .min((other.position[1] - unit.position[1]).abs());
            if distance < best {
                best = distance;
                nearest = Some(slot);
            }
        }
        nearest
    }

    /// Returns the nearest living unit of `slots` in range of a probe: Y
    /// within the probe depth, X within the summed widths. Fills
    /// [`CondorSim::group`].
    pub(crate) fn find_in_range(
        &mut self,
        probe: &Unit,
        slots: std::ops::Range<usize>,
    ) -> Option<usize> {
        self.group.clear();
        let mut best = 0x4000;
        let mut nearest = None;
        let depth = i32::from(probe.depth);
        for slot in slots {
            let Some(other) = self.units.get(slot) else {
                continue;
            };
            if !other.active() {
                continue;
            }
            if !boxes_meet(probe, other, depth, depth) {
                continue;
            }
            let reach = i32::from(other.width) + i32::from(probe.width);
            if !within(probe.position[0], other.position[0], reach) || other.death != 0 {
                continue;
            }
            self.group.push(slot);
            let distance = (other.position[0] - probe.position[0])
                .abs()
                .min((other.position[1] - probe.position[1]).abs());
            if distance < best {
                best = distance;
                nearest = Some(slot);
            }
        }
        nearest
    }

    /// Counts the units of `slots` that overlap a placement probe.
    pub(crate) fn count_overlaps(&self, probe: &Unit, slots: std::ops::Range<usize>) -> usize {
        slots
            .filter_map(|slot| self.units.get(slot))
            .filter(|other| other.active())
            .filter(|other| {
                let half = (i32::from(other.width) + 0x1c) >> 1;
                if !within(probe.position[0], other.position[0], half) {
                    return false;
                }
                if other.position[1] < probe.position[1] {
                    i32::from(probe.position[1]) - 0x16 <= i32::from(other.position[1])
                } else {
                    i32::from(other.position[1]) - i32::from(other.depth)
                        <= i32::from(probe.position[1])
                }
            })
            .count()
    }

    /// Returns `other` when it is active, not `unit` itself and its contact
    /// box still meets `unit`'s.
    pub(crate) fn test_contact(&self, slot: usize, other: usize) -> Option<usize> {
        let unit = self.units.get(slot)?;
        let target = self.units.get(other)?;
        if !target.active() {
            return None;
        }
        let half = (i32::from(target.width) + i32::from(unit.width)) >> 1;
        if !within(unit.position[0], target.position[0], half) {
            return None;
        }
        if !boxes_meet(unit, target, i32::from(unit.depth), i32::from(target.depth)) {
            return None;
        }
        (slot != other).then_some(other)
    }
}

/// Returns the damage of an attack value with a damage table percentage.
pub(crate) fn damage_of(table: &[[u8; 20]; 20], attack: u8, row: u8, column: u8) -> u8 {
    let percent = table
        .get(usize::from(row))
        .and_then(|row| row.get(usize::from(column)))
        .copied()
        .unwrap_or(0);
    if percent == 0 {
        0
    } else {
        ((u32::from(attack) * u32::from(percent)) / 100) as u8
    }
}

/// Turns a unit toward a map position: step vector and heading.
fn face(unit: &mut Unit, toward: [i32; 2]) {
    unit.flags |= ENGAGED;
    let step = line_step(unit.map(), toward);
    unit.step[0] = step[0] as i16;
    unit.step[1] = step[1] as i16;
    unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
}

/// Returns whether the Y ranges of two units meet: the unit further down
/// reaches up by its depth.
fn boxes_meet(unit: &Unit, other: &Unit, unit_depth: i32, other_depth: i32) -> bool {
    let (y, other_y) = (i32::from(unit.position[1]), i32::from(other.position[1]));
    if other_y < y {
        y - unit_depth <= other_y
    } else {
        other_y - other_depth <= y
    }
}

/// Returns whether two X values lie within `reach` of each other.
fn within(x: i16, other_x: i16, reach: i32) -> bool {
    let (x, other_x) = (i32::from(x), i32::from(other_x));
    if other_x < x {
        x - reach <= other_x
    } else {
        other_x - reach <= x
    }
}
