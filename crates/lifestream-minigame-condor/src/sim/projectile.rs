//! Runs the projectiles, attack effects and explosions.
//!
//! Projectiles use unit slots `40..69` and act every tick. [`UnitKind::Shot`]
//! covers the stones, fireballs and arrows; its model frame selects the
//! flight:
//!
//! | Frame | Flight |
//! | --- | --- |
//! | `0`, `1` | Straight, hits enemies in its box while it flies |
//! | `2`, `3` | Arc to the destination, then an explosion |
//! | `4`, `5` | Arrow: hits the first unit of the other side |
//!
//! Other types are the bomb of the worker (`0xb`) and the attack effects of
//! melee attacks (the attacker type with animation `7`).
//!
//! Explosions animate 12 sprite frames of `eft00.tex` and hit the enemies
//! in their box once.

use super::{
    geometry::{line_step, polar_step},
    hud::{ExplosionDraw, ExplosionSheet},
    melee::damage_of,
    unit::{SlotRange, Spawn, Unit, STUNNED},
    CondorSim, Explosion, UiMode,
};

use lifestream_formats::minigame::condor::UnitKind;
use rand::rngs::SmallRng;

/// Stun ticks of a hit.
const STUN_TICKS: u16 = 0x28;
/// Damage row that selects the frost explosion.
const FROST_ROW: u8 = 7;
/// Explosion frames: sheet style, hold ticks and sprite cell.
const BLAST_FRAMES: [(u8, u8, u8); 12] = [
    (4, 1, 0),
    (1, 1, 0),
    (0, 1, 0),
    (0, 2, 1),
    (0, 2, 2),
    (0, 2, 3),
    (0, 4, 4),
    (0, 6, 5),
    (0, 6, 6),
    (1, 6, 7),
    (4, 6, 7),
    (4, 1, 7),
];
/// Frost explosion frames: sheet style, hold ticks and sprite cell.
const FROST_FRAMES: [(u8, u8, u8); 12] = [
    (4, 1, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0, 2, 1),
    (4, 2, 2),
    (4, 2, 3),
    (4, 4, 4),
    (4, 6, 5),
    (4, 6, 6),
    (4, 3, 7),
    (4, 2, 7),
    (4, 1, 7),
];

/// Selects what [`CondorSim::spawn_projectile`] spawns.
pub(crate) enum ProjectileSpawn {
    /// A side stone of a Tristoner throw with model frame `0` (left) or `1` (right).
    SideShot {
        /// Model frame of the side stone, which also selects its side.
        frame: u8,
    },
    /// A unit of the kind: a shot or a bomb.
    Unit(UnitKind),
}

impl CondorSim {
    /// Spawns a projectile at its owner and returns the slot.
    pub(crate) fn spawn_projectile(
        &mut self,
        owner: usize,
        spawn: ProjectileSpawn,
        rng: &mut SmallRng,
    ) -> Option<usize> {
        let slot = self.free_slot(SlotRange::Projectiles.slots())?;
        let kind = match &spawn {
            ProjectileSpawn::SideShot { .. } => UnitKind::Shot,
            ProjectileSpawn::Unit(kind) => *kind,
        };
        self.init_unit(slot, &Spawn::at(kind, [0, 0]), false, rng);
        let owner_unit = self.units.get(owner)?.clone();
        let projectile = self.units.get_mut(slot)?;
        projectile.position = owner_unit.position;
        projectile.walk = owner_unit.walk;
        projectile.heading = owner_unit.heading;
        projectile.position[2] -= 0x14;
        projectile.walk[2] -= 0x14;
        projectile.attack = owner_unit.attack;
        projectile.timer = 1;
        projectile.period = 1;
        projectile.damage_row = owner_unit.kind.index() as u8;
        // Markers above the shot type skip the launch setup.
        if kind.index() <= UnitKind::Shot.index() {
            if let ProjectileSpawn::SideShot { frame } = spawn {
                projectile.frame = frame;
                projectile.hp = owner_unit.hp;
                projectile.damage_row = owner_unit.damage_row;
            } else {
                projectile.hp = owner_unit.range;
            }
            self.init_projectile(owner, slot, rng);
            if let Some(mut projectile) = self.units.get(slot).cloned() {
                self.step_animation(&mut projectile);
                if let Some(target) = self.units.get_mut(slot) {
                    *target = projectile;
                }
            }
        }
        let projectile = self.units.get_mut(slot)?;
        projectile.max_hp = projectile.hp;
        let arc = matches!(projectile.frame, 2 | 3);
        let radius = if arc {
            i32::from(owner_unit.range)
        } else {
            100
        };
        let offset = polar_step(projectile.heading, radius);
        projectile.destination = [
            projectile.position[0].wrapping_add(offset[0] as i16) as u16,
            projectile.position[1].wrapping_add(offset[1] as i16) as u16,
        ];
        let step = line_step(
            projectile.map(),
            [
                i32::from(projectile.destination[0] as i16),
                i32::from(projectile.destination[1] as i16),
            ],
        );
        projectile.step[0] = step[0] as i16;
        projectile.step[1] = step[1] as i16;
        if arc {
            let distance = if projectile.step[0] == 0x100 {
                i32::from(projectile.position[0]) - i32::from(projectile.destination[0] as i16)
            } else {
                i32::from(projectile.position[1]) - i32::from(projectile.destination[1] as i16)
            }
            .abs();
            // The arc speed starts at `2 d - 0x14 (d / 2)`: the shot rises
            // and falls back over the distance while the speed grows by
            // `0x14` per tick.
            projectile.price = (distance * 2 - 0x14 * (distance / 2)) as i16;
        }
        Some(slot)
    }

