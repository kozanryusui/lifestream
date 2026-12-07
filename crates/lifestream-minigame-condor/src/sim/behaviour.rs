//! Updates the units: animation, action timers, deaths, stuns, repairs and
//! the orders of walking player units.
//!
//! A unit acts when its action timer runs out: the timer drops by the speed
//! every tick and reloads with the action period. The class behaviour then
//! moves the unit a step, aims, shoots or repairs; the classes other than
//! `1` live in the `classes` module. Engaged melee units run their exchange
//! every tick. Animations step every tick.

use super::{
    geometry::{line_step, step_to_angle},
    unit::{MeleeStep, Unit, UnitState, ACTIVE, ENGAGED, REPAIR, STUNNED},
    BattleEnd, CondorSim, Popup,
};

use lifestream_formats::minigame::condor::{UnitClass, UnitKind};
use rand::rngs::SmallRng;

/// Death counter of a dying unit at the start of its death.
const DEATH_START: u8 = 0x50;
/// Death counter of a second death request of the dying unit.
const DEATH_RESTART: u8 = 0x3c;
/// Map Y above which the danger gauge is full.
const DANGER_TOP: i32 = 0x1c0;
/// Lowest deploy limit.
const DEPLOY_MIN: i32 = 0x1e0;
/// Highest deploy limit.
const DEPLOY_MAX: i32 = 0x3a0;

/// Holds the position of a unit at the start of its action.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SavedPosition {
    /// Movement fractions.
    pub fraction: [u8; 2],
    /// Map position.
    pub position: [i16; 3],
    /// Walk position.
    pub walk: [i16; 3],
}

impl CondorSim {
    /// Steps the animations of the unit slots during the preparation.
    pub(crate) fn animate_units(&mut self) {
        for slot in 0..40 {
            if self.units.get(slot).is_some_and(Unit::active) {
                self.step_unit_animation(slot);
            }
        }
    }

    /// Updates the 40 unit slots of a battle tick, the deploy limit and the
    /// danger gauge.
    pub(crate) fn update_units(&mut self, rng: &mut SmallRng) {
        let mut deploy = DEPLOY_MIN;
        let mut top_enemy = 0x400;
        for slot in 0..40 {
            let Some(unit) = self.units.get(slot) else {
                continue;
            };
            if !unit.active() {
                continue;
            }
            if unit.death == 0 && unit.flags & STUNNED != 0 {
                self.update_stun(slot);
            }
            let Some(unit) = self.units.get(slot) else {
                continue;
            };
            if unit.death == 0 {
                if !unit.enemy() {
                    let edge = i32::from(unit.position[1]) + i32::from(unit.size) * 0x10;
                    if deploy <= edge {
                        deploy = edge;
                    }
                } else if i32::from(unit.position[1]) <= top_enemy {
                    top_enemy = i32::from(unit.position[1]);
                }
                if unit.flags & ENGAGED == 0 {
                    if self.level < 2 && !self.busy {
                        let speed = self.speed as u16;
                        let fire = self.units.get_mut(slot).is_some_and(|unit| {
                            unit.timer = unit.timer.wrapping_sub(speed);
                            if unit.timer == 0 || unit.timer > 0xfeff {
                                unit.timer = unit.period;
                                true
                            } else {
                                false
                            }
                        });
                        if fire {
                            self.run_unit_action(slot, rng);
                        }
                    }
                } else if self.level < 2 && self.event == 0 && unit.melee() {
                    self.update_engaged_unit(slot, rng);
                }
                self.step_unit_animation(slot);
            } else {
                self.update_death(slot);
            }
        }
        let previous = self.danger;
        self.danger = if top_enemy <= DANGER_TOP {
            0x60
        } else {
            (0x60 - (top_enemy - DANGER_TOP) / 6) as i16
        };
        if self.danger < 0x58 && previous > 0x57 {
            self.play_sound(0, 1);
        }
        self.deploy_limit = deploy.min(DEPLOY_MAX);
    }

