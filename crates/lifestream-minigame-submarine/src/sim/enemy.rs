//! Moves the enemy submarines along their paths and runs their lock-on.
//!
//! Each enemy turns toward its current path node, moves along its forward
//! axis and takes the next node inside the node radius. Its distance and
//! direction from the player decide whether it lies in front of the player,
//! faces the player and lies in lock range. The sonar pulse advances its lock
//! state; the nearest locked enemy in front becomes the target of player
//! torpedoes. Enemies that face the player fire when a tube is ready.
//!
//! [`EnemyMotion`] holds whether an enemy moves, stopped, sinks or is gone;
//! [`LockState`] holds its lock-on progress.

use super::{
    math,
    player::{TUBE_READY, TUBE_RELOADING},
    torpedo::{Target, TorpedoState, PLAYER_TORPEDOES},
    SubmarineSim,
};
use crate::{data, tables::Mission};
use lifestream_fixed::{vector, Angle, Q12Vec3, Q12};

/// Enemy slots.
pub(crate) const ENEMY_COUNT: usize = 12;
/// Lock timer of a held state in ticks.
const HOLD_TICKS: i32 = 0x2d;
/// Lock timer of a first echo in ticks.
const ECHO_TICKS: i32 = 0x3c;
/// Map border in Q12: `0x800` world units.
const BORDER: i32 = 0x80_0000;
/// Lowest enemy Y in Q12.
const MAX_DEPTH: i32 = 0x40_0000;
/// Distance in world units within which an enemy fires.
const FIRE_RANGE: i32 = 0x200;

/// Selects whether an enemy moves, stopped, sinks or is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum EnemyMotion {
    /// The slot holds no enemy, or the enemy sank to the seabed (raw flags `0`).
    #[default]
    Gone,
    /// The enemy moves along its path (raw flag `0x01`).
    Moving,
    /// The enemy stopped at the map border (raw flag `0x02`).
    Stopped,
    /// The enemy sinks to the seabed (raw flag `0x20`).
    Sinking,
}

impl Enemy {
    /// Reports whether the enemy floats: it moves or stopped at the border.
    pub(crate) fn afloat(&self) -> bool {
        matches!(self.motion, EnemyMotion::Moving | EnemyMotion::Stopped)
    }
}

/// Selects the lock-on progress of an enemy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LockState {
    /// The sonar has not found the enemy (raw `0x000`).
    #[default]
    Unseen,
    /// The sonar pulse found the enemy once (raw `0x100`).
    Echo,
    /// The pulse passed the enemy (raw `0x200`).
    Seen,
    /// A second pulse locked the enemy (raw `0x400`).
    Locked,
    /// The enemy is the target of player torpedoes (raw `0x800`).
    Target,
}

/// Holds an enemy submarine.
#[derive(Debug, Clone, Default)]
pub(crate) struct Enemy {
    /// Position in Q12 world units.
    pub position: [i32; 3],
    /// Hull points.
    pub hull: i32,
    /// Forward axis in Q12.
    pub forward: [i32; 3],
    /// Pitch, yaw and roll in angle units.
    pub angles: [i16; 3],
    /// Pitch and yaw toward the path node.
    pub target_angles: [i16; 2],
    /// Speed in Q12 world units per tick.
    pub speed: i32,
    /// Speed the enemy approaches.
    pub target_speed: i32,
    /// Whether the enemy moves, stopped, sinks or is gone.
    pub motion: EnemyMotion,
    /// Whether the enemy lies in front of the player.
    pub in_front: bool,
    /// Whether the enemy faces the player.
    pub facing: bool,
    /// Whether the enemy lies in lock range.
    pub in_range: bool,
    /// Lock-on progress.
    pub lock: LockState,
    /// Lock timer in ticks.
    pub lock_timer: i32,
    /// Distance from the player in world units.
    pub distance: i32,
    /// Dot product of the direction from the player with the player's forward axis, Q12.
    pub ahead: i32,
    /// Dot product of the direction from the player with the player's right axis, Q12.
    pub side: i32,
    /// Position relative to the player in world units.
    pub relative: [i16; 3],
    /// Model index into [`data::MODELS`].
    pub model: usize,
    /// Current path node.
    pub node: usize,
    /// Distance from the path node in world units.
    pub node_distance: i32,
    /// Torpedo tubes, see [`TUBE_READY`].
    pub tubes: [u32; 4],
}

