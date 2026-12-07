//! Tracks the rider on the course: segment frames, triangles, ground height
//! and normals.
//!
//! A course is a list of steps; each step places a ground segment at an
//! origin with a heading. The rider keeps its course, step and triangle
//! current. [`Track::follow`] moves the rider between steps and branch
//! courses and reports walls; the caller undoes a blocked move.
//!
//! # Coordinate space
//!
//! Positions use PSX world units with Y pointing down. A segment frame is
//! the offset from the step origin turned by `-heading` about Y; segment
//! vertices use that frame.

use super::math::Mat3q;
use crate::{
    data,
    tables::{Course, CourseStep, Segment},
};

/// Holds the course tables of a run.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Run {
    /// Whether this is the story run.
    pub story: bool,
    /// Ground segments.
    pub segments: &'static [Segment],
    /// Course definitions.
    pub courses: &'static [Course],
    /// First global step index per course definition.
    pub first_steps: &'static [i16],
}

impl Run {
    /// Returns the tables of the story or the Gold Saucer run.
    pub(crate) fn new(story: bool) -> Self {
        if story {
            Self {
                story,
                segments: &data::STORY_SEGMENTS,
                courses: &data::STORY_COURSES,
                first_steps: &data::STORY_FIRST_STEPS,
            }
        } else {
            Self {
                story,
                segments: &data::GOLD_SEGMENTS,
                courses: &data::GOLD_COURSES,
                first_steps: &data::GOLD_FIRST_STEPS,
            }
        }
    }

    /// Returns the course definition `course`.
    pub(crate) fn course(&self, course: i16) -> Option<&'static Course> {
        self.courses.get(usize::try_from(course).ok()?)
    }

    /// Returns step `step` of course `course`.
    pub(crate) fn step(&self, course: i16, step: i16) -> Option<&'static CourseStep> {
        self.course(course)?.steps.get(usize::try_from(step).ok()?)
    }

    /// Returns the segment of step `step` of course `course`.
    pub(crate) fn segment(&self, course: i16, step: i16) -> Option<&'static Segment> {
        self.segments
            .get(usize::from(self.step(course, step)?.segment))
    }

    /// Returns the global step index of a course step.
    pub(crate) fn global(&self, course: i16, step: i16) -> i16 {
        let first = usize::try_from(course)
            .ok()
            .and_then(|course| self.first_steps.get(course))
            .copied()
            .unwrap_or(0);
        step.wrapping_add(first)
    }

    /// Returns the step count of course `course`.
    pub(crate) fn len(&self, course: i16) -> i16 {
        self.course(course)
            .map_or(0, |course| course.steps.len() as i16)
    }
}

/// Returns the vertex `index` of a segment, or the origin.
pub(crate) fn vertex(segment: &Segment, index: usize) -> [i16; 4] {
    segment.vertices.get(index).copied().unwrap_or([0; 4])
}

/// Returns the triangle `index` of a segment.
pub(crate) fn triangle(segment: &Segment, index: i16) -> Option<[u8; 4]> {
    segment.triangles.get(usize::try_from(index).ok()?).copied()
}

/// Returns the triangle that contains the segment-frame point `x, z`, or
/// `None`.
///
/// The search walks the triangles from the last to the first. It skips
/// triangles with a vertex farther than the radius of vertex 6 on an axis
/// and accepts the first triangle whose three edge tests are non-negative.
/// Coordinate differences wrap to 16 bits.
pub(crate) fn find_triangle(segment: &Segment, x: i16, z: i16) -> Option<i16> {
    let radius = i32::from(vertex(segment, 6)[3]);
    for index in (0..segment.triangles.len()).rev() {
        let [a, b, c, _] = segment.triangles[index];
        let [a, b, c] = [a, b, c].map(|v| vertex(segment, usize::from(v)));
        let near = |v: [i16; 4]| {
            (i32::from(v[0]) - i32::from(x)).abs() <= radius
                && (i32::from(v[2]) - i32::from(z)).abs() <= radius
        };
        if !(near(a) && near(b) && near(c)) {
            continue;
        }
        let dx = |v: [i16; 4]| i32::from(v[0].wrapping_sub(x));
        let dz = |v: [i16; 4]| i32::from(v[2].wrapping_sub(z));
        let edge = |p: [i16; 4], q: [i16; 4]| {
            dz(q)
                .wrapping_mul(dx(p))
                .wrapping_sub(dz(p).wrapping_mul(dx(q)))
        };
        if edge(a, c) >= 0 && edge(b, a) >= 0 && edge(c, b) >= 0 {
            return Some(index as i16);
        }
    }
    None
}

