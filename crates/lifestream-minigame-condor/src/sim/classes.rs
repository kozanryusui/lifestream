//! Runs the class behaviours of shooters, ranged units, repairers, workers
//! and enemies, and the enemy target choice.
//!
//! | Class | Behaviour |
//! | --- | --- |
//! | [`UnitClass::Gunner`](lifestream_formats::minigame::condor::UnitClass::Gunner) | Shoots enemies in range, else walks like [`UnitClass::Melee`](lifestream_formats::minigame::condor::UnitClass::Melee) |
//! | [`UnitClass::Stoner`](lifestream_formats::minigame::condor::UnitClass::Stoner), [`UnitClass::Catapult`](lifestream_formats::minigame::condor::UnitClass::Catapult) | Stands and throws a projectile per attack cycle |
//! | [`UnitClass::Repairer`](lifestream_formats::minigame::condor::UnitClass::Repairer) | Walks to a damaged unit and repairs it |
//! | [`UnitClass::Worker`](lifestream_formats::minigame::condor::UnitClass::Worker) | Places bombs, else walks like [`UnitClass::Melee`](lifestream_formats::minigame::condor::UnitClass::Melee) |
//! | [`UnitClass::Enemy`](lifestream_formats::minigame::condor::UnitClass::Enemy) | Follows its path and picks targets |

use super::{
    geometry::{line_step, step_to_angle},
    projectile::ProjectileSpawn,
    unit::{Unit, UnitState, REPAIR, SLIDING},
    BattleEnd, CondorSim,
};

use lifestream_formats::minigame::condor::{TargetMode, UnitKind};
use rand::rngs::SmallRng;

/// Walk position of the fort; an enemy there ends the battle.
const FORT: [i16; 2] = [0x30, -0x60];
/// Walkmesh triangles of the fort gate.
const FORT_TRIANGLES: std::ops::RangeInclusive<u16> = 0xcc..=0xcf;