/// Returns the pitch and yaw of a direction toward a target, computed
/// through the horizontal length and the cross product with the up axis.
///
/// With `fallback`, a cross product of zero length repeats with the
/// [`data::FALLBACK_AXES`]; torpedoes use it, enemies do not.
pub(crate) fn aim(vector: [i32; 3], fallback: bool) -> [i16; 2] {
    let (unit, _) = math::direction(vector);
    let mut side = vector::cross_f32(unit, data::UP_AXIS).to_array();
    if math::normalize(&mut side) == 0 && fallback {
        for axis in data::FALLBACK_AXES {
            side = vector::cross_f32(unit, axis).to_array();
            if math::normalize(&mut side) != 0 {
                break;
            }
        }
    }
    let horizontal = math::sqrt(unit[0] * unit[0] + unit[2] * unit[2]);
    let pitch = math::heading(unit[1], horizontal);
    let yaw = math::heading(side[2], side[0]);
    [(-pitch) as i16, (-yaw) as i16]
}

/// Returns the angle `current` turned toward `target` by `step` units.
fn turn(current: i16, target: i16, step: i32) -> i16 {
    let from = (i32::from(current) + 0x1000) & 0xfff;
    let difference = Angle(((i32::from(target) + 0x1000) & 0xfff) - from)
        .wrap_half()
        .0;
    let change = step * difference.signum();
    Angle(from + change).wrap_half().0 as i16
}

impl SubmarineSim {
    /// Fills the enemy slots of a mission and counts the active enemies.
    pub(crate) fn load_enemies(&mut self, mission: &Mission) {
        self.enemy_count = 0;
        self.sunk = 0;
        self.sinking = 0;
        self.enemy_hull = 0;
        for (enemy, start) in self.enemies.iter_mut().zip(mission.enemies.iter()) {
            *enemy = Enemy {
                position: start.position.map(|value| value << 18),
                hull: start.hull,
                angles: start.angles,
                speed: start.speed,
                target_speed: start.target_speed,
                motion: if start.active {
                    EnemyMotion::Moving
                } else {
                    EnemyMotion::Gone
                },
                ..Enemy::default()
            };
            if start.active {
                enemy.node = usize::try_from(start.node).unwrap_or(0);
                enemy.model = usize::try_from(start.model).unwrap_or(0);
                self.enemy_count += 1;
                self.enemy_hull += start.hull;
            }
        }
    }

    /// Returns the Q12 position of a path node of the mission.
    fn node_position(&self, node: usize) -> [i32; 3] {
        data::MISSIONS
            .get(self.mission)
            .and_then(|mission| mission.path.get(node))
            .map_or([0; 3], |node| node.position.map(|value| value << 18))
    }

    /// Turns each moving or stopped enemy's target angles toward its node.
    pub(crate) fn steer_enemies(&mut self) {
        for index in 0..ENEMY_COUNT {
            let enemy = &self.enemies[index];
            if !enemy.afloat() {
                continue;
            }
            let node = self.node_position(enemy.node);
            let vector = [0, 1, 2].map(|axis| Q12(node[axis] - enemy.position[axis]).floor());
            self.enemies[index].target_angles = aim(vector, false);
        }
    }

    /// Moves the enemies, sinks the broken ones, runs the lock states and
    /// fires their torpedoes.
    pub(crate) fn update_enemies(&mut self) {
        for index in 0..ENEMY_COUNT {
            self.update_enemy(index);
        }
    }

