//! Moves the player submarine.
//!
//! Input changes the speed step, the depth, the pitch and the yaw; the tilt
//! counters lean the submarine and the camera while the player steers.
//! Motion moves the submarine along its forward axis, keeps it inside the
//! map and above the seabed, explodes touched mines and reloads the tubes.
//!
//! # Warning bits
//!
//! | Bit | Meaning |
//! | --- | --- |
//! | `0x001` | A hull probe lies below the seabed |
//! | `0x002` | The submarine hit the seabed or the map border |
//! | `0x004` | A hull probe touches a mine |
//! | `0x100` | An enemy faces the submarine from behind |
//! | `0x200` | A torpedo approaches from behind |
//! | `0x400` | An enemy has a lock state |
//! | `0x800` | An enemy torpedo runs |

use super::{
    input,
    map::{Mine, EXPLOSION_TICKS},
    math,
    sound::{Sound, MINE_SOUND},
    SubmarineSim,
};
use crate::{data, tables::PlayerStart};
use lifestream_fixed::{Angle, Q12};

/// Highest Y of the submarine: `0x400` world units in Q12.
const MAX_DEPTH: i32 = 0x40_0000;
/// Map border in Q12: `0x800` world units.
const BORDER: i32 = 0x80_0000;
/// Depth change per tick of L1 and L2 in Q12: one world unit.
const DEPTH_STEP: i32 = 0x1000;
/// Pitch limit in angle units.
const PITCH_LIMIT: i32 = 0x3f0;
/// Hull loss of a mine.
const MINE_DAMAGE: i32 = 0x800;
/// Shake kicks of a mine.
const MINE_KICKS: i32 = 6;
/// Tube value of a ready tube.
pub(crate) const TUBE_READY: u32 = 0x2_0000;
/// Tube flag of a reloading tube; the low half counts ticks.
pub(crate) const TUBE_RELOADING: u32 = 0x1_0000;
/// Stop speed step.
const STOP_STEP: i32 = 9;

/// Holds the player submarine.
#[derive(Debug, Clone, Default)]
pub(crate) struct Player {
    /// Position in Q12 world units.
    pub position: [i32; 3],
    /// Hull points, `0x4000` full.
    pub hull: i32,
    /// Pitch, yaw and roll in angle units.
    pub angles: [i16; 3],
    /// Right, up and forward axes in Q12.
    pub axes: [[i32; 3]; 3],
    /// Tilt counters `-16..=16`: pitch, yaw, roll.
    pub tilt: [i16; 3],
    /// Tilt angles of the camera from the tilt tables.
    pub tilt_angles: [i16; 3],
    /// Camera follow angles: pitch, yaw, roll.
    pub follow: [i16; 3],
    /// Speed step `0..=18`.
    pub speed_step: i32,
    /// Speed in Q12 world units per tick.
    pub speed: i32,
    /// Speed per step after the speed scale.
    pub speeds: [i32; 19],
    /// Speed scale in 1/16.
    pub speed_scale: i32,
    /// Model index into [`data::MODELS`].
    pub model: usize,
    /// Torpedo tubes: [`TUBE_RELOADING`] plus ticks, or [`TUBE_READY`].
    pub tubes: [u32; 4],
    /// Warning bits of the tick.
    pub warnings: u32,
    /// Lowest Y in Q12.
    pub floor: i32,
    /// Map cell under the submarine.
    pub cell: usize,
}

impl SubmarineSim {
    /// Places the player at the mission start and starts the camera swing.
    pub(crate) fn place_player(&mut self, start: &PlayerStart) {
        let floor = data::HEADER.floor;
        let player = &mut self.player;
        player.floor = if (0..=15).contains(&floor) {
            floor << 18
        } else {
            0
        };
        player.position = start.position.map(|value| value << 18);
        player.hull = start.hull;
        player.angles = start.angles;
        player.follow = start.angles;
        player.speed_step = data::INITIAL_SPEED_STEP;
        player.speed = data::SPEEDS
            .get(player.speed_step as usize)
            .copied()
            .unwrap_or(0);
        player.speed_scale = start.speed_scale;
        // `(scale * speed) / 16`, truncated toward zero.
        player.speeds = data::SPEEDS.map(|speed| start.speed_scale * speed / 16);
        player.model = usize::try_from(start.model).unwrap_or(0);
        player.cell = math::cell_index(player.position[0], player.position[2]);
        self.start_camera(usize::try_from(start.camera).unwrap_or(0));
    }

