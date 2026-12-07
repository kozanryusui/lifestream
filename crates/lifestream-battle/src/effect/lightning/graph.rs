//! Simulates Kujata's lightning record pool one battle frame at a time.
//!
//! The pool holds the roots and segments of ten branches in creation order.
//! Each battle frame runs the original's pass: the root emitter starts two
//! branches, the graph updates and draws every record, then each branch worker
//! appends segments. Positions, angles and widths are native signed 16-bit
//! values in the effect frame; the controller converts them for display.
//!
//! # Records
//!
//! A record whose predecessor is pool index zero counts as a root, so the
//! first segment of the first branch moves like a root and draws no ribbon.
//! Roots random-walk their phase record and pattern; every other record copies
//! its predecessor's angles, width and pattern from the previous frame, so the
//! wobble travels down the bolt.

use anyhow::{ensure, Context as ContextExt, Result};
use lifestream_fixed::{Angle, Trig, Q12};
use rand::{rngs::SmallRng, RngExt};

/// Number of records the pool holds; ten branches of a root and 14 segments fill it.
const POOL: usize = 150;
/// Number of branches the root emitter starts.
const BRANCHES: u16 = 10;
/// Number of branches the root emitter starts per battle frame.
const BRANCHES_PER_FRAME: usize = 2;
/// Graph ages that update and draw the pool; age 45 builds the ice transition instead.
pub(crate) const DRAW_AGES: u16 = 45;
/// Native Y of every branch start, `0xd8f0`.
const START_Y: i16 = -10000;
/// Native Y velocity of every branch; Y points down, so branches fall.
const FALL: i16 = 1000;
/// Q12 factor that damps the X and Z velocity after each segment, `0xe00 / 0x1000`.
const DAMPING: i32 = 0xe00;
/// Last segment count of a branch; the branch retires after its 14th segment.
const LAST_SEGMENT: i16 = 13;
/// Segments before a branch's first fork; the tenth segment also marks the tip sprite.
const FIRST_FORK: i16 = 10;
/// Native amplitude added per link down the bolt.
const AMPLITUDE_STEP: i16 = 100;
/// Pattern bit that selects the tip art of a branch's current end.
const TIP_PATTERN: u8 = 0x10;

/// Holds a root or segment record of the pool.
#[derive(Clone, Debug, Default)]
pub(crate) struct Record {
    /// Pool index of the predecessor; zero marks a root.
    predecessor: u8,
    /// Ribbon pattern: low four bits select the art, bit `0x10` selects the tip art.
    pattern: u8,
    /// Phase record index of a root; segments keep zero.
    phase: u8,
    /// Tip sprite counter; nonzero after the branch marks this record.
    tip: u8,
    /// Native perturbation amplitude.
    amplitude: i16,
    /// Native ribbon width.
    width: i16,
    /// First perturbation angle, `0x1000` per turn.
    a: i16,
    /// Second perturbation angle, `0x1000` per turn.
    b: i16,
    /// Native base position in the effect frame.
    position: [i16; 3],
}

impl Record {
    /// Returns the perturbed native point that ribbons and the ice transition use.
    fn point(&self) -> [i16; 3] {
        let amplitude = i32::from(self.amplitude);
        let x = self.position[0]
            .wrapping_add((Trig::DegreesTrunc.sin(Angle::from(self.a)).mul(amplitude)) as i16)
            .wrapping_add((Trig::DegreesTrunc.sin(Angle::from(self.b)).mul(amplitude)) as i16);
        let z = self.position[2]
            .wrapping_add((Trig::DegreesTrunc.cos(Angle::from(self.a)).mul(amplitude)) as i16)
            .wrapping_add((Trig::DegreesTrunc.cos(Angle::from(self.b)).mul(amplitude)) as i16);
        [x, self.position[1], z]
    }
}

/// Holds the growth state of a branch worker.
#[derive(Clone, Debug)]
struct Branch {
    /// Segments appended so far.
    counter: i16,
    /// Pool index of the record new segments link to; `None` after retirement.
    tip: Option<usize>,
    /// Native growth position.
    position: [i16; 3],
    /// Native growth velocity per segment.
    velocity: [i16; 3],
    /// Segments until the next fork.
    countdown: i16,
    /// Pool index of each appended segment, by segment number minus one.
    segments: Vec<usize>,
}