    /// Updates an enemy slot.
    fn update_enemy(&mut self, index: usize) {
        let enemy = &mut self.enemies[index];
        if enemy.afloat() {
            enemy.angles[0] = turn(enemy.angles[0], enemy.target_angles[0], 4);
            enemy.angles[1] = turn(enemy.angles[1], enemy.target_angles[1], 8);
            let wrap = |angle: i16| (i32::from(angle) + 0x1000) & 0xfff;
            enemy.forward = math::forward(wrap(enemy.angles[0]), wrap(enemy.angles[1]));
        }
        if enemy.motion != EnemyMotion::Moving {
            if enemy.motion == EnemyMotion::Sinking {
                let cell = math::cell_index(enemy.position[0], enemy.position[2]);
                let seabed = self
                    .map
                    .cells
                    .get(cell)
                    .map_or(0, |cell| Q12::from_int(i32::from(cell.base)).0);
                if enemy.position[1] < seabed {
                    enemy.position[1] += 0x800;
                    if enemy.angles[0] > -0x300 {
                        enemy.angles[0] -= 4;
                    }
                    if enemy.angles[2] > -0x300 {
                        enemy.angles[2] -= 4;
                        // The drift uses a quarter of the forward axis,
                        // truncated toward zero.
                        enemy.position[0] += enemy.forward[0] / 4;
                        enemy.position[2] += enemy.forward[2] / 4;
                    }
                } else {
                    enemy.motion = EnemyMotion::Gone;
                    self.sunk += 1;
                    self.sinking -= 1;
                }
            }
        } else {
            let next = [0, 1, 2]
                .map(|axis| enemy.position[axis] + Q12(enemy.forward[axis]).mul(enemy.speed));
            let inside = (-BORDER..=BORDER).contains(&next[0])
                && (0..=MAX_DEPTH).contains(&next[1])
                && (-BORDER..=BORDER).contains(&next[2]);
            if !inside {
                enemy.motion = EnemyMotion::Stopped;
                return;
            }
            enemy.position = next;
            let difference = enemy.target_speed - enemy.speed;
            let change = if !(-8..=8).contains(&difference) {
                difference / 8
            } else {
                difference.signum()
            };
            enemy.speed += change;
        }
        if self.enemies[index].motion == EnemyMotion::Moving {
            let enemy = &self.enemies[index];
            let node = self.node_position(enemy.node);
            let vector = [0, 1, 2].map(|axis| Q12(node[axis] - enemy.position[axis]).floor());
            let squared = vector.iter().map(|value| value * value).sum();
            self.enemies[index].node_distance = math::sqrt(squared);
        }
        if !self.enemies[index].afloat() {
            return;
        }
        self.relate_enemy(index);
        let enemy = &mut self.enemies[index];
        if enemy.hull < 1 {
            // Sinking clears the relation flags with the motion.
            enemy.motion = EnemyMotion::Sinking;
            enemy.in_front = false;
            enemy.facing = false;
            enemy.in_range = false;
            enemy.lock = LockState::Unseen;
            enemy.lock_timer = 0;
            enemy.hull = 0;
            self.sinking += 1;
            return;
        }
        let parameters = data::PATH_PARAMETERS.get(enemy.node);
        if parameters.is_some_and(|node| enemy.node_distance < node.radius) {
            let next = data::MISSIONS
                .get(self.mission)
                .and_then(|mission| mission.path.get(enemy.node))
                .map_or(0, |node| usize::try_from(node.next).unwrap_or(0));
            enemy.node = next;
            enemy.target_speed = data::PATH_PARAMETERS.get(next).map_or(0, |node| node.speed);
        }
        if enemy.facing && self.enemy_fire && enemy.lock != LockState::Unseen {
            if let Some(tube) = enemy.tubes.iter().position(|tube| *tube == TUBE_READY) {
                self.enemy_fire_tube(index, tube);
            }
        }
        self.step_lock(index);
        let enemy = &mut self.enemies[index];
        for tube in &mut enemy.tubes {
            *tube = if *tube & TUBE_RELOADING != 0 {
                let count = (*tube & 0xffff).wrapping_sub(1) & 0xffff;
                if count == 0 {
                    TUBE_READY
                } else {
                    count | TUBE_RELOADING
                }
            } else if *tube & TUBE_READY == 0 {
                TUBE_RELOADING | 0x60
            } else {
                *tube
            };
        }
    }

