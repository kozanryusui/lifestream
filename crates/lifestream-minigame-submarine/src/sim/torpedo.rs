//! Moves the torpedoes of the player and the enemies.
//!
//! Torpedoes steer toward their target, spin, speed up to their top speed and
//! leave a trail of five samples. They explode on mines and the seabed, hit
//! their target within the hit radius and expire after their timer.
//!
//! [`TorpedoState`] names the slot states with their raw values.

use super::{
    enemy::{aim, LockState},
    map::{Mine, EXPLOSION_TICKS},
    math,
    player::TUBE_READY,
    sound::{Sound, HIT_SOUND, LAUNCH_SOUND, MINE_SOUND},
    SubmarineSim,
};
use crate::data;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

/// Torpedo slots.
pub(crate) const TORPEDO_COUNT: usize = 32;
/// Slots of player torpedoes; the rest belong to the enemies.
pub(crate) const PLAYER_TORPEDOES: usize = 16;
/// Names the state of a torpedo slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TorpedoState {
    /// State `0x01`: free slot.
    #[default]
    Free,
    /// State `0x02`: running toward the target.
    Running,
    /// State `0x04`: lost the target.
    Lost,
    /// State `0x08`: exploded on a mine or the seabed.
    Exploded,
    /// State `0x10`: expired.
    Expired,
    /// State `0x20`: hit the target.
    Hit,
}
/// Map border in Q12: `0x800` world units.
const BORDER: i32 = 0x80_0000;
/// Lowest torpedo Y in Q12.
const MAX_DEPTH: i32 = 0x40_0000;
/// Ticks of a running torpedo.
const LIFETIME: i32 = 0x30;
/// Ticks an end state shows.
const END_TICKS: i32 = 0xc;
/// Hull loss of a hit.
const HIT_DAMAGE: i32 = 0x200;
/// Hit radius in world units.
const HIT_RADIUS: i32 = 0x20;
/// Smallest dot product, in Q12, of a target that still lies ahead.
const AHEAD_LIMIT: i32 = 0x800;
/// Roll change per tick in angle units.
const SPIN: i16 = 0x100;
/// Trail samples per torpedo.
pub(crate) const TRAIL_SAMPLES: usize = 5;

/// Names the target of a torpedo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Target {
    /// No target.
    #[default]
    None,
    /// The player submarine.
    Player,
    /// An enemy slot.
    Enemy(usize),
}

/// Holds a torpedo.
#[derive(Debug, Clone)]
pub(crate) struct Torpedo {
    /// Position in Q12 world units.
    pub position: [i32; 3],
    /// Target position in Q12 world units.
    pub target_position: [i32; 3],
    /// Pitch, yaw and roll in angle units.
    pub angles: [i16; 3],
    /// Right, up and forward axes in Q12.
    pub axes: [[i32; 3]; 3],
    /// Pitch and yaw toward the target.
    pub target_angles: [i16; 2],
    /// Distance from the player in world units.
    pub distance: i32,
    /// Dot product, in Q12, of the direction from the player with the player's right axis, negated.
    pub side: i32,
    /// Dot product, in Q12, of the direction from the player with the player's forward axis.
    pub ahead: i32,
    /// Distance from the target in world units.
    pub target_distance: i32,
    /// Dot product, in Q12, of the forward axis with the direction to the target.
    pub on_course: i32,
    /// Top speed in Q12 world units per tick.
    pub top_speed: i32,
    /// Speed in Q12 world units per tick.
    pub speed: i32,
    /// Ticks left in the state.
    pub timer: i32,
    /// Hit radius in world units.
    pub radius: i32,
    /// State of the slot.
    pub state: TorpedoState,
    /// Map cell under the torpedo, unclamped.
    pub cell: i32,
    /// Target of the torpedo: none, the player submarine or an enemy slot.
    pub target: Target,
    /// Ticks until the next trail sample.
    pub trail_timer: i32,
    /// Trail samples in world units, newest first.
    pub trail: [[i16; 3]; TRAIL_SAMPLES],
}