/// Holds a ribbon quad drawn by a pass, in native effect-frame coordinates.
#[derive(Clone, Debug)]
pub(crate) struct Quad {
    /// Pool index of the record that owns the quad.
    pub(crate) record: usize,
    /// Corners: start left, start right, end left, end right.
    pub(crate) corners: [[i16; 3]; 4],
    /// Ribbon pattern index into the definition's UV quads.
    pub(crate) pattern: usize,
}

/// Holds the pool, the phase records, the branches and the frame's drawn output.
pub(crate) struct LightningPool {
    /// Pool records in creation order.
    records: Vec<Record>,
    /// Root phase records: six angle words each.
    phases: [[i16; 6]; BRANCHES as usize],
    /// Roots created so far; the next root's phase record.
    roots: u8,
    /// Branches the root emitter still starts.
    emitter: u16,
    /// Root launch angle accumulator, `0x1000` per turn.
    accumulator: i32,
    /// Branch workers in creation order.
    branches: Vec<Branch>,
    /// Graph age in battle frames.
    pub(crate) age: u16,
    /// Quads drawn by the last pass.
    pub(crate) quads: Vec<Quad>,
    /// Tip sprites the last pass births: branch index and native position.
    pub(crate) tips: Vec<(usize, [i16; 3])>,
    /// Random source of the pool.
    random: SmallRng,
}

impl LightningPool {
    /// Creates an empty pool whose emitter starts ten branches.
    ///
    /// The original keeps the pool, the phase records and the launch
    /// accumulator across casts; Lifestream starts every cast from zero.
    pub(crate) fn new(random: SmallRng) -> Self {
        Self {
            records: Vec::with_capacity(POOL),
            phases: [[0; 6]; BRANCHES as usize],
            roots: 0,
            emitter: BRANCHES,
            accumulator: 0,
            branches: Vec::new(),
            age: 0,
            quads: Vec::new(),
            tips: Vec::new(),
            random,
        }
    }

    /// Runs a battle frame: the emitter, the graph update and draw, then the branches.
    pub(crate) fn pass(&mut self) -> Result<()> {
        self.emit();
        self.tips.clear();
        if self.age < DRAW_AGES {
            self.update()?;
            self.draw()?;
        } else {
            self.quads.clear();
        }
        self.age = self.age.saturating_add(1);
        for index in 0..self.branches.len() {
            self.grow(index)?;
        }
        Ok(())
    }

    /// Returns the next 15-bit random value of the original's generator.
    fn random(&mut self) -> i32 {
        self.random.random_range(0..0x8000)
    }

    /// Starts two branches per frame until ten exist.
    fn emit(&mut self) {
        for _ in 0..BRANCHES_PER_FRAME {
            if self.emitter == 0 {
                return;
            }
            self.accumulator += 0x200 + (self.random() & 0x3ff);
            let speed = self.random() % 700 + 100;
            let angle = self.accumulator as i16;
            self.branches.push(Branch {
                counter: 0,
                tip: Some(0),
                position: [0, START_Y, 0],
                velocity: [
                    (Trig::DegreesTrunc.sin(Angle::from(angle)).mul(speed)) as i16,
                    FALL,
                    (Trig::DegreesTrunc.cos(Angle::from(angle)).mul(speed)) as i16,
                ],
                countdown: FIRST_FORK,
                segments: Vec::new(),
            });
            self.emitter -= 1;
        }
    }