    /// Runs the death of a dead unit; deaths play one after the other.
    fn update_death(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        let x = unit.position[0];
        match self.dying {
            None => {
                if unit.death == 0xff {
                    if let Some(unit) = self.units.get_mut(slot) {
                        unit.death = DEATH_START;
                    }
                    self.play_sound_at(0x16, 3, x);
                    self.dying = Some(slot);
                }
            }
            Some(dying) if dying == slot => {
                let mut ended = false;
                let mut commander = false;
                if let Some(unit) = self.units.get_mut(slot) {
                    if unit.death == 0xff {
                        unit.death = DEATH_RESTART;
                    } else {
                        unit.death = unit.death.wrapping_sub(2);
                        if unit.death == 0 {
                            unit.flags = 0;
                            ended = true;
                            commander = unit.kind == UnitKind::Commander;
                        }
                    }
                }
                if ended {
                    self.dying = None;
                    if commander && self.end_state.is_none() {
                        self.end_state = Some(BattleEnd::Victory);
                    }
                }
            }
            Some(_) => {}
        }
    }

    /// Counts down the stun of a hit unit; at its end the unit walks again.
    fn update_stun(&mut self, slot: usize) {
        let restart = self.units.get_mut(slot).is_some_and(|unit| {
            if unit.stun == 0 {
                return false;
            }
            unit.stun -= 1;
            if unit.stun != 0 {
                return false;
            }
            unit.flags &= !STUNNED;
            if unit.animation != 2 {
                unit.animation = 1;
                return true;
            }
            false
        });
        if restart {
            self.restart_animation(slot);
        }
    }

    /// Restarts the animation of a slot.
    pub(crate) fn restart_animation(&mut self, slot: usize) -> u16 {
        let Some(mut unit) = self.units.get(slot).cloned() else {
            return 0;
        };
        let word = self.start_animation(&mut unit);
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
        word
    }

    /// Steps the animation of a slot and its flash pulse.
    pub(crate) fn step_unit_animation(&mut self, slot: usize) {
        let Some(mut unit) = self.units.get(slot).cloned() else {
            return;
        };
        let pulse = unit.pulse & 0x1ff;
        if unit.frame_ticks != 0xff {
            if unit.frame_ticks == 0 {
                let word = self.step_animation(&mut unit);
                if word & 0x80 != 0 {
                    if unit.pulse & 0x200 == 0 {
                        unit.pulse = pulse + 0x10;
                        if unit.pulse > 0x1fe {
                            unit.pulse = 0x3ff;
                        }
                    } else {
                        let lowered = pulse.wrapping_sub(0x10);
                        unit.pulse = lowered | 0x200;
                        if lowered > 0xfeff {
                            unit.pulse = 0;
                        }
                    }
                }
            } else {
                unit.frame_ticks -= 1;
            }
        }
        unit.draw_heading = unit.heading;
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
    }

    /// Runs the action of a unit whose timer ran out: a pending repair, then
    /// the class behaviour unless the unit is stunned or repaired.
    fn run_unit_action(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(flags) = self.units.get(slot).map(|unit| unit.flags) else {
            return;
        };
        if flags & REPAIR != 0 {
            self.apply_repair(slot);
        }
        if flags & (STUNNED | REPAIR) == 0 {
            self.run_class_behaviour(slot, rng);
        }
    }

    /// Adds the repair amount to a unit's HP and shows a green number.
    fn apply_repair(&mut self, slot: usize) {
        let amount = self.tables.repair_amount;
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        unit.flags &= !REPAIR;
        let position = [unit.position[0], unit.position[1]];
        let hp = (u16::from(unit.hp) + amount).min(u16::from(unit.max_hp));
        unit.hp = hp as u8;
        self.add_popup(amount, position, true);
        self.play_sound(1, 4);
        if self.selected != -1 {
            self.update_hp_panel();
        }
    }

    /// Adds a damage or repair number at a map position.
    pub(crate) fn add_popup(&mut self, value: u16, position: [i16; 2], repair: bool) {
        let Some(popup) = self.popups.iter_mut().find(|popup| popup.age == 0) else {
            return;
        };
        *popup = Popup {
            age: if repair { 0x8001 } else { 1 },
            position,
            digits: [usize::from((value % 100) / 10), usize::from(value % 10)],
        };
    }