/// Returns the ground height under the segment-frame point `x, z` on the
/// plane through `a`, `b` and `c`.
///
/// The height divides the plane terms by the determinant with truncation;
/// a zero determinant gives the height of `a`.
pub(crate) fn plane_height(x: i16, z: i16, a: [i16; 3], b: [i16; 3], c: [i16; 3]) -> i32 {
    let [ax, ay, az] = a.map(i32::from);
    let [bx, by, bz] = b.map(i32::from);
    let [cx, cy, cz] = c.map(i32::from);
    let (x, z) = (i32::from(x), i32::from(z));
    let determinant = (az - bz)
        .wrapping_mul(ax - cx)
        .wrapping_sub((az - cz).wrapping_mul(ax - bx));
    if determinant == 0 {
        return ay;
    }
    let along_x = (ay - by)
        .wrapping_mul(az - cz)
        .wrapping_sub((ay - cy).wrapping_mul(az - bz));
    let along_z = (ax - bx)
        .wrapping_mul(ay - cy)
        .wrapping_sub((ax - cx).wrapping_mul(ay - by));
    along_x
        .wrapping_mul(ax - x)
        .wrapping_add(along_z.wrapping_mul(az - z))
        .wrapping_div(determinant)
        .wrapping_add(ay)
}

/// Returns the triangle vertices of `triangle` in step `step` with the first
/// grid row heights taken from the previous step's last row.
///
/// The first row of a segment continues the previous segment: its heights
/// are the previous row heights relative to the previous row's first vertex.
/// The first step of a course takes them relative to its own first vertex.
pub(crate) fn triangle_vertices(
    run: &Run,
    course: i16,
    step: i16,
    triangle: [u8; 4],
) -> [[i16; 3]; 3] {
    let segment = run.segment(course, step);
    let previous = if step < 1 {
        segment.map(|segment| (segment, 0))
    } else {
        run.segment(course, step - 1).map(|segment| (segment, 42))
    };
    let mut vertices = [[0i16; 3]; 3];
    for (slot, index) in triangle.iter().take(3).enumerate() {
        let index = usize::from(*index);
        let v = segment.map_or([0; 4], |segment| vertex(segment, index));
        vertices[slot] = [v[0], v[1], v[2]];
        if index < 7 {
            if let Some((previous, row)) = previous {
                vertices[slot][1] =
                    vertex(previous, row + index)[1].wrapping_sub(vertex(previous, row)[1]);
            }
        }
    }
    vertices
}

/// Returns the ground normal of `triangle` in the segment frame, scaled by
/// `1/8` and wrapped to 16 bits.
///
/// The normal uses the raw segment vertices without the row continuation.
pub(crate) fn triangle_normal(segment: &Segment, triangle: [u8; 4]) -> [i16; 3] {
    let [v0, v1, v2] = [triangle[0], triangle[1], triangle[2]]
        .map(|index| vertex(segment, usize::from(index)).map(i32::from));
    let x = -((v1[1] - v0[1]) * (v2[2] - v1[2]) - (v1[2] - v0[2]) * (v2[1] - v1[1])) >> 3;
    let y = ((v1[2] - v0[2]) * (v2[0] - v1[0]) - (v1[0] - v0[0]) * (v2[2] - v1[2])) >> 3;
    let z = -((v1[0] - v0[0]) * (v2[1] - v1[1]) - (v1[1] - v0[1]) * (v2[0] - v1[0])) >> 3;
    [x as i16, y as i16, z as i16]
}