    /// Updates every record from the last to the first.
    ///
    /// The reverse walk lets a linked record copy its predecessor's values of
    /// the previous frame.
    fn update(&mut self) -> Result<()> {
        for index in (0..self.records.len()).rev() {
            let predecessor = usize::from(
                self.records
                    .get(index)
                    .context("lightning record is absent")?
                    .predecessor,
            );
            if predecessor == 0 {
                let phase_index = usize::from(
                    self.records
                        .get(index)
                        .context("lightning record is absent")?
                        .phase,
                );
                let steps = [
                    (self.random() & 0x1ff) - 0x100,
                    (self.random() & 0x1ff) - 0x100,
                    (self.random() & 0x1ff) - 0x100,
                ];
                let phase = self
                    .phases
                    .get_mut(phase_index)
                    .context("lightning phase record is absent")?;
                phase[0] = phase[0].wrapping_add(steps[0] as i16);
                phase[1] = phase[1].wrapping_add(steps[1] as i16);
                phase[3] = phase[3].wrapping_add(steps[2] as i16);
                phase[2] = phase[2]
                    .wrapping_add(Trig::DegreesTrunc.sin(Angle::from(phase[3])).mul(0x100) as i16);
                let step = (self.random() & 0x1f) - 0x10;
                let phase = self
                    .phases
                    .get_mut(phase_index)
                    .context("lightning phase record is absent")?;
                phase[5] = phase[5].wrapping_add(step as i16);
                phase[4] = phase[4]
                    .wrapping_add(Trig::DegreesTrunc.sin(Angle::from(phase[5])).mul(0x100) as i16);
                let phase = *phase;
                let pattern = (self.random() & 0xf) as u8;
                let record = self
                    .records
                    .get_mut(index)
                    .context("lightning record is absent")?;
                record.pattern = pattern;
                record.a = record
                    .a
                    .wrapping_add(Trig::DegreesTrunc.sin(Angle::from(phase[0])).mul(0x100) as i16);
                record.b = record
                    .b
                    .wrapping_add(Trig::DegreesTrunc.sin(Angle::from(phase[1])).mul(0x100) as i16);
                record.amplitude =
                    ((Trig::DegreesTrunc.sin(Angle::from(phase[2])).mul(0xfa)) + 0xfa) as i16;
                record.width =
                    ((Trig::DegreesTrunc.sin(Angle::from(phase[4])).mul(0x96)) + 0x546) as i16;
            } else {
                let source = self
                    .records
                    .get(predecessor)
                    .context("lightning predecessor is absent")?
                    .clone();
                let record = self
                    .records
                    .get_mut(index)
                    .context("lightning record is absent")?;
                record.a = source.a;
                record.b = source.b;
                record.amplitude = source.amplitude.wrapping_add(AMPLITUDE_STEP);
                record.width = source.width;
                record.pattern = record.pattern & TIP_PATTERN | source.pattern & 0xf;
            }
        }
        Ok(())
    }

    /// Draws a ribbon for every linked record and births marked tip sprites.
    ///
    /// A tip sprite starts at the end edge's center on the first draw after the
    /// branch marks the record and every third draw after it.
    fn draw(&mut self) -> Result<()> {
        self.quads.clear();
        let points = self.records.iter().map(Record::point).collect::<Vec<_>>();
        let mut end = [0_i16; 3];
        let mut end_right = 0_i16;
        for (index, record) in self.records.iter_mut().enumerate() {
            let predecessor = usize::from(record.predecessor);
            if predecessor != 0 {
                let start = *points
                    .get(predecessor)
                    .context("lightning predecessor point is absent")?;
                let point = *points.get(index).context("lightning point is absent")?;
                // The width splits with C truncation toward zero.
                let half = record.width / 2;
                let start_left = [start[0].wrapping_sub(half), start[1], start[2]];
                end = [point[0].wrapping_sub(half), point[1], point[2]];
                end_right = end[0].wrapping_add(record.width);
                self.quads.push(Quad {
                    record: index,
                    corners: [
                        start_left,
                        [start_left[0].wrapping_add(record.width), start[1], start[2]],
                        end,
                        [end_right, point[1], point[2]],
                    ],
                    pattern: usize::from(record.pattern),
                });
            }
            if record.tip != 0 {
                if (record.tip & 0x7f) % 3 == 0 {
                    let branch = self
                        .branches
                        .iter()
                        .position(|branch| branch.segments.contains(&index))
                        .context("lightning tip has no branch")?;
                    // The tip reads the last drawn end edge.
                    let x = ((i32::from(end[0]) + i32::from(end_right)) / 2) as i16;
                    self.tips.push((branch, [x, end[1], end[2]]));
                }
                record.tip = record.tip.wrapping_add(1) | 0x80;
            }
        }
        Ok(())
    }

