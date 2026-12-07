//! Runs the ticket screen before a race and the result screen after it.
//!
//! The 5 by 3 ticket grid holds the 15 unordered runner pairs. Before a
//! watched race the player selects up to three tickets; when the player
//! rides, the tickets with the player's chocobo are selected. Three prize
//! candidates of the race class fill 7, 5 and 3 cells. After the race the
//! cell of the first two runners shows its prize; a selected winning
//! ticket earns the prize item.

use super::{
    input::{ChocoboInput, ASSIST, DOWN, L1, L2, LEFT, OK, R1, RIGHT, UP},
    runner::{Runner, RUNNER_COUNT},
    sound::SoundCue,
    RaceRandom,
};
use crate::data::{PRIZE_ITEMS, PRIZE_LISTS, TICKET_CELLS, TICKET_PRICES};

use lifestream_state::ChocoboRaceClass;
use rand::rngs::SmallRng;

/// Grid columns.
pub(crate) const COLUMNS: usize = 5;
/// Grid rows.
pub(crate) const ROWS: usize = 3;
/// Most tickets the player can hold.
const MAX_TICKETS: usize = 3;

/// Cells per prize candidate: the first candidate fills 7 cells, the second
/// 5 and the third (the top prize when one is drawn) 3.
const CELLS_PER_PRIZE: [usize; 3] = [7, 5, 3];

/// Holds a ticket cell.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TicketCell {
    /// Prize slot into [`PRIZE_ITEMS`].
    pub prize_slot: u8,
    /// Prize tier `0..=2`: the candidate that fills 7, 5 or 3 cells.
    pub tier: u8,
    /// True while the card shows the ticket face.
    pub face: bool,
    /// Requested flip: `Some(true)` to the face, `Some(false)` to the back.
    flip: Option<bool>,
    /// Flip animation state `0..=6`.
    anim: u8,
    /// Flip width offset `0..=16`; `0` is a flat card.
    pub width: i32,
    /// True once the result screen reveals the prize.
    pub revealed: bool,
}

/// Holds the ticket grid and the screen cursor.
#[derive(Debug, Clone)]
pub(crate) struct Tickets {
    /// Cells by row, then column.
    pub cells: [[TicketCell; COLUMNS]; ROWS],
    /// Prize slots of the three prize tiers.
    pub prizes: [u8; 3],
    /// Cursor row.
    pub row: usize,
    /// Cursor column.
    pub column: usize,
    /// Held tickets as `column * 10 + row`; `None` for a free slot.
    held: [Option<usize>; MAX_TICKETS],
    /// Slot of the last ticket change.
    slot: usize,
    /// Number of held tickets.
    pub count: usize,
    /// Runner shown on the runner page.
    pub page: usize,
    /// Cursor blink counter: the ticket screen adds `1` per frame and
    /// restarts it on input changes, the result screen adds `2` per frame.
    pub blink_frame: i32,
    /// Frames since the result screen opened.
    pub result_frame: i32,
    /// Lower runner index of the first two finishers.
    pub first_pair: usize,
    /// Higher runner index of the first two finishers.
    pub second_pair: usize,
}