    /// Applies the pad to speed, depth, steering, tilt and camera.
    pub(crate) fn control(&mut self) {
        let (held, pressed) = (self.held, self.pressed);
        if !self.outcome.ended() {
            self.change_speed(held);
            if pressed & input::SQUARE != 0 {
                self.fire();
            }
            self.steer(held);
            if pressed & input::R2 != 0 {
                let preset = (self.camera.preset + 1) % 4;
                self.camera.rear_view = false;
                self.camera.preset = preset;
                self.select_preset(preset);
            } else if pressed & input::R1 != 0 {
                self.toggle_rear_view();
            }
        }
        if self.camera.transition.active {
            self.step_transition();
        }
    }

    /// Changes the speed step by triangle and cross within `1..=17`.
    fn change_speed(&mut self, held: u32) {
        let player = &mut self.player;
        let mut step = player.speed_step;
        if held & input::TRIANGLE != 0 {
            step += 1;
        }
        if held & input::CROSS != 0 {
            step -= 1;
        }
        player.speed_step = step.clamp(1, 17);
        player.speed = player
            .speeds
            .get(player.speed_step as usize)
            .copied()
            .unwrap_or(0);
    }

    /// Applies the extra speed steps, depth, pitch, yaw, follow and tilt input.
    fn steer(&mut self, held: u32) {
        let player = &mut self.player;
        let mut step = player.speed_step;
        // Holding triangle at the top step or cross at the bottom step
        // reaches the extra steps.
        if held & input::TRIANGLE != 0 && step == 17 {
            step = 18;
        }
        if held & input::CROSS != 0 && step == 1 {
            step = 0;
        }
        player.speed_step = step;
        player.speed = player.speeds.get(step as usize).copied().unwrap_or(0);
        let mut y = player.position[1];
        if held & input::L1 != 0 {
            y -= DEPTH_STEP;
        }
        if held & input::L2 != 0 {
            y += DEPTH_STEP;
        }
        y = y.max(player.floor).min(MAX_DEPTH);
        let seabed = self
            .map
            .cells
            .get(player.cell)
            .map_or(0, |cell| Q12::from_int(i32::from(cell.base)).0);
        if y < seabed {
            player.position[1] = y;
        }
        let up = held & input::UP != 0;
        let down = held & input::DOWN != 0;
        let right = held & input::RIGHT != 0;
        let left = held & input::LEFT != 0;
        let mut pitch = i32::from(player.angles[0]);
        let mut yaw = i32::from(player.angles[1]);
        if up {
            pitch -= 4;
        }
        if down {
            pitch += 4;
        }
        if right {
            yaw += 8;
        }
        if left {
            yaw -= 8;
        }
        player.angles[0] = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT) as i16;
        player.angles[1] = Angle(yaw).wrap_half().0 as i16;
        let mut follow_pitch = i32::from(player.follow[0]);
        let mut follow_yaw = i32::from(player.follow[1]);
        if up {
            follow_pitch -= 4;
        }
        if down {
            follow_pitch += 4;
        }
        if right {
            follow_yaw += 8;
        }
        if left {
            follow_yaw -= 8;
        }
        let follow_pitch = follow_pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
        let follow_yaw = Angle(follow_yaw).wrap_half().0;
        let preset = self.camera.preset;
        if preset == 3 || preset == 2 || self.camera.rear_view {
            player.follow[0] = follow_pitch as i16;
            player.follow[1] = follow_yaw as i16;
        } else {
            // The camera lags behind the turn up to a limit, then returns
            // to the submarine heading when the stick rests.
            let lag = i32::from(player.follow[0]) - i32::from(player.angles[0]);
            if up || down {
                if !(-0x7f..=0x7f).contains(&lag) {
                    player.follow[0] = follow_pitch as i16;
                }
            } else if lag < 0 {
                player.follow[0] += 4;
            } else if lag > 0 {
                player.follow[0] -= 4;
            }
            let mut lag = i32::from(player.follow[1]) - i32::from(player.angles[1]);
            if lag > 0x1ff {
                lag -= 0x1000;
            }
            if lag < -0x1ff {
                lag += 0x1000;
            }
            if left || right {
                if !(-0xff..=0xff).contains(&lag) {
                    player.follow[1] = follow_yaw as i16;
                }
            } else if lag < 0 {
                player.follow[1] += 8;
            } else if lag > 0 {
                player.follow[1] -= 8;
            }
        }
        let tilting = self.camera.preset_values.follow_tilt && player.speed_step != STOP_STEP;
        let pad = if tilting { held } else { 0 };
        let toward_zero = |value: i16| value - value.signum();
        let mut tilt = player.tilt;
        if pad & input::UP != 0 {
            tilt[0] += 1;
        } else if pad & input::DOWN != 0 {
            tilt[0] -= 1;
        } else {
            tilt[0] = toward_zero(tilt[0]);
        }
        if pad & input::RIGHT != 0 {
            tilt[1] -= 1;
            tilt[2] += 1;
        } else if pad & input::LEFT != 0 {
            tilt[1] += 1;
            tilt[2] -= 1;
        } else {
            tilt[1] = toward_zero(tilt[1]);
            tilt[2] = toward_zero(tilt[2]);
        }
        player.tilt = tilt.map(|value| value.clamp(-16, 16));
        let entry = |table: &[i16; 33], value: i16| table[(value + 16) as usize];
        player.tilt_angles = [
            entry(&data::PITCH_TILTS, player.tilt[0]),
            entry(&data::YAW_TILTS, player.tilt[1]),
            entry(&data::ROLL_TILTS, player.tilt[2]),
        ];
        player.angles[2] = entry(&data::BANK_TILTS, player.tilt[2]);
    }

    /// Moves the submarine, tests the hull probes and reloads the tubes.
    pub(crate) fn move_player(&mut self) {
        let player = &mut self.player;
        player.axes = math::body_axes(player.angles);
        player.warnings = 0;
        let [_, _, forward] = player.axes;
        let next =
            [0, 1, 2].map(|axis| Q12(forward[axis]).mul(player.speed) + player.position[axis]);
        if !(-BORDER..=BORDER).contains(&next[0]) || !(-BORDER..=BORDER).contains(&next[2]) {
            player.warnings = 2;
        } else {
            let index = math::cell_index(next[0], next[2]);
            let seabed = self
                .map
                .cells
                .get(index)
                .map_or(0, |cell| Q12::from_int(i32::from(cell.base)).0);
            if next[1] < seabed {
                player.position = next;
                if next[1] < player.floor {
                    // Surfacing levels the nose.
                    if player.angles[0] > 0 {
                        if player.angles[0] < 0x10 {
                            player.angles[0] = 0;
                            player.follow[0] = 0;
                        } else {
                            player.angles[0] -= 0x10;
                            player.follow[0] -= 0x10;
                        }
                    }
                    player.position[1] = player.floor;
                }
            } else {
                if player.angles[0] < 0 {
                    if player.angles[0] < -0xf {
                        player.angles[0] += 0x10;
                        player.follow[0] += 0x10;
                    } else {
                        player.angles[0] = 0;
                        player.follow[0] = 0;
                    }
                }
                player.warnings = 2;
            }
        }
        player.cell = math::cell_index(player.position[0], player.position[2]);
        let y = Q12(player.position[1]).floor();
        let exploded = self.map.cells.get_mut(player.cell).is_some_and(|cell| {
            if cell.touches_mine(y) {
                cell.mine = Some(Mine::Exploded {
                    ticks: EXPLOSION_TICKS,
                });
                true
            } else {
                false
            }
        });
        if exploded {
            self.player.hull -= MINE_DAMAGE;
            self.kick(MINE_KICKS);
            self.sounds.push(Sound::Play {
                channel: 4,
                id: MINE_SOUND,
            });
        }
        let player = &mut self.player;
        let [_, up, forward] = player.axes;
        let add = |a: [i32; 3], b: [i32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        let sub = |a: [i32; 3], b: [i32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let neg = |a: [i32; 3]| a.map(|value| -value);
        let scale = |a: [i32; 3], factor: i32| a.map(|value| value * factor);
        let half = |a: [i32; 3]| a.map(|value| value / 2);
        let right = player.axes[0];
        let position = player.position;
        let probe = |offset: [i32; 3]| self.map.probe(position, offset);
        // The four diagonal probes only report mines.
        let diagonals = probe(add(forward, up))
            | probe(sub(forward, up))
            | probe(sub(up, forward))
            | probe(sub(neg(up), forward));
        let axial = probe(forward)
            | probe(scale(forward, 2))
            | probe(neg(forward))
            | probe(scale(forward, -2))
            | probe(half(add(forward, right)))
            | probe(half(sub(forward, right)))
            | probe(half(sub(right, forward)))
            | probe(half(sub(neg(right), forward)));
        player.warnings |= (diagonals & !1) | axial;
        for tube in &mut player.tubes {
            *tube = match *tube & 0xffff_0000 {
                0 => data::TUBE_RELOAD as u32 | TUBE_RELOADING,
                TUBE_RELOADING => {
                    let count = (*tube & 0xffff) as i32 - 1;
                    if count < 1 {
                        TUBE_READY
                    } else {
                        count as u32 | TUBE_RELOADING
                    }
                }
                _ => *tube,
            };
        }
    }
}