/// Names the result of a tracking action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// A wall or a missing triangle; the bounce uses the triangle wall angle.
    Wall,
    /// The end of a Gold Saucer course.
    End,
    /// The locked branch A.
    LockedA,
    /// The locked branch B.
    LockedB,
}

/// Holds the rider's place on the course.
#[derive(Debug, Clone, Default)]
pub(crate) struct Track {
    /// Course definition index.
    pub course: i16,
    /// Step in the course.
    pub step: i16,
    /// Global step index of the step.
    pub global: i16,
    /// Triangle under the rider.
    pub triangle: i16,
    /// Attribute byte of the triangle.
    pub attribute: u8,
    /// Segment-frame position of the last successful tracking: X, Y, Z.
    pub local: [i16; 3],
    /// Whether the story rider passed the last step of a course.
    pub ended: bool,
    /// Locked flag per course definition.
    pub locked: Vec<bool>,
}

/// Holds the search state of a tracking action.
struct Search {
    /// Course of the search.
    course: i16,
    /// Step of the search.
    step: i16,
    /// Segment-frame position at the step.
    local: [i16; 3],
    /// Triangle found by the last search.
    triangle: [u8; 4],
}

impl Track {
    /// Returns the segment-frame position of the world point `x, z` (world
    /// units) at a step: offset from the step origin truncated to 16 bits,
    /// turned by `-heading`.
    pub(crate) fn frame(run: &Run, course: i16, step: i16, x: i32, z: i32) -> [i16; 3] {
        let Some(placement) = run.step(course, step) else {
            return [0; 3];
        };
        let local = [
            (x as i16).wrapping_sub(placement.origin[0] as i16),
            0,
            (z as i16).wrapping_sub(placement.origin[2] as i16),
        ];
        Mat3q::rotation_y(placement.heading.wrapping_neg()).apply_short(local)
    }

    /// Moves the tracking to the world point `x, z` (world units) and
    /// returns the blocking reason when the point lies outside the course.
    ///
    /// The segment frame point picks an action from the tracking table of
    /// the segment type: search the current triangle, move to the next or
    /// the previous step, or enter a branch course. On success the course,
    /// step, triangle and segment-frame position change; on a block they
    /// keep their values.
    pub(crate) fn follow(&mut self, run: &Run, x: i32, z: i32) -> Result<(), Blocked> {
        let mut search = Search {
            course: self.course,
            step: self.step,
            local: Self::frame(run, self.course, self.step, x, z),
            triangle: [0; 4],
        };
        let Some(segment) = run.segment(self.course, self.step) else {
            return Err(Blocked::Wall);
        };
        let local_x = search.local[0];
        let local_z = search.local[2];
        let x_bucket = (0..3)
            .take_while(|index| vertex(segment, *index)[3] <= local_x)
            .count();
        let z_bucket = (0..3)
            .take_while(|index| local_z <= vertex(segment, 3 + index)[3])
            .count();
        let action = usize::try_from(segment.kind)
            .ok()
            .and_then(|kind| data::TRACKING_ACTIONS.get(kind))
            .and_then(|row| row.get(x_bucket + z_bucket * 4))
            .copied()
            .unwrap_or(8);
        let result = match action {
            0 => self.current(run, &mut search),
            1 => self.next(run, x, z, &mut search),
            2 => self.previous(run, x, z, &mut search),
            3 => match self.current(run, &mut search) {
                Ok(()) => Ok(()),
                Err(_) => self.next(run, x, z, &mut search),
            },
            4 => self.branch(run, x, z, 0, &mut search),
            5 => self.branch(run, x, z, 1, &mut search),
            6 => match self.current(run, &mut search) {
                Ok(()) => Ok(()),
                Err(_) => self.branch(run, x, z, 0, &mut search),
            },
            7 => match self.current(run, &mut search) {
                Ok(()) => Ok(()),
                // The second branch skips the run check of the first.
                Err(_) => self.branch_any_run(run, x, z, 1, &mut search),
            },
            _ => Err(Blocked::Wall),
        };
        if result.is_ok() {
            self.local = [search.local[0], self.local[1], search.local[2]];
        }
        result
    }