    /// Computes an enemy's position relative to the player, its distance
    /// and the front and facing flags.
    fn relate_enemy(&mut self, index: usize) {
        let player = &self.player;
        let [right, _, forward] = player.axes;
        let enemy = &mut self.enemies[index];
        let relative =
            [0, 1, 2].map(|axis| Q12(enemy.position[axis] - player.position[axis]).floor());
        enemy.relative = relative.map(|value| value as i16);
        let (unit, distance) = math::direction(relative);
        let unit = unit.map(|value| i32::from(value as i16));
        enemy.distance = distance;
        let ahead = Q12Vec3::from(unit).dot(forward);
        enemy.in_front = ahead >= data::FRONT_LIMIT;
        enemy.ahead = ahead;
        enemy.side = Q12Vec3::from(unit).dot(right);
        let facing = Q12Vec3::from(unit.map(|value| -value)).dot(enemy.forward);
        enemy.facing = facing >= data::FACING_LIMIT;
    }

    /// Advances an enemy's lock state with the sonar pulse.
    fn step_lock(&mut self, index: usize) {
        let values = &self.camera.preset_values;
        let (range, width) = (values.lock_range, values.pulse_width);
        let (pulse_active, pulse_radius) = (self.pulse_active, self.pulse_radius);
        let enemy = &mut self.enemies[index];
        if range < enemy.distance {
            enemy.in_range = false;
            enemy.lock = LockState::Unseen;
            enemy.lock_timer = 0;
        } else {
            enemy.in_range = true;
            if pulse_active {
                let behind = pulse_radius - enemy.distance;
                if behind < 0 || width < behind {
                    if enemy.lock == LockState::Echo {
                        enemy.lock = LockState::Seen;
                        enemy.lock_timer = HOLD_TICKS;
                    }
                } else {
                    match enemy.lock {
                        LockState::Seen => {
                            enemy.lock = LockState::Locked;
                            enemy.lock_timer = HOLD_TICKS;
                        }
                        LockState::Unseen => {
                            enemy.lock = LockState::Echo;
                            enemy.lock_timer = ECHO_TICKS;
                        }
                        LockState::Locked | LockState::Target => enemy.lock_timer = HOLD_TICKS,
                        LockState::Echo => {}
                    }
                }
            }
        }
        enemy.lock_timer -= 1;
        if enemy.lock_timer >= 0 {
            return;
        }
        match enemy.lock {
            LockState::Seen | LockState::Echo => enemy.lock = LockState::Unseen,
            LockState::Locked => {
                enemy.lock = LockState::Seen;
                enemy.lock_timer = HOLD_TICKS;
                return;
            }
            LockState::Target => {
                enemy.lock = LockState::Locked;
                enemy.lock_timer = HOLD_TICKS;
                return;
            }
            LockState::Unseen => {}
        }
        enemy.lock_timer = 0;
    }

    /// Keeps the torpedo target or picks the nearest locked enemy in front.
    pub(crate) fn select_target(&mut self) {
        if let Some(enemy) = self
            .enemies
            .iter_mut()
            .find(|enemy| enemy.lock == LockState::Target)
        {
            if !enemy.in_range {
                enemy.lock = LockState::Unseen;
                enemy.lock_timer = 0;
            } else if enemy.in_front {
                return;
            } else {
                enemy.lock = LockState::Seen;
                enemy.lock_timer = HOLD_TICKS;
            }
        }
        let nearest = self
            .enemies
            .iter_mut()
            .filter(|enemy| enemy.in_front && enemy.in_range && enemy.lock == LockState::Locked)
            .fold(None::<&mut Enemy>, |best, enemy| match best {
                Some(best) if best.distance <= enemy.distance => Some(best),
                _ => Some(enemy),
            });
        if let Some(enemy) = nearest {
            enemy.lock = LockState::Target;
            enemy.lock_timer = HOLD_TICKS;
        }
    }

    /// Fires an enemy torpedo from a ready tube at the player when the enemy
    /// lies within fire range and an enemy torpedo slot is free.
    fn enemy_fire_tube(&mut self, index: usize, tube: usize) {
        let Some(slot) = (PLAYER_TORPEDOES..self.torpedoes.len())
            .find(|slot| self.torpedoes[*slot].state == TorpedoState::Free)
        else {
            return;
        };
        let enemy = &self.enemies[index];
        if enemy.distance >= FIRE_RANGE {
            return;
        }
        let (position, angles) = (enemy.position, enemy.angles);
        let target = self.player.position;
        let speed = data::HEADER.enemy_torpedo_speed / 2;
        self.launch(slot, position, target, angles, speed, Target::Player);
        self.enemies[index].tubes[tube] = 0;
    }
}
