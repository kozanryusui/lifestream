//! Holds the map cells: seabed heights and mines.
//!
//! The map is a grid of 64 by 64 cells of 64 world units. Each cell keeps a
//! current floor height that eases toward its target, the floor height at
//! start, a mine height and mine flags. Collision tests read the start
//! height; the altitude line reads the current height. Heights are world
//! units below the surface (Y down).
//!
//! # Cell index
//!
//! Cell `row * 64 + column` covers X `(column - 32) * 64` and Z
//! `(32 - row) * 64` in world units. [`super::math::cell_of`] maps positions.

use super::{math, SubmarineSim};
use crate::{data, tables::Mission};
use lifestream_fixed::Q12;

use rand::{rngs::SmallRng, RngExt};

/// Cells per map side.
pub(crate) const SIDE: usize = 64;
/// Ticks an exploded mine keeps its cell before the cell clears.
pub(crate) const EXPLOSION_TICKS: u8 = 0x80;
/// Highest floor height in world units.
const MAX_HEIGHT: i32 = 0x400;

/// Selects the mine of a map cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mine {
    /// A mine that explodes on contact (raw flag `0x2000`).
    Live,
    /// An exploded mine (raw flag `0x8000`); the cell clears after the ticks run out.
    Exploded {
        /// Ticks until the cell clears.
        ticks: u8,
    },
}

/// Holds a map cell.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cell {
    /// Current floor height in world units.
    pub height: u16,
    /// Mine of the cell.
    pub mine: Option<Mine>,
    /// Mine height in world units, later the floor height to restore.
    pub mine_height: u16,
    /// Floor height at start in world units.
    pub base: u16,
}

impl Cell {
    /// Returns whether the cell holds a live mine.
    pub(crate) fn live_mine(&self) -> bool {
        self.mine == Some(Mine::Live)
    }

    /// Returns whether a Y in world units touches the live mine: within 64
    /// units above the mine height.
    pub(crate) fn touches_mine(&self, y: i32) -> bool {
        let above = y - i32::from(self.mine_height);
        self.live_mine() && -0x40 < above && above < 0
    }
}

/// Holds the mission map.
#[derive(Debug, Clone)]
pub(crate) struct Map {
    /// Cells by index.
    pub cells: Vec<Cell>,
    /// Height digit per cell before the height offset, for the terrain mesh.
    pub digits: Vec<u8>,
    /// Mine positions in world units and their cell index, in scatter order.
    pub mines: Vec<([i32; 3], usize)>,
}

impl Map {
    /// Creates the map of a mission with the header's height offset.
    pub(crate) fn new(mission: &Mission) -> Self {
        let offset = data::HEADER.height_offset.clamp(0, 15);
        let digits: Vec<u8> = mission.heights.iter().flatten().copied().collect();
        let cells = digits
            .iter()
            .map(|digit| {
                // `(digit + offset)` clamps to `0..=16`; a cell is 64 units deep per step.
                let height = ((i32::from(*digit as i8) + offset).clamp(0, 0x10) << 6) as u16;
                Cell {
                    height,
                    mine: None,
                    mine_height: height,
                    base: height,
                }
            })
            .collect();
        Self {
            cells,
            digits,
            mines: Vec::new(),
        }
    }

    /// Returns the cell at an index, `None` outside the map.
    pub(crate) fn cell(&self, index: i32) -> Option<&Cell> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.cells.get(index))
    }

    /// Returns the mutable cell at an index, `None` outside the map.
    pub(crate) fn cell_mut(&mut self, index: i32) -> Option<&mut Cell> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.cells.get_mut(index))
    }

    /// Eases each cell's current height toward its target and counts down
    /// exploded mines.
    ///
    /// The target is the start height. A cleared mine restores the mine
    /// height to the start height.
    pub(crate) fn ease(&mut self) {
        for cell in &mut self.cells {
            let current = i32::from(cell.height);
            let target = i32::from(cell.base);
            if current < target {
                cell.height = (current + if target - current < 3 { 1 } else { 2 }) as u16;
            } else {
                let difference = current - target;
                cell.height = (current - if difference < 5 { 1 } else { difference / 4 }) as u16;
            }
            if let Some(Mine::Exploded { ticks }) = &mut cell.mine {
                if *ticks == 0 {
                    cell.mine = None;
                    cell.mine_height = cell.base;
                } else {
                    *ticks -= 1;
                }
            }
        }
    }

    /// Returns the probe result of an offset from a position: bit `4` when it
    /// touches a live mine, bit `1` when it lies below the floor.
    ///
    /// The offset is a Q12 direction scaled by 64 world units.
    pub(crate) fn probe(&self, position: [i32; 3], offset: [i32; 3]) -> u32 {
        let y = Q12(offset[1] * 0x40 + position[1]).floor();
        let x = offset[0] * 0x40 + position[0];
        let z = offset[2] * 0x40 + position[2];
        let index = math::cell_index(x, z);
        let Some(cell) = self.cells.get(index) else {
            return 0;
        };
        let mut result = 0;
        if cell.touches_mine(y) {
            result = 4;
        }
        if i32::from(cell.base) < y {
            result |= 1;
        }
        result
    }

    /// Records the mine positions for the sonar: up to `limit + 1` mines in
    /// cell order.
    pub(crate) fn list_mines(&mut self, limit: i32) {
        self.mines.clear();
        for (index, cell) in self.cells.iter().enumerate() {
            if cell.mine.is_none() {
                continue;
            }
            let column = (index % SIDE) as i32;
            let row = (index / SIDE) as i32;
            self.mines.push((
                [
                    column * 0x40 - 0x7e0,
                    i32::from(cell.mine_height) - 0x20,
                    0x7e0 - row * 0x40,
                ],
                index,
            ));
            if limit < self.mines.len() as i32 {
                return;
            }
        }
    }
}

impl SubmarineSim {
    /// Scatters `count` mines over the map.
    ///
    /// The walk repeats over the cells; a free cell more than two cells away
    /// from the player and below the floor takes a mine with a chance of
    /// `0x7f / 0x8000` per visit. The mine height lies `0..=7` steps of 64
    /// units above `0x400`, at most the floor height. The chances draw from `rng`.
    pub(crate) fn scatter_mines(&mut self, mut count: i32, rng: &mut SmallRng) {
        let floor = Q12(self.player.floor).floor();
        let player = self.player.cell as i32;
        let (player_row, player_column) = (player / 64, player % 64);
        while count > 0 {
            let mut free = false;
            for index in 0..0x1000i32 {
                let Some(cell) = self.map.cells.get(index as usize) else {
                    continue;
                };
                if cell.mine.is_some() {
                    continue;
                }
                free = true;
                let row = index / 64 - player_row;
                let column = index % 64 - player_column;
                let far = !(-2..=2).contains(&row) || !(-2..=2).contains(&column);
                let base = i32::from(cell.base);
                if far && floor < base && rng.random_range(0..0x8000) < 0x7f {
                    let roll: i32 = rng.random_range(0..0x8000);
                    let height = ((roll << 3) / 0x7fff * -0x40 + MAX_HEIGHT).max(0).min(base);
                    if let Some(cell) = self.map.cells.get_mut(index as usize) {
                        cell.mine = Some(Mine::Live);
                        cell.mine_height = height as u16;
                    }
                    count -= 1;
                    if count < 1 {
                        break;
                    }
                }
            }
            if !free {
                return;
            }
        }
    }
}