    /// Searches the current segment.
    fn current(&mut self, run: &Run, search: &mut Search) -> Result<(), Blocked> {
        let segment = run
            .segment(search.course, search.step)
            .ok_or(Blocked::Wall)?;
        let index =
            find_triangle(segment, search.local[0], search.local[2]).ok_or(Blocked::Wall)?;
        search.triangle = triangle(segment, index).ok_or(Blocked::Wall)?;
        self.triangle = index;
        self.attribute = search.triangle[3];
        Ok(())
    }

    /// Moves to the next step; past the last step the story run ends and the
    /// Gold Saucer run blocks.
    fn next(&mut self, run: &Run, x: i32, z: i32, search: &mut Search) -> Result<(), Blocked> {
        search.step += 1;
        if search.step >= run.len(search.course) {
            if run.story {
                self.ended = true;
                return Ok(());
            }
            return Err(Blocked::End);
        }
        search.local = Self::frame(run, search.course, search.step, x, z);
        // A point behind the next segment's start counts as its start line.
        if search.local[2] > 0 {
            search.local[2] = 0;
        }
        self.found(run, search)
    }

    /// Moves to the previous step, or to the last step of the parent course.
    fn previous(&mut self, run: &Run, x: i32, z: i32, search: &mut Search) -> Result<(), Blocked> {
        search.step -= 1;
        if search.step < 0 {
            let parent = run.course(search.course).map_or(-1, |course| course.parent);
            if parent < 0 {
                return Err(Blocked::Wall);
            }
            search.course = i16::from(parent);
            search.step = run.len(search.course) - 1;
        }
        search.local = Self::frame(run, search.course, search.step, x, z);
        self.found(run, search)
    }

    /// Enters branch `which` unless the Gold Saucer locks it.
    fn branch(
        &mut self,
        run: &Run,
        x: i32,
        z: i32,
        which: usize,
        search: &mut Search,
    ) -> Result<(), Blocked> {
        if !run.story && self.branch_locked(run, search.course, which) {
            return Err(if which == 0 {
                Blocked::LockedA
            } else {
                Blocked::LockedB
            });
        }
        self.enter_branch(run, x, z, which, search)
    }

    /// Enters branch `which` unless it is locked, in both runs.
    fn branch_any_run(
        &mut self,
        run: &Run,
        x: i32,
        z: i32,
        which: usize,
        search: &mut Search,
    ) -> Result<(), Blocked> {
        if self.branch_locked(run, search.course, which) {
            return Err(Blocked::LockedB);
        }
        self.enter_branch(run, x, z, which, search)
    }

    /// Returns whether branch `which` of `course` is locked.
    fn branch_locked(&self, run: &Run, course: i16, which: usize) -> bool {
        run.course(course)
            .and_then(|course| course.branches.get(which))
            .and_then(|branch| usize::try_from(*branch).ok())
            .and_then(|branch| self.locked.get(branch))
            .copied()
            .unwrap_or(false)
    }

    /// Searches the first step of branch `which`.
    fn enter_branch(
        &mut self,
        run: &Run,
        x: i32,
        z: i32,
        which: usize,
        search: &mut Search,
    ) -> Result<(), Blocked> {
        let branch = run
            .course(search.course)
            .and_then(|course| course.branches.get(which))
            .copied()
            .unwrap_or(-1);
        search.course = i16::from(branch);
        search.step = 0;
        search.local = Self::frame(run, search.course, 0, x, z);
        self.found(run, search)
    }

    /// Searches the step of `search` and adopts it on success.
    fn found(&mut self, run: &Run, search: &mut Search) -> Result<(), Blocked> {
        let segment = run
            .segment(search.course, search.step)
            .ok_or(Blocked::Wall)?;
        let index =
            find_triangle(segment, search.local[0], search.local[2]).ok_or(Blocked::Wall)?;
        search.triangle = triangle(segment, index).ok_or(Blocked::Wall)?;
        self.course = search.course;
        self.step = search.step;
        self.triangle = index;
        self.attribute = search.triangle[3];
        Ok(())
    }
}