impl CondorSim {
    /// Runs a worker: a bomb order plays the work animation and places a
    /// bomb; otherwise the worker walks like [`UnitClass::Melee`](lifestream_formats::minigame::condor::UnitClass::Melee).
    pub(crate) fn update_worker(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        if unit.state != UnitState::PlaceBomb {
            self.apply_order_state(slot);
            self.move_and_engage(slot);
            return;
        }
        if unit.animation != 6 {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.animation = 6;
            }
            self.restart_animation(slot);
            return;
        }
        if unit.frame_ticks != 0xff {
            return;
        }
        if let Some(unit) = self.units.get_mut(slot) {
            unit.animation = 0;
        }
        self.restart_animation(slot);
        if let Some(unit) = self.units.get_mut(slot) {
            unit.state = UnitState::Stop;
        }
        if let Some(bomb) = self.spawn_projectile(slot, ProjectileSpawn::Unit(UnitKind::Bomb), rng)
        {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.path = 0x80;
            }
            if let Some(bomb) = self.units.get_mut(bomb) {
                bomb.rotation[0] = 0x180;
                bomb.melee_target = slot as u8;
            }
        }
    }

    /// Runs the throwers: wait, attack animation, throw,
    /// wait for the projectile, recover.
    pub(crate) fn update_shooter(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        let mut restart = false;
        match unit.state {
            UnitState::Reload => {
                if unit.wait == 0 {
                    if let Some(unit) = self.units.get_mut(slot) {
                        unit.state = UnitState::Throw;
                        unit.animation = 2;
                        unit.requests |= 2;
                    }
                    restart = true;
                } else if let Some(unit) = self.units.get_mut(slot) {
                    unit.wait -= 1;
                }
            }
            UnitState::Throw => {
                if unit.frame_ticks == 0xff {
                    if unit.cooldown == 0 {
                        if let Some(projectile) =
                            self.spawn_projectile(slot, ProjectileSpawn::Unit(UnitKind::Shot), rng)
                        {
                            if let Some(unit) = self.units.get_mut(slot) {
                                unit.cooldown = projectile as u8;
                            }
                        }
                    } else if !self
                        .units
                        .get(usize::from(unit.cooldown))
                        .is_some_and(Unit::active)
                    {
                        if let Some(unit) = self.units.get_mut(slot) {
                            unit.state = UnitState::Recover;
                            unit.animation = 5;
                            unit.cooldown = 0;
                            unit.wait = u16::from(unit.attack_wait);
                            unit.requests &= !2;
                        }
                        restart = true;
                    }
                }
            }
            UnitState::Recover => {
                if let Some(unit) = self.units.get_mut(slot) {
                    if unit.wait == 0 {
                        unit.wait = u16::from(unit.idle_wait);
                        unit.state = UnitState::Reload;
                        unit.animation = 0;
                        unit.cooldown = 0;
                        restart = true;
                    } else {
                        unit.wait -= 1;
                    }
                }
            }
            _ => {}
        }
        if restart {
            self.restart_animation(slot);
        }
    }

    /// Runs a gunner or a Barbarian: shoots a unit in range or
    /// its order target; returns whether the shot or its wait took the
    /// action.
    pub(crate) fn update_ranged(&mut self, slot: usize, rng: &mut SmallRng) -> bool {
        let Some(unit) = self.units.get(slot).cloned() else {
            return false;
        };
        if unit.requests & 0x80 != 0 {
            if let Some(unit) = self.units.get_mut(slot) {
                if unit.wait == 0 {
                    unit.requests &= 0x7f;
                } else {
                    unit.wait -= 1;
                    return true;
                }
            }
            self.retarget_after_slide(slot);
            return true;
        }
        if unit.order_target == 0xff {
            if unit.wait != 0 {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.wait -= 1;
                }
                return false;
            }
            if (slot >= 20 || unit.state == UnitState::Stop)
                && self.fire_at_nearest(slot, None, rng)
            {
                return true;
            }
            return false;
        }
        if unit.wait != 0 {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.wait -= 1;
            }
            return false;
        }
        if self.fire_at_nearest(slot, Some(usize::from(unit.order_target)), rng) {
            return true;
        }
        let target = self
            .units
            .get(usize::from(unit.order_target))
            .map(|target| [target.position[0], target.position[1]]);
        if let (Some(target), Some(unit)) = (target, self.units.get_mut(slot)) {
            unit.destination = [target[0] as u16, target[1] as u16];
        }
        self.retarget_after_slide(slot);
        false
    }

    /// Shoots at the nearest opposing unit in range, or only at `only`;
    /// returns whether a shot started. Without a shot the idle wait reloads.
    pub(crate) fn fire_at_nearest(
        &mut self,
        slot: usize,
        only: Option<usize>,
        rng: &mut SmallRng,
    ) -> bool {
        let Some(unit) = self.units.get(slot).cloned() else {
            return false;
        };
        let probe = Unit {
            position: unit.position,
            width: unit.range,
            depth: unit.range,
            ..Unit::default()
        };
        let slots = if slot < 20 { 0x14..0x28 } else { 0..0x14 };
        self.find_in_range(&probe, slots);
        let found = self.group.clone();
        for target in found {
            if only.is_some_and(|only| only != target) {
                continue;
            }
            if self.fire_projectile(slot, target, rng) {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.requests |= 0x80;
                    unit.wait = u16::from(unit.attack_wait);
                    unit.animation = 2;
                }
                self.restart_animation(slot);
                return true;
            }
        }
        if let Some(unit) = self.units.get_mut(slot) {
            unit.wait = u16::from(unit.idle_wait);
        }
        false
    }

    /// Fires a projectile from a unit at a target slot; returns whether a
    /// projectile slot was free.
    fn fire_projectile(&mut self, slot: usize, target: usize, rng: &mut SmallRng) -> bool {
        let Some(projectile) =
            self.spawn_projectile(slot, ProjectileSpawn::Unit(UnitKind::Shot), rng)
        else {
            return false;
        };
        let Some(target_position) = self.units.get(target).map(Unit::map) else {
            return false;
        };
        let Some(unit) = self.units.get_mut(slot) else {
            return false;
        };
        unit.cooldown = projectile as u8;
        let step = line_step(unit.map(), target_position);
        unit.step[0] = step[0] as i16;
        unit.step[1] = step[1] as i16;
        unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
        let heading = unit.heading;
        unit.step[0] = 0;
        unit.step[1] = 0;
        unit.destination = [0; 2];
        if let Some(projectile) = self.units.get_mut(projectile) {
            projectile.step[0] = step[0] as i16;
            projectile.step[1] = step[1] as i16;
            projectile.rotation[0] = 0x400;
            projectile.rotation[1] = heading as i16;
        }
        true
    }

    /// Runs a repairer: in contact with its order target it
    /// marks the target for a repair and waits.
    pub(crate) fn update_repair(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        if unit.requests & 4 == 0 {
            return;
        }
        let target = usize::from(unit.order_target);
        if !self.units.get(target).is_some_and(Unit::active) {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.requests = 0;
                unit.step[0] = 0;
                unit.step[1] = 0;
                unit.destination = [0; 2];
            }
            self.group.clear();
        }
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        self.find_contact(&unit, Some(slot), 0..0x13);
        let mut repairs = 0;
        for other in self.group.clone() {
            if other != target {
                continue;
            }
            let Some(unit) = self.units.get_mut(slot) else {
                return;
            };
            unit.requests &= !1;
            unit.state = UnitState::Repairing;
            unit.step[0] = 0;
            unit.step[1] = 0;
            unit.destination = [0; 2];
            let damaged = self
                .units
                .get(other)
                .is_some_and(|other| other.hp < other.max_hp);
            if damaged {
                if let Some(other) = self.units.get_mut(other) {
                    other.flags |= REPAIR;
                }
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.timer = unit.period.wrapping_mul(u16::from(unit.attack_wait));
                }
                repairs += 1;
            } else if let Some(unit) = self.units.get_mut(slot) {
                unit.requests = 0;
            }
        }
        let idle = self
            .units
            .get(slot)
            .is_some_and(|unit| unit.requests & 1 == 0);
        if repairs == 0 && idle {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.requests = 0;
                unit.state = UnitState::Stop;
            }
            self.restart_animation(slot);
        }
    }

    /// Runs an enemy: targets, walks its path and ends the battle at the
    /// fort.
    pub(crate) fn update_enemy(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        if unit.kind == UnitKind::Barbarian && self.update_ranged(slot, rng) {
            return;
        }
        let mut restart = false;
        match unit.state {
            UnitState::EnemyStart => {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.state = UnitState::EnemyWalk;
                    unit.requests = 1;
                    restart = unit.animation != 0;
                    if restart {
                        unit.animation = 0;
                        unit.requests = 0;
                    }
                }
            }
            UnitState::EnemyWalk => {
                let target = if unit.retarget == 0 {
                    self.pick_enemy_target(slot)
                } else {
                    if let Some(unit) = self.units.get_mut(slot) {
                        unit.retarget -= 1;
                    }
                    None
                };
                match target {
                    None => {
                        if let Some(unit) = self.units.get_mut(slot) {
                            restart = unit.animation != 1;
                            if restart {
                                unit.animation = 1;
                                unit.requests |= 1;
                            }
                        }
                    }
                    Some(target) => {
                        let position = self
                            .units
                            .get(target)
                            .map(|target| [target.position[0], target.position[1]]);
                        if let Some(unit) = self.units.get_mut(slot) {
                            unit.order_target = target as u8;
                            unit.requests |= 2;
                            unit.state = UnitState::EnemyChase;
                        }
                        if let Some(position) = position {
                            self.target = position;
                        }
                        self.aim_at_target_cursor(slot);
                    }
                }
            }
            UnitState::EnemyChase => {
                if unit.flags & SLIDING == 0 {
                    if self.follow_order_target(slot) == -2 {
                        self.resume_path(slot);
                    }
                } else if unit.order_target != 0xff {
                    if let Some(unit) = self.units.get_mut(slot) {
                        unit.order_target = 0xff;
                        unit.retarget = unit.period;
                        unit.state = UnitState::EnemyWalk;
                    }
                    self.resume_path(slot);
                }
            }
            _ => {}
        }
        if restart {
            self.restart_animation(slot);
        }
        self.move_and_engage(slot);
        let Some(unit) = self.units.get(slot) else {
            return;
        };
        if FORT_TRIANGLES.contains(&unit.triangle) && self.end_state.is_none() {
            self.end_state = Some(BattleEnd::Defeat);
        }
        if [unit.walk[0], unit.walk[1]] == FORT && self.end_state.is_none() {
            self.end_state = Some(BattleEnd::Defeat);
        }
    }

    /// Returns an enemy to its path node, skipping the node when the enemy
    /// passed it.
    pub(crate) fn resume_path(&mut self, slot: usize) {
        let Some(mut unit) = self.units.get(slot).cloned() else {
            return;
        };
        if unit.path & 0xff != 0 {
            unit.path -= 1;
        }
        self.next_path_node(&mut unit);
        if unit.position[1] <= unit.destination[1] as i16 {
            self.next_path_node(&mut unit);
        }
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
    }

    /// Picks the target of an enemy by its target mode; returns the slot.
    fn pick_enemy_target(&mut self, slot: usize) -> Option<usize> {
        let mode = self.units.get(slot)?.target_mode;
        match mode {
            TargetMode::Nearest => self.scan_nearest(slot),
            TargetMode::Weakest => {
                let nearest = self.scan_nearest(slot)?;
                Some(self.most_damaged(&self.group.clone()).unwrap_or(nearest))
            }
            TargetMode::Preferred => {
                let nearest = self.scan_nearest(slot)?;
                let preferred = self.preferred_targets(slot);
                if preferred.is_empty() {
                    Some(self.most_damaged(&self.group.clone()).unwrap_or(nearest))
                } else {
                    // The preferred list stores the unit type where the slot
                    // belongs, so the enemy aims at the slot of that number.
                    let types: Vec<usize> = preferred.iter().map(|(_, kind)| *kind).collect();
                    let slots: Vec<usize> = preferred.iter().map(|(slot, _)| *slot).collect();
                    Some(self.most_damaged_with(&slots, &types).unwrap_or(nearest))
                }
            }
            TargetMode::LastStandRetreat => {
                if self.enemies_alive == 1 {
                    let mut unit = self.units.get(slot)?.clone();
                    unit.target_mode = TargetMode::NoTarget;
                    unit.requests = 1;
                    unit.state = UnitState::EnemyWalk;
                    unit.order_target = 0xff;
                    unit.melee_target = 0xff;
                    unit.path = if (unit.path >> 8) & 0xf == 6 {
                        0x202
                    } else {
                        0xa02
                    };
                    self.next_path_node(&mut unit);
                    if let Some(target) = self.units.get_mut(slot) {
                        *target = unit;
                    }
                    None
                } else {
                    self.test_engagement(slot);
                    self.scan_nearest(slot)
                }
            }
            TargetMode::NoTarget => None,
        }
    }

    /// Scans for the nearest player unit in sight of an enemy every 8 ticks
    /// of its wait; returns the slot.
    fn scan_nearest(&mut self, slot: usize) -> Option<usize> {
        let unit = self.units.get(slot)?.clone();
        if unit.wait != 0 {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.wait -= 1;
            }
            return None;
        }
        if let Some(unit) = self.units.get_mut(slot) {
            unit.wait = ((slot + 0x14) & 7) as u16;
        }
        if unit.melee_target != 0xff {
            return None;
        }
        let sight = unit.size.wrapping_mul(0x10);
        let probe = Unit {
            position: [
                unit.position[0],
                unit.position[1].wrapping_sub(i16::from(unit.size) * 4),
                unit.position[2],
            ],
            width: sight,
            depth: sight,
            ..Unit::default()
        };
        self.find_in_range(&probe, 0..0x14)
    }

    /// Returns the slot of the most damaged unit of a slot list; ties take
    /// the later unit.
    fn most_damaged(&self, slots: &[usize]) -> Option<usize> {
        self.most_damaged_with(slots, slots)
    }

    /// Returns the result value of the most damaged unit of `slots`; ties
    /// take the later unit.
    fn most_damaged_with(&self, slots: &[usize], results: &[usize]) -> Option<usize> {
        let mut best = 0;
        let mut chosen = None;
        for (slot, result) in slots.iter().zip(results) {
            let Some(unit) = self.units.get(*slot) else {
                continue;
            };
            let missing = i32::from(unit.max_hp) - i32::from(unit.hp);
            if missing != 0 && best <= missing {
                best = missing;
                chosen = Some(*result);
            }
        }
        chosen
    }

    /// Returns the units of the last scan with the type the enemy prefers:
    /// slot and type index.
    ///
    /// Wyverns prefer Defenders, Beasts Shooters and Barbarians Attackers;
    /// other enemies prefer the fort.
    fn preferred_targets(&self, slot: usize) -> Vec<(usize, usize)> {
        let preferred = match self.units.get(slot).map(|unit| &unit.kind) {
            Some(UnitKind::Wyvern) => UnitKind::Defender,
            Some(UnitKind::Beast) => UnitKind::Shooter,
            Some(UnitKind::Barbarian) => UnitKind::Attacker,
            _ => UnitKind::Fort,
        };
        self.group
            .iter()
            .filter(|other| {
                self.units
                    .get(**other)
                    .is_some_and(|unit| unit.kind == preferred)
            })
            .map(|other| (*other, preferred.index()))
            .collect()
    }
}