impl Default for Torpedo {
    fn default() -> Self {
        Self {
            position: [0; 3],
            target_position: [0; 3],
            angles: [0; 3],
            axes: [[0; 3], [0; 3], [0, 0, 0x1000]],
            target_angles: [0; 2],
            distance: 0,
            side: 0,
            ahead: 0,
            target_distance: 0,
            on_course: 0,
            top_speed: 0,
            speed: 0,
            timer: LIFETIME,
            radius: HIT_RADIUS,
            state: TorpedoState::Free,
            cell: 0,
            target: Target::None,
            trail_timer: 0,
            trail: [[0; 3]; TRAIL_SAMPLES],
        }
    }
}

/// Returns the step toward an angle difference: a sixteenth, an eighth, a
/// quarter or a half of it, the first that is not zero, else the difference.
fn approach(difference: i32) -> i32 {
    for divisor in [16, 8, 4, 2] {
        let step = difference / divisor;
        if step != 0 {
            return step;
        }
    }
    difference
}

impl SubmarineSim {
    /// Clears every torpedo slot and sets the top speeds.
    pub(crate) fn clear_torpedoes(&mut self) {
        for (slot, torpedo) in self.torpedoes.iter_mut().enumerate() {
            *torpedo = Torpedo {
                top_speed: if slot < PLAYER_TORPEDOES {
                    data::HEADER.player_torpedo_speed
                } else {
                    data::HEADER.enemy_torpedo_speed
                },
                ..Torpedo::default()
            };
        }
        self.misses = 0;
    }

    /// Starts a torpedo in a slot.
    pub(crate) fn launch(
        &mut self,
        slot: usize,
        position: [i32; 3],
        target_position: [i32; 3],
        angles: [i16; 3],
        speed: i32,
        target: Target,
    ) {
        let Some(torpedo) = self.torpedoes.get_mut(slot) else {
            return;
        };
        torpedo.position = position;
        torpedo.target_position = target_position;
        torpedo.angles = angles;
        torpedo.speed = speed;
        torpedo.timer = LIFETIME;
        torpedo.state = TorpedoState::Running;
        torpedo.target = target;
        torpedo.trail_timer = data::TRAIL_PERIOD;
        let sample = position.map(|value| Q12(value).floor() as i16);
        torpedo.trail = [sample; TRAIL_SAMPLES];
    }

    /// Fires a player torpedo from a ready tube at the target enemy.
    ///
    /// Odd tubes sit on the left side. The torpedo starts at least at half
    /// its top speed.
    pub(crate) fn fire(&mut self) {
        let Some(tube) = self
            .player
            .tubes
            .iter()
            .position(|tube| *tube == TUBE_READY)
        else {
            return;
        };
        let Some(slot) =
            (0..PLAYER_TORPEDOES).find(|slot| self.torpedoes[*slot].state == TorpedoState::Free)
        else {
            return;
        };
        let Some(target) = self
            .enemies
            .iter()
            .position(|enemy| enemy.lock == LockState::Target)
        else {
            return;
        };
        let player = &self.player;
        let values = &self.camera.preset_values;
        let [right, up, _] = player.axes;
        let side = if tube & 1 != 0 {
            -values.tube_side
        } else {
            values.tube_side
        };
        let position = [0, 1, 2]
            .map(|axis| right[axis] * side + up[axis] * values.tube_up + player.position[axis]);
        let top = data::HEADER.player_torpedo_speed;
        let speed = if player.speed <= top / 2 {
            top / 2
        } else {
            player.speed
        };
        let (angles, enemy_position) = (player.angles, self.enemies[target].position);
        self.launch(
            slot,
            position,
            enemy_position,
            angles,
            speed,
            Target::Enemy(target),
        );
        self.player.tubes[tube] = 0;
        self.sounds.push(Sound::Play {
            channel: 4,
            id: LAUNCH_SOUND,
        });
    }

    /// Returns the position of a torpedo target.
    fn target_position(&self, target: Target) -> Option<[i32; 3]> {
        match target {
            Target::None => None,
            Target::Player => Some(self.player.position),
            Target::Enemy(index) => self.enemies.get(index).map(|enemy| enemy.position),
        }
    }

    /// Returns the hull of a torpedo target.
    fn target_hull(&self, target: Target) -> Option<i32> {
        match target {
            Target::None => None,
            Target::Player => Some(self.player.hull),
            Target::Enemy(index) => self.enemies.get(index).map(|enemy| enemy.hull),
        }
    }