    /// Appends up to two segments to a branch and forks it when its countdown ends.
    ///
    /// A fork rewinds two or more links and turns the growth direction about
    /// the frame's Z axis; it ends the branch's growth for the frame.
    fn grow(&mut self, index: usize) -> Result<()> {
        let Some(mut tip) = self
            .branches
            .get(index)
            .context("lightning branch is absent")?
            .tip
        else {
            return Ok(());
        };
        if self
            .branches
            .get(index)
            .context("lightning branch is absent")?
            .counter
            == 0
        {
            ensure!(self.records.len() < POOL, "lightning pool is full");
            let pattern = ((self.random() & 0xf) + 0x10) as u8;
            let amplitude = (self.random() % 500) as i16;
            let width = (self.random() % 300 + 0x4b0) as i16;
            let phase = self.roots;
            let branch = self
                .branches
                .get(index)
                .context("lightning branch is absent")?;
            self.records.push(Record {
                predecessor: 0,
                pattern,
                phase,
                tip: 0,
                amplitude,
                width,
                a: 0,
                b: 0,
                position: branch.position,
            });
            let phase = self
                .phases
                .get_mut(usize::from(self.roots))
                .context("lightning phase record is absent")?;
            phase[0] = 0;
            phase[1] = 0;
            phase[3] = 0;
            phase[5] = 0;
            tip = self.records.len() - 1;
            self.roots += 1;
        }
        for _ in 0..2 {
            ensure!(self.records.len() < POOL, "lightning pool is full");
            let pattern = ((self.random() & 0xf) | 0x10) as u8;
            let amplitude = (self.random() % 500) as i16;
            let width = (self.random() % 300 + 0x4b0) as i16;
            let branch = self
                .branches
                .get_mut(index)
                .context("lightning branch is absent")?;
            for axis in 0..3 {
                branch.position[axis] = branch.position[axis].wrapping_add(branch.velocity[axis]);
            }
            branch.velocity[0] = Q12(DAMPING).mul(i32::from(branch.velocity[0])) as i16;
            branch.velocity[2] = Q12(DAMPING).mul(i32::from(branch.velocity[2])) as i16;
            let position = branch.position;
            let created = self.records.len();
            self.records.push(Record {
                predecessor: u8::try_from(tip).context("lightning record index exceeds a byte")?,
                pattern,
                phase: 0,
                tip: 0,
                amplitude,
                width,
                a: 0,
                b: 0,
                position,
            });
            let previous = self
                .records
                .get_mut(tip)
                .context("lightning tip record is absent")?;
            previous.pattern &= 0xf;
            tip = created;
            let branch = self
                .branches
                .get_mut(index)
                .context("lightning branch is absent")?;
            branch.segments.push(created);
            branch.counter += 1;
            if branch.counter > LAST_SEGMENT {
                branch.tip = None;
                return Ok(());
            }
            branch.countdown -= 1;
            if branch.countdown != 0 {
                branch.tip = Some(tip);
                continue;
            }
            if branch.counter == FIRST_FORK {
                let record = self
                    .records
                    .get_mut(created)
                    .context("lightning segment is absent")?;
                record.pattern &= 0xf;
                record.tip = 0x80;
            }
            let counter = self
                .branches
                .get(index)
                .context("lightning branch is absent")?
                .counter;
            let rewind = self.random() % i32::from(14 - counter);
            for _ in 0..rewind + 2 {
                tip = usize::from(
                    self.records
                        .get(tip)
                        .context("lightning fork record is absent")?
                        .predecessor,
                );
            }
            let record = self
                .records
                .get(tip)
                .context("lightning fork record is absent")?;
            let position = record.position;
            let previous = self
                .records
                .get(usize::from(record.predecessor))
                .context("lightning fork predecessor is absent")?
                .position;
            let delta = [
                position[0].wrapping_sub(previous[0]),
                position[1].wrapping_sub(previous[1]),
                position[2].wrapping_sub(previous[2]),
            ];
            let mut roll = (self.random() % 0x180 + 0x80) as i16;
            if delta[0] < 0 {
                roll = -roll;
            }
            let branch = self
                .branches
                .get_mut(index)
                .context("lightning branch is absent")?;
            branch.position = position;
            branch.velocity = rotate_z(roll, delta);
            branch.countdown = (rewind + 1) as i16;
            branch.tip = Some(tip);
            return Ok(());
        }
        Ok(())
    }

    /// Returns the pattern and native point of every linked record, in pool order.
    ///
    /// Roots and the record linked to pool index zero have no predecessor
    /// and contribute no point, as in the original's transition rows.
    pub(crate) fn transition_points(&self) -> Vec<(usize, [i16; 3])> {
        self.records
            .iter()
            .filter(|record| record.predecessor != 0)
            .map(|record| (usize::from(record.pattern), record.point()))
            .collect()
    }
}

/// Rotates a native vector about the native Z axis by `angle`.
///
/// The original builds a Q12 rotation matrix and rotates in single
/// precision, truncating each component toward zero.
fn rotate_z(angle: i16, vector: [i16; 3]) -> [i16; 3] {
    let (sine, cosine) = Trig::DegreesF32Trunc.sin_cos(Angle::from(angle));
    let (sine, cosine) = (sine.to_f32(), cosine.to_f32());
    let x = f32::from(vector[0]);
    let y = f32::from(vector[1]);
    [
        (cosine * x - sine * y) as i16,
        (sine * x + cosine * y) as i16,
        vector[2],
    ]
}