    /// Sets the model frame, offset and launch sound of a projectile by its
    /// owner's type.
    fn init_projectile(&mut self, owner: usize, slot: usize, rng: &mut SmallRng) {
        let Some(kind) = self.units.get(owner).map(|unit| unit.kind) else {
            return;
        };
        let Some(projectile) = self.units.get_mut(slot) else {
            return;
        };
        let x = projectile.position[0];
        match kind {
            UnitKind::Shooter | UnitKind::Barbarian => {
                projectile.frame = 4;
                projectile.position[1] -= 0x10;
                projectile.walk[1] -= 0x10;
                projectile.depth = 2;
                projectile.width = 2;
                self.restart_sound_at(0xe4, 3, x);
            }
            UnitKind::Stoner => {
                projectile.frame = 0;
                self.play_sound_at(0xf3, 2, x);
            }
            UnitKind::Tristoner => {
                projectile.frame = 0;
                self.spawn_projectile(slot, ProjectileSpawn::SideShot { frame: 0 }, rng);
                self.spawn_projectile(slot, ProjectileSpawn::SideShot { frame: 1 }, rng);
                self.play_sound_at(0xe6, 2, x);
            }
            UnitKind::Catapult | UnitKind::FireCatapult => {
                projectile.frame = if kind == UnitKind::Catapult { 2 } else { 3 };
                projectile.position[1] -= 0x28;
                projectile.walk[1] -= 0x28;
                self.play_sound_at(0xe7, 2, x);
            }
            UnitKind::Shot => {
                let shift = if projectile.frame == 0 { -0x10 } else { 0x10 };
                projectile.position[0] += shift;
                projectile.walk[0] += shift;
                projectile.frame = 0;
            }
            _ => {}
        }
    }

    /// Spawns the attack effect of a melee attack: a copy of the attacker
    /// type at the attacker; returns the slot.
    pub(crate) fn spawn_attack_effect(
        &mut self,
        attacker: usize,
        kind: UnitKind,
        rng: &mut SmallRng,
    ) -> Option<usize> {
        let slot = self.free_slot(SlotRange::Projectiles.slots())?;
        self.init_unit(slot, &Spawn::at(kind, [0, 0]), false, rng);
        let owner = self.units.get(attacker)?.clone();
        let effect = self.units.get_mut(slot)?;
        effect.position = owner.position;
        effect.walk = owner.walk;
        effect.heading = owner.heading;
        Some(slot)
    }

    /// Runs the projectile slots when the cursor level allows it.
    pub(crate) fn update_projectiles(&mut self) {
        if self.level >= 2 || self.busy || self.mode == UiMode::Shop {
            return;
        }
        for slot in 40..70 {
            let Some(unit) = self.units.get_mut(slot) else {
                continue;
            };
            if !unit.active() {
                continue;
            }
            unit.timer = unit.timer.wrapping_sub(1);
            if unit.timer != 0 {
                continue;
            }
            unit.timer = unit.period;
            if unit.kind == UnitKind::Shot {
                self.update_shot(slot);
            } else {
                self.update_effect(slot);
            }
        }
    }