    /// Moves every torpedo and runs its state.
    pub(crate) fn update_torpedoes(&mut self) {
        for slot in 0..TORPEDO_COUNT {
            self.aim_torpedo(slot);
        }
        for slot in 0..TORPEDO_COUNT {
            self.update_torpedo(slot);
        }
    }

    /// Computes the target distance and target angles of a torpedo.
    fn aim_torpedo(&mut self, slot: usize) {
        let torpedo = &mut self.torpedoes[slot];
        let vector = [0, 1, 2]
            .map(|axis| Q12(torpedo.target_position[axis] - torpedo.position[axis]).floor());
        let (_, distance) = math::direction(vector);
        torpedo.target_distance = distance;
        torpedo.target_angles = aim(vector, true);
    }

    /// Steers a running torpedo toward its target angles.
    fn steer_torpedo(&mut self, slot: usize) {
        let torpedo = &mut self.torpedoes[slot];
        for (axis, target) in [(0, torpedo.target_angles[0]), (1, torpedo.target_angles[1])] {
            let current = (i32::from(torpedo.angles[axis]) + 0x1000) & 0xfff;
            let difference = Angle(((i32::from(target) + 0x1000) & 0xfff) - current)
                .wrap_half()
                .0;
            let step = if difference == 0 {
                0
            } else {
                approach(difference)
            };
            torpedo.angles[axis] = Angle(current + step).wrap_half().0 as i16;
        }
        torpedo.angles[2] = (torpedo.angles[2].wrapping_add(SPIN)) & 0xfff;
        torpedo.axes = math::body_axes(torpedo.angles);
        let wanted = math::forward(
            i32::from(torpedo.target_angles[0]),
            i32::from(torpedo.target_angles[1]),
        );
        let forward = torpedo.axes[2];
        torpedo.on_course = Q12Vec3::from(forward).dot(wanted);
        let (column, row) = math::cell_of(torpedo.position[0], torpedo.position[2]);
        torpedo.cell = column + row * 0x40;
        let difference = torpedo.top_speed - torpedo.speed;
        torpedo.speed += if difference >= 5 {
            difference / 4
        } else if difference >= 1 {
            1
        } else if difference < 0 {
            -1
        } else {
            0
        };
    }

    /// Updates a torpedo slot.
    fn update_torpedo(&mut self, slot: usize) {
        if self.torpedoes[slot].state == TorpedoState::Running {
            self.steer_torpedo(slot);
        }
        let torpedo = &mut self.torpedoes[slot];
        let mut next = torpedo.position;
        if matches!(torpedo.state, TorpedoState::Running | TorpedoState::Lost) {
            let forward = torpedo.axes[2];
            next = [0, 1, 2].map(|axis| next[axis] + Q12(forward[axis]).mul(torpedo.speed));
        }
        let inside = (-BORDER..=BORDER).contains(&next[0])
            && (-BORDER..=BORDER).contains(&next[2])
            && (0..=MAX_DEPTH).contains(&next[1]);
        if inside {
            torpedo.position = next;
        } else {
            torpedo.state = TorpedoState::Free;
            torpedo.timer = 0;
            torpedo.target = Target::None;
        }
        if matches!(torpedo.state, TorpedoState::Running | TorpedoState::Lost) {
            torpedo.trail_timer -= 1;
            if torpedo.trail_timer < 1 {
                torpedo.trail.rotate_right(1);
                torpedo.trail[0] = torpedo.position.map(|value| Q12(value).floor() as i16);
                torpedo.trail_timer = data::TRAIL_PERIOD;
            }
            self.relate_torpedo(slot);
            self.collide_torpedo(slot);
        }
        self.step_torpedo(slot);
    }

    /// Computes a torpedo's distance and direction from the player.
    fn relate_torpedo(&mut self, slot: usize) {
        let [right, _, forward] = self.player.axes;
        let player = self.player.position;
        let torpedo = &mut self.torpedoes[slot];
        let relative = [0, 1, 2].map(|axis| Q12(torpedo.position[axis] - player[axis]).floor());
        let (unit, distance) = math::direction(relative);
        torpedo.distance = distance;
        let unit = unit.map(|value| i32::from(value as i16));
        // The original uses the Y component in place of Z for both products.
        let skewed = [unit[0], unit[1], unit[1]];
        torpedo.ahead = Q12Vec3::from(skewed).dot(forward);
        torpedo.side = Q12Vec3::from(skewed.map(|value| -value)).dot(right);
    }

