//! Tracks the world triangles and rail segments near the camera.
//!
//! The ride data lists, per step, the triangles and rail segments that
//! appear and those that disappear. A step is four track points; the step
//! accumulator gains the speed every tick and a step passes at each multiple
//! of `0x40000`. The lists keep their insertion order, which is the draw
//! order.

use lifestream_formats::minigame::coaster::CoasterData;
use std::collections::HashSet;

/// Start value of the step accumulator.
const ACCUMULATOR_START: i32 = 0xfffe;
/// Accumulator bits below a step.
const STEP_SHIFT: u32 = 18;

/// Holds the visible world triangles and rail segments.
pub(crate) struct Visible {
    /// World triangle ids in draw order.
    pub world: Vec<u16>,
    /// Rail segments in draw order, as the track point where they start.
    pub rails: Vec<u16>,
    /// Step accumulator in 1/65536 track points.
    accumulator: i32,
    /// Whether the first tick still has its extra world group to read.
    first: bool,
    /// Next group of each list: world adds, world removes, rail adds, rail removes.
    cursors: [usize; 4],
    /// Steps that passed in the current tick.
    steps: i32,
}

impl Visible {
    /// Creates empty lists before the first tick.
    pub(crate) fn new() -> Self {
        Self {
            world: Vec::new(),
            rails: Vec::new(),
            accumulator: ACCUMULATOR_START,
            first: true,
            cursors: [0; 4],
            steps: 0,
        }
    }

    /// Advances the accumulator by `speed`, adds the groups of the new
    /// steps and returns the number of new steps.
    ///
    /// The first tick reads one extra world group.
    pub(crate) fn add(&mut self, data: &CoasterData, speed: i32) -> i32 {
        let next = self.accumulator.wrapping_add(speed);
        self.steps = (next >> STEP_SHIFT) - (self.accumulator >> STEP_SHIFT);
        self.accumulator = next;
        for _ in 0..self.world_groups() {
            if let Some(group) = data.world_add.get(self.cursors[0]) {
                self.world.extend(group);
            }
            self.cursors[0] += 1;
        }
        for _ in 0..self.steps.max(0) {
            if let Some(group) = data.rail_add.get(self.cursors[2]) {
                self.rails.extend(group);
            }
            self.cursors[2] += 1;
        }
        self.steps
    }

    /// Removes the groups of the steps that [`Self::add`] counted.
    pub(crate) fn remove(&mut self, data: &CoasterData) {
        let mut world: HashSet<u16> = HashSet::new();
        for _ in 0..self.world_groups() {
            if let Some(group) = data.world_remove.get(self.cursors[1]) {
                world.extend(group);
            }
            self.cursors[1] += 1;
        }
        let mut rails: HashSet<u16> = HashSet::new();
        for _ in 0..self.steps.max(0) {
            if let Some(group) = data.rail_remove.get(self.cursors[3]) {
                rails.extend(group);
            }
            self.cursors[3] += 1;
        }
        self.world.retain(|id| !world.contains(id));
        self.rails.retain(|point| !rails.contains(point));
        self.first = false;
    }

    /// Returns the world groups of the tick: the new steps, plus one on the
    /// first tick.
    fn world_groups(&self) -> i32 {
        self.steps.max(0) + i32::from(self.first)
    }
}