    /// Runs a stone, fireball or arrow.
    fn update_shot(&mut self, slot: usize) {
        self.move_unit_step(slot);
        let Some(frame) = self.units.get(slot).map(|unit| unit.frame) else {
            return;
        };
        match frame {
            0 | 1 => {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.rotation[0] = unit.rotation[0].wrapping_add(0x80);
                }
                self.hit_enemies(slot, None);
            }
            2 | 3 => {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.rotation[0] = unit.rotation[0].wrapping_add(0x200);
                    unit.walk[1] = unit.walk[1].wrapping_add(i16::from((unit.price >> 8) as i8));
                    unit.price = unit.price.wrapping_add(0x14);
                }
            }
            4 | 5 => {
                self.move_unit_step(slot);
                self.move_unit_step(slot);
                let Some(unit) = self.units.get_mut(slot) else {
                    return;
                };
                unit.rotation[0] = 0x200;
                if unit.hp > 3 {
                    // A Shooter's arrow hits enemies; a Barbarian's hits players.
                    let hit = if usize::from(unit.damage_row) == UnitKind::Shooter.index() {
                        self.hit_enemies(slot, None)
                    } else {
                        self.hit_players(slot)
                    };
                    if hit {
                        if let Some(unit) = self.units.get_mut(slot) {
                            unit.hp = 2;
                        }
                    }
                }
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.hp = unit.hp.wrapping_sub(1);
                    if unit.hp == 0 {
                        unit.flags = 0;
                    }
                }
            }
            _ => {}
        }
        match frame {
            0 | 1 => {
                let ended = self.units.get_mut(slot).is_some_and(|unit| {
                    unit.hp = unit.hp.wrapping_sub(1);
                    if unit.hp == 0 {
                        unit.flags = 0;
                        unit.death = 0;
                        true
                    } else {
                        false
                    }
                });
                if ended {
                    self.play_sound(0, 2);
                }
            }
            2 | 3 => {
                let Some(unit) = self.units.get_mut(slot) else {
                    return;
                };
                let mut landed = false;
                if i32::from(unit.destination[1]) < i32::from(unit.walk[1]) + 0x200 {
                    landed = true;
                } else {
                    if unit.destination[0] as i16 == unit.position[0] {
                        unit.step[0] = 0;
                    }
                    if unit.destination[1] as i16 == unit.position[1] {
                        unit.step[1] = 0;
                    }
                    if unit.step[0] == 0 && unit.step[1] == 0 {
                        landed = true;
                    }
                }
                if landed {
                    unit.flags = 0;
                    unit.death = 0;
                    self.spawn_explosion(slot);
                }
            }
            _ => {}
        }
    }

    /// Runs an attack effect or a bomb.
    fn update_effect(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        if unit.animation == 7 {
            let owner = self.units.get(usize::from(unit.damage_row));
            if owner.is_some_and(|owner| owner.death != 0 || owner.animation != 2) {
                if let Some(unit) = self.units.get_mut(slot) {
                    unit.flags = 0;
                }
            }
        }
        if unit.kind == UnitKind::Bomb && self.find_contact(&unit, None, 0x14..0x28).is_some() {
            if let Some(unit) = self.units.get_mut(slot) {
                unit.flags = 0;
                unit.death = 0;
            }
            self.spawn_explosion(slot);
            let owner = usize::from(unit.melee_target);
            if let Some(owner) = self.units.get_mut(owner) {
                if owner.active() && owner.kind == UnitKind::Worker {
                    owner.path &= 0x7f;
                }
            }
        }
        self.step_unit_animation(slot);
        if let Some(unit) = self.units.get_mut(slot) {
            if unit.frame_ticks == 0xff {
                unit.flags = 0;
                unit.death = 0;
            }
        }
    }

    /// Hits the enemies whose boxes meet a projectile or explosion probe:
    /// arrows (frame `4` or `5`) hit the first enemy, others every enemy that
    /// is not stunned. Returns whether an arrow hit.
    pub(crate) fn hit_enemies(&mut self, slot: usize, probe: Option<Unit>) -> bool {
        let Some(probe) = probe.or_else(|| self.units.get(slot).cloned()) else {
            return false;
        };
        self.find_contact(&probe, None, 0x14..0x28);
        let arrow = (4..6).contains(&probe.frame);
        for target in self.group.clone() {
            let Some(unit) = self.units.get(target) else {
                continue;
            };
            if !arrow && (unit.flags & STUNNED != 0 || unit.stun != 0) {
                continue;
            }
            let damage = damage_of(
                &self.tables.damage,
                probe.attack,
                probe.damage_row,
                unit.damage_row,
            );
            if let Some(unit) = self.units.get_mut(target) {
                unit.flags |= STUNNED;
                if unit.stun == 0 {
                    unit.stun = STUN_TICKS;
                }
                unit.timer = 0;
                unit.cooldown = damage;
            }
            self.apply_hit(target);
            if arrow {
                return true;
            }
        }
        false
    }

    /// Hits the first player unit that is not stunned whose box meets an
    /// enemy arrow; returns whether it hit.
    fn hit_players(&mut self, slot: usize) -> bool {
        let Some(probe) = self.units.get(slot).cloned() else {
            return false;
        };
        self.find_contact(&probe, None, 0..0x14);
        for target in self.group.clone() {
            let Some(unit) = self.units.get_mut(target) else {
                continue;
            };
            if unit.flags & STUNNED != 0 {
                continue;
            }
            unit.flags |= STUNNED;
            if unit.stun == 0 {
                unit.stun = STUN_TICKS;
            }
            unit.timer = 0;
            let target_row = unit.damage_row;
            unit.cooldown = damage_of(
                &self.tables.damage,
                probe.attack,
                probe.damage_row,
                target_row,
            );
            self.apply_hit(target);
            return true;
        }
        false
    }

    /// Applies the damage a hit stored in the target: hit animation, damage
    /// number, HP and death.
    fn apply_hit(&mut self, target: usize) {
        let Some(unit) = self.units.get_mut(target) else {
            return;
        };
        let damage = unit.cooldown;
        unit.animation = 3;
        let position = [unit.position[0], unit.position[1]];
        self.restart_animation(target);
        self.add_popup(u16::from(damage), position, false);
        let Some(unit) = self.units.get_mut(target) else {
            return;
        };
        let hp = unit.hp.saturating_sub(damage);
        unit.hp = hp;
        let x = unit.position[0];
        if self.selected != -1 {
            self.update_hp_panel();
        }
        if hp == 0 {
            self.kill(target);
        } else {
            self.restart_sound_at(0xe1, 3, x);
        }
    }

    /// Starts an explosion at a projectile's walk position.
    fn spawn_explosion(&mut self, slot: usize) {
        let Some(unit) = self.units.get(slot).cloned() else {
            return;
        };
        let Some(index) = self
            .explosions
            .iter()
            .position(|explosion| explosion.frame == 0xff)
        else {
            return;
        };
        self.restart_sound_at(0xf, 2, unit.position[0]);
        if let Some(explosion) = self.explosions.get_mut(index) {
            *explosion = Explosion {
                position: unit.walk,
                frame: 0,
                hold: 0,
                cell: 0,
                attack: unit.attack,
                damage_row: unit.damage_row,
                draw: None,
            };
        }
    }

    /// Advances the explosions; each hits the enemies in its box once.
    pub(crate) fn update_explosions(&mut self) {
        for index in 0..self.explosions.len() {
            let Some(explosion) = self.explosions.get_mut(index) else {
                continue;
            };
            if explosion.frame == 0xff {
                continue;
            }
            let frost = explosion.damage_row == FROST_ROW;
            let frames = if frost { &FROST_FRAMES } else { &BLAST_FRAMES };
            explosion.draw = None;
            if explosion.frame < 0x40 {
                if explosion.frame <= 10 {
                    if explosion.hold == 0 {
                        explosion.frame += 1;
                        let (_, hold, cell) = frames
                            .get(usize::from(explosion.frame))
                            .copied()
                            .unwrap_or((0, 1, 7));
                        explosion.hold = hold.wrapping_sub(1);
                        explosion.cell = cell;
                    } else {
                        explosion.hold -= 1;
                    }
                    let (style, _, _) = frames
                        .get(usize::from(explosion.frame))
                        .copied()
                        .unwrap_or((0, 1, 7));
                    let sheet = match style {
                        1 => ExplosionSheet::Average,
                        4 => ExplosionSheet::Quarter,
                        _ => ExplosionSheet::Opaque,
                    };
                    explosion.draw = Some(ExplosionDraw {
                        uv: [
                            u16::from(explosion.cell & 3) << 6,
                            (u16::from(explosion.cell & 4) << 3) + if frost { 0x40 } else { 0 },
                        ],
                        offset: if frost { 0x1fa } else { 0x200 },
                        sheet,
                        grey: frost && style == 4,
                    });
                } else {
                    explosion.frame += 1;
                }
            } else {
                explosion.frame = 0xff;
                explosion.hold = 0;
            }
            let hit_frame = if frost { 10 } else { 12 };
            if explosion.frame == hit_frame {
                let probe = Unit {
                    position: [
                        explosion.position[0].wrapping_add(0x100),
                        explosion.position[1].wrapping_add(0x210),
                        explosion.position[2],
                    ],
                    width: if frost { 0x20 } else { 0x40 },
                    depth: 0x20,
                    attack: explosion.attack,
                    damage_row: explosion.damage_row,
                    ..Unit::default()
                };
                self.hit_enemies(0, Some(probe));
            }
        }
    }
}