impl Tickets {
    /// Draws the prize candidates and fills the grid (`FUN_007772ae`).
    ///
    /// `later_discs` allows the candidates of game progress `1000` and later.
    pub(crate) fn new(class: &ChocoboRaceClass, later_discs: bool, rng: &mut SmallRng) -> Self {
        let list = PRIZE_LISTS.get(class.index()).copied().unwrap_or(&[]);
        let mut chosen: [Option<u8>; 3] = [None; 3];
        let mut count = 0;
        let mut top: Option<u8> = None;
        let mut has_top = false;
        // The loop draws until three distinct candidates are picked; a top
        // prize may appear once.
        let mut attempts = 0;
        while count < 3 && !list.is_empty() && attempts < 100_000 {
            attempts += 1;
            let candidate = &list[rng.below(list.len())];
            if chosen.contains(&Some(candidate.slot)) {
                continue;
            }
            if has_top && candidate.top {
                continue;
            }
            if !candidate.later_discs_only || later_discs {
                chosen[count] = Some(candidate.slot);
                count += 1;
            }
            if candidate.top {
                top = Some(candidate.slot);
                has_top = true;
            }
        }
        let mut slots = chosen.map(|slot| slot.unwrap_or(0));
        // Two passes of a bubble step sort the first candidates ascending.
        for _ in 0..3 {
            for index in 0..2 {
                if slots[index + 1] < slots[index] {
                    slots.swap(index, index + 1);
                }
            }
        }
        if let Some(top) = top {
            if slots[0] == top {
                slots[0] = slots[2];
                slots[2] = top;
            } else if slots[1] == top {
                slots[1] = slots[2];
                slots[2] = top;
            }
        }
        let mut prizes: Vec<(u8, u8)> = Vec::with_capacity(15);
        for (tier, cells) in CELLS_PER_PRIZE.iter().enumerate() {
            for _ in 0..*cells {
                prizes.push((slots[tier], tier as u8));
            }
        }
        for _ in 0..100 {
            let a = rng.below(prizes.len());
            let b = rng.below(prizes.len());
            prizes.swap(a, b);
        }
        let mut cells: [[TicketCell; COLUMNS]; ROWS] = Default::default();
        for (row, cells_row) in cells.iter_mut().enumerate() {
            for (column, cell) in cells_row.iter_mut().enumerate() {
                let (slot, tier) = prizes
                    .get(column + row * COLUMNS)
                    .copied()
                    .unwrap_or((0, 0));
                *cell = TicketCell {
                    prize_slot: slot,
                    tier,
                    flip: Some(false),
                    ..TicketCell::default()
                };
            }
        }
        Self {
            cells,
            prizes: slots,
            row: 0,
            column: 0,
            held: [None; MAX_TICKETS],
            slot: 0,
            count: 0,
            page: 0,
            blink_frame: 0,
            result_frame: 0,
            first_pair: 0,
            second_pair: 0,
        }
    }

    /// Returns the ticket price of the held tickets.
    pub(crate) fn price(&self, class: &ChocoboRaceClass) -> u32 {
        TICKET_PRICES
            .get(class.index())
            .and_then(|row| row.get(self.count))
            .copied()
            .unwrap_or(0)
    }

    /// Runs the input of a ticket screen frame (`FUN_00776452`).
    ///
    /// `previous` is the input of the last frame; edges are input changes.
    /// Returns true when the cursor or the page moved.
    pub(crate) fn input(
        &mut self,
        input: &ChocoboInput,
        previous: &ChocoboInput,
        player_rides: bool,
        class: &ChocoboRaceClass,
        gil: u32,
    ) -> bool {
        let mut moved = false;
        if input != previous {
            if input.any(L1) {
                self.page = (self.page + RUNNER_COUNT - 1) % RUNNER_COUNT;
                moved = true;
            }
            if input.any(L2 | R1) {
                self.page = (self.page + 1) % RUNNER_COUNT;
                moved = true;
            }
            if input.any(OK | ASSIST) && !player_rides {
                moved = true;
                self.toggle();
                self.count = self.held.iter().flatten().count();
                if gil < self.price(class) {
                    // The ticket price exceeds the gil: undo the last change.
                    self.cells[self.row][self.column].flip = Some(false);
                    self.held[self.slot] = None;
                    self.count = self.count.saturating_sub(1);
                }
            }
            if !player_rides {
                if input.any(LEFT) {
                    self.column = (self.column + COLUMNS - 1) % COLUMNS;
                    moved = true;
                }
                if input.any(RIGHT) {
                    self.column = (self.column + 1) % COLUMNS;
                    moved = true;
                }
                if input.any(UP) {
                    self.row = (self.row + ROWS - 1) % ROWS;
                    moved = true;
                }
                if input.any(DOWN) {
                    self.row = (self.row + 1) % ROWS;
                    moved = true;
                }
            }
        }
        moved
    }

    /// Selects or releases the ticket under the cursor.
    fn toggle(&mut self) {
        let key = self.column * 10 + self.row;
        for _ in 0..MAX_TICKETS {
            self.slot = (self.slot + 1) % MAX_TICKETS;
            if self.held[self.slot] == Some(key) {
                self.cells[self.row][self.column].flip = Some(false);
                self.held[self.slot] = None;
                return;
            }
        }
        for _ in 0..MAX_TICKETS {
            self.slot = (self.slot + 1) % MAX_TICKETS;
            let slot = self.held[self.slot];
            if slot.is_none() || slot == Some(key) {
                self.cells[self.row][self.column].flip = Some(true);
                self.held[self.slot] = Some(key);
                return;
            }
        }
        // Every slot is taken: the oldest ticket gives way.
        self.slot = (self.slot + 1) % MAX_TICKETS;
        if let Some(old) = self.held[self.slot] {
            if let Some(cell) = self
                .cells
                .get_mut(old % 10)
                .and_then(|row| row.get_mut(old / 10))
            {
                cell.flip = Some(false);
            }
        }
        self.cells[self.row][self.column].flip = Some(true);
        self.held[self.slot] = Some(key);
    }