    /// Runs the class behaviour of a unit without a melee partner.
    fn run_class_behaviour(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        self.saved = SavedPosition {
            fraction: unit.fraction,
            position: unit.position,
            walk: unit.walk,
        };
        if unit.melee_target != 0xff {
            unit.requests &= !2;
            return;
        }
        match unit.class {
            UnitClass::Melee => {
                self.apply_order_state(slot);
                self.move_and_engage(slot);
            }
            UnitClass::Gunner => {
                if !self.update_ranged(slot, rng) {
                    self.apply_order_state(slot);
                    self.move_and_engage(slot);
                }
            }
            UnitClass::Stoner | UnitClass::Catapult => self.update_shooter(slot, rng),
            UnitClass::Repairer => {
                self.update_repair(slot);
                self.apply_order_state(slot);
                self.move_and_engage(slot);
            }
            UnitClass::Worker => self.update_worker(slot, rng),
            UnitClass::Enemy => self.update_enemy(slot, rng),
            UnitClass::Fort | UnitClass::Bomb => {}
        }
    }

    /// Sets the animation of a player unit's order state.
    pub(crate) fn apply_order_state(&mut self, slot: usize) {
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        let (restart, follows) = match unit.state {
            UnitState::Stop => {
                let restart = unit.animation != 0;
                if restart {
                    unit.animation = 0;
                    unit.requests = 0;
                    unit.melee_target = 0xff;
                    unit.step[0] = 0;
                    unit.step[1] = 0;
                    unit.destination = [0; 2];
                }
                (restart, false)
            }
            UnitState::Move | UnitState::Attack | UnitState::Repair => {
                let restart = unit.animation != 1;
                if restart {
                    unit.animation = 1;
                    unit.requests |= 1;
                }
                (restart, unit.state != UnitState::Move)
            }
            UnitState::Repairing => {
                let restart = unit.animation != 6;
                if restart {
                    unit.animation = 6;
                    unit.requests |= 4;
                }
                (restart, false)
            }
            _ => (false, false),
        };
        if follows {
            self.follow_order_target(slot);
        }
        if restart {
            self.restart_animation(slot);
        }
    }

    /// Re-aims a unit at its order target; returns the target slot, `-1`
    /// without an order and `-2` when the target is gone, which also clears
    /// the order.
    pub(crate) fn follow_order_target(&mut self, slot: usize) -> i16 {
        let Some(unit) = self.units.get(slot) else {
            return -1;
        };
        let target = unit.order_target;
        if target == 0xff
            || !matches!(
                unit.state,
                UnitState::Attack | UnitState::Repair | UnitState::EnemyChase
            )
        {
            return -1;
        }
        let target_position = self
            .units
            .get(usize::from(target))
            .filter(|target| target.active())
            .map(|target| [target.position[0], target.position[1]]);
        match target_position {
            None => {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.flags = ACTIVE;
                    unit.state = UnitState::idle(&unit.class);
                    unit.requests = 0;
                    unit.destination = [0; 2];
                    unit.melee_step = MeleeStep::Wait;
                    unit.cooldown = 0;
                    unit.wait = 0;
                    unit.melee_target = 0xff;
                    unit.order_target = 0xff;
                }
                -2
            }
            Some(position) => {
                self.target = position;
                self.aim_at_target_cursor(slot);
                i16::from(target)
            }
        }
    }

    /// Sets a unit's destination to the target cursor and aims its step
    /// vector and heading at it.
    pub(crate) fn aim_at_target_cursor(&mut self, slot: usize) {
        let target = self.target;
        let Some(unit) = self.units.get_mut(slot) else {
            return;
        };
        unit.step = [0; 3];
        unit.destination = [target[0] as u16, target[1] as u16];
        let step = line_step(unit.map(), [i32::from(target[0]), i32::from(target[1])]);
        unit.step[0] = step[0] as i16;
        unit.step[1] = step[1] as i16;
        unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
        unit.pulse = 0;
    }
}