    /// Explodes a torpedo on a live mine or the seabed of its cell.
    fn collide_torpedo(&mut self, slot: usize) {
        let torpedo = &self.torpedoes[slot];
        let y = Q12(torpedo.position[1]).floor();
        let cell = torpedo.cell;
        let Some(map_cell) = self.map.cell(cell) else {
            return;
        };
        let mine = map_cell.touches_mine(y);
        let seabed = i32::from(map_cell.base) - y < 0;
        if mine {
            if let Some(map_cell) = self.map.cell_mut(cell) {
                map_cell.mine = Some(Mine::Exploded {
                    ticks: EXPLOSION_TICKS,
                });
            }
            self.sounds.push(Sound::Play {
                channel: 4,
                id: MINE_SOUND,
            });
        }
        if mine || seabed {
            let torpedo = &mut self.torpedoes[slot];
            torpedo.state = TorpedoState::Exploded;
            torpedo.timer = END_TICKS;
            torpedo.target = Target::None;
        }
    }

    /// Runs the state of a torpedo.
    fn step_torpedo(&mut self, slot: usize) {
        let player_torpedo = slot < PLAYER_TORPEDOES;
        let state = self.torpedoes[slot].state;
        match state {
            TorpedoState::Running => {
                let torpedo = &self.torpedoes[slot];
                if torpedo.timer < 1 {
                    let torpedo = &mut self.torpedoes[slot];
                    torpedo.state = TorpedoState::Expired;
                    torpedo.target = Target::None;
                    torpedo.timer = END_TICKS;
                    if player_torpedo {
                        self.misses += 1;
                    }
                    return;
                }
                let target = torpedo.target;
                if torpedo.target_distance < torpedo.radius {
                    if target != Target::None {
                        self.sounds.push(Sound::Play {
                            channel: 4,
                            id: HIT_SOUND,
                        });
                        match target {
                            Target::Player => {
                                self.kick(1);
                                self.player.hull -= HIT_DAMAGE;
                            }
                            Target::Enemy(index) => {
                                if let Some(enemy) = self.enemies.get_mut(index) {
                                    enemy.hull -= HIT_DAMAGE;
                                }
                            }
                            Target::None => {}
                        }
                    }
                    let torpedo = &mut self.torpedoes[slot];
                    torpedo.target = Target::None;
                    torpedo.state = TorpedoState::Hit;
                    torpedo.timer = END_TICKS;
                } else if torpedo.on_course < AHEAD_LIMIT
                    || self.target_hull(target).is_some_and(|hull| hull < 1)
                {
                    let torpedo = &mut self.torpedoes[slot];
                    torpedo.state = TorpedoState::Lost;
                    torpedo.target = Target::None;
                    torpedo.timer = torpedo.timer.min(0x20);
                    if player_torpedo {
                        self.misses += 1;
                    }
                } else if let Some(position) = self.target_position(target) {
                    self.torpedoes[slot].target_position = position;
                }
                self.torpedoes[slot].timer -= 1;
            }
            TorpedoState::Lost => {
                let torpedo = &mut self.torpedoes[slot];
                if torpedo.timer < 1 {
                    torpedo.state = TorpedoState::Expired;
                    torpedo.timer = END_TICKS;
                } else {
                    if torpedo.target_distance < torpedo.radius {
                        torpedo.state = TorpedoState::Expired;
                        torpedo.timer = END_TICKS;
                    }
                    torpedo.timer -= 1;
                }
            }
            TorpedoState::Exploded | TorpedoState::Expired | TorpedoState::Hit => {
                let torpedo = &mut self.torpedoes[slot];
                torpedo.timer -= 1;
                if torpedo.timer < 1 {
                    torpedo.state = TorpedoState::Free;
                    torpedo.timer = 0;
                    torpedo.target = Target::None;
                }
            }
            TorpedoState::Free => {}
        }
    }
}