    /// Advances the flip animations of the cells (`FUN_00777df4`).
    ///
    /// With `player_screen` set and the player riding, the tickets with the
    /// player's chocobo flip to their face.
    pub(crate) fn animate(&mut self, player_rides: bool, player_screen: bool) {
        for (row, cells_row) in self.cells.iter_mut().enumerate() {
            for (column, cell) in cells_row.iter_mut().enumerate() {
                match cell.flip {
                    Some(true) => match cell.anim {
                        0 => {
                            cell.width = 0;
                            cell.anim = 4;
                        }
                        1 => cell.flip = None,
                        2 => {
                            cell.width = 0x10;
                            cell.anim = 5;
                        }
                        3 => cell.anim = 4,
                        6 => cell.anim = 5,
                        _ => {}
                    },
                    Some(false) => match cell.anim {
                        0 => {
                            cell.width = 0;
                            cell.anim = 6;
                        }
                        1 => {
                            cell.width = 0x10;
                            cell.anim = 3;
                        }
                        2 => cell.flip = None,
                        4 => cell.anim = 3,
                        5 => cell.anim = 6,
                        _ => {}
                    },
                    None => {}
                }
                match cell.anim {
                    3 => {
                        cell.face = false;
                        cell.width -= 2;
                        if cell.width < 1 {
                            cell.anim = 0;
                        }
                    }
                    4 => {
                        cell.face = false;
                        cell.width += 2;
                        if 0xf < cell.width {
                            cell.anim = 1;
                        }
                    }
                    5 => {
                        cell.face = true;
                        cell.width -= 2;
                        if cell.width < 1 {
                            cell.anim = 0;
                        }
                    }
                    6 => {
                        cell.face = true;
                        cell.width += 2;
                        if 0xf < cell.width {
                            cell.anim = 2;
                        }
                    }
                    _ => {}
                }
                if player_rides && player_screen {
                    if let Some(pair) = TICKET_CELLS.get(row * COLUMNS + column) {
                        if pair.first == 0 || pair.second == 0 {
                            cell.flip = Some(true);
                        }
                    }
                }
            }
        }
    }

    /// Opens the result screen (`FUN_00778a3c`): the cursor moves to the
    /// cell of the first two runners.
    pub(crate) fn open_results(&mut self, runners: &[Runner; RUNNER_COUNT]) {
        self.result_frame = 0;
        let mut first = 0;
        let mut second = 0;
        for (index, runner) in runners.iter().enumerate() {
            if runner.rank == 1 {
                first = index;
            }
            if runner.rank == 2 {
                second = index;
            }
        }
        if second < first {
            std::mem::swap(&mut first, &mut second);
        }
        self.first_pair = first;
        self.second_pair = second;
        let cell = TICKET_CELLS
            .iter()
            .find(|cell| cell.first as usize == first && cell.second as usize == second)
            .or_else(|| TICKET_CELLS.first());
        if let Some(cell) = cell {
            self.column = cell.column.max(0) as usize % COLUMNS;
            self.row = cell.row.max(0) as usize % ROWS;
        }
    }

    /// Runs a result screen frame (`chocobo_race_finish_write_results`).
    ///
    /// Returns the prize item when the frame reveals a held winning ticket.
    pub(crate) fn result_frame(
        &mut self,
        winner: usize,
        player_bird: usize,
        player_rides: bool,
        sounds: &mut Vec<SoundCue>,
    ) -> Option<u8> {
        let mut prize = None;
        self.animate(player_rides, false);
        match self.result_frame {
            10 => {
                sounds.push(SoundCue::Effects {
                    pan: 0x40,
                    ids: vec![0x84],
                });
                for cell in self.cells.iter_mut().flatten() {
                    cell.flip = Some(cell.face);
                }
            }
            0x1e if player_rides && winner != player_bird => {
                for cell in self.cells.iter_mut().flatten() {
                    cell.flip = Some(true);
                }
            }
            0x6e => {
                for cell in self.cells.iter_mut().flatten() {
                    cell.flip = Some(cell.face);
                }
            }
            0x73 => {
                for cell in self.cells.iter_mut().flatten() {
                    cell.revealed = true;
                }
                let cell = &self.cells[self.row][self.column];
                if cell.face {
                    prize = PRIZE_ITEMS.get(usize::from(cell.prize_slot)).copied();
                }
            }
            _ => {}
        }
        self.result_frame += 1;
        self.blink_frame += 2;
        prize
    }
}
