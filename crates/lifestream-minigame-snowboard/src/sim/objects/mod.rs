//! Runs the course objects: balloons, signs, snowmen, trees, penguins and
//! the other things on the slopes.
//!
//! Every global course step has an optional step event. The course walk
//! calls the events of the drawn steps; an event spawns its objects the
//! first time it runs and may run a check on every call. Objects live in 32
//! slots. Every tick [`SnowboardSim::update_objects`] runs their behaviours,
//! adds them to the draw list and tests the rider against them.
//!
//! # Preview
//!
//! The course walk draws more steps than run step events. For those steps
//! [`SnowboardSim::preview_objects`] spawns the objects into a separate pool
//! and draws them in their spawn pose. The preview does not change the
//! object slots, the tree row offset or the sounds, so the objects still
//! spawn and start moving when their step event first runs.
//!
//! # Hits
//!
//! A hit needs the rider within the object's radius in X, Z and distance,
//! and between `height` above and `0x100` below the object (Y down). The
//! object's result table picks the rider state by the rider's height (below
//! the split height) and speed (above `0x100`): `0xff` lets the rider pass,
//! `0` stops it, `0x80` crashes it, `0x81` (Gold Saucer) crashes it at a
//! quarter of its speed and `8` stumbles it at half speed. A hit that does
//! not pass also restores the rider's previous position.
//!
//! # Coordinate space
//!
//! Object positions and velocities use Q12 world units with Y pointing down;
//! rotations use angle units.

pub(crate) mod events;
mod gold;
mod spawn;
mod story;

use super::{
    draw::{ModelDraw, ModelKind},
    SnowboardSim,
};
use crate::tables::{HitResult, RiderState, Template};
use lifestream_fixed::{vector, Q12};

use bevy::math::{Mat3, Vec3};
use rand::rngs::SmallRng;

pub(crate) use crate::tables::Behaviour;

/// Object slots.
pub(crate) const SLOTS: usize = 32;
/// Object slots of the preview pool.
///
/// The preview covers 60 steps, so it holds more objects than the course
/// pool.
const PREVIEW_SLOTS: usize = 256;

/// Holds a course object.
#[derive(Debug, Clone, Default)]
pub(crate) struct Object {
    /// Activity: `0` free, `1` active, `2` kept after its step passes.
    pub active: u8,
    /// Hit flags: `1` touched, `2` touched above speed `0x100`.
    pub hit: u8,
    /// Global step index of the object.
    pub step: i16,
    /// TMD object, `0` for none.
    pub model: u16,
    /// Attached TMD object, `0` for none.
    pub attachment: u16,
    /// Left shift of the matrix: the scale exponent.
    pub shift: i16,
    /// Raw draw kind `0..=3`: flat, lit, textured or translucent.
    pub draw_kind: u32,
    /// Draw parameter.
    pub draw_param: u32,
    /// Hit radius in world units, `0` for no hits.
    pub radius: i16,
    /// Hit height above the object in world units.
    pub height: i16,
    /// Split height of the low hit results in world units.
    pub split: i16,
    /// Hit result per hit: low, high, low fast, high fast.
    pub results: [HitResult; 4],
    /// Rotation `x, y, z` in angle units.
    pub rotation: [i16; 3],
    /// Whether the cached matrix matches the rotation.
    pub matrix_ready: bool,
    /// Position in Q12 world units.
    pub position: [i32; 3],
    /// Rest height in Q12 world units: the ground or landing height.
    pub rest: i32,
    /// Behaviour, `None` for a static object.
    pub behaviour: Option<Behaviour>,
    /// Behaviour parameters; links to other objects hold their slot.
    pub params: [i32; 4],
    /// Cached Q12 matrix rows of the rotation and the scale.
    pub matrix: [i16; 9],
    /// Velocity in Q12 world units per tick; the fourth word is a
    /// behaviour value.
    pub velocity: [i32; 4],
    /// Rider velocity X, Z at a fast hit.
    pub hit_velocity: [i32; 2],
    /// Behaviour counters.
    pub counters: [i16; 3],
    /// Fade-out counter; `-1` hides the object, nonzero values draw it every
    /// other tick.
    pub blink: i16,
    /// Blink tick counter.
    pub blink_tick: u16,
}

impl Object {
    /// Returns the object of a template at a step with an activity.
    pub(crate) fn from_template(template: &Template, step: i16, active: u8) -> Self {
        Self {
            active,
            hit: 0,
            step,
            model: template.model,
            attachment: template.attachment,
            shift: template.shift,
            draw_kind: template.draw_kind,
            draw_param: template.draw_param,
            radius: template.radius,
            height: template.height,
            split: template.split,
            results: template.results.clone(),
            rotation: template.rotation,
            matrix_ready: false,
            position: template.position,
            rest: template.rest,
            behaviour: template.behaviour,
            params: template.params,
            ..Self::default()
        }
    }

    /// Moves the object by its velocity on all axes.
    pub(crate) fn advance(&mut self) {
        for axis in 0..3 {
            self.position[axis] = self.position[axis].wrapping_add(self.velocity[axis]);
        }
    }

    /// Sets a rotation axis and invalidates the cached matrix.
    pub(crate) fn turn(&mut self, axis: usize, angle: i16) {
        self.rotation[axis] = angle;
        self.matrix_ready = false;
    }

    /// Adds to a rotation axis and invalidates the cached matrix.
    pub(crate) fn spin(&mut self, axis: usize, delta: i16) {
        self.rotation[axis] = self.rotation[axis].wrapping_add(delta);
        self.matrix_ready = false;
    }

    /// Computes the cached matrix from the rotation and the scale when the
    /// rotation changed.
    fn refresh_matrix(&mut self, story: bool) {
        if self.matrix_ready {
            return;
        }
        let mut matrix = effect_matrix(self.rotation, story);
        if self.shift != 0 {
            for value in &mut matrix {
                *value = value.wrapping_shl(self.shift as u32);
            }
        }
        self.matrix = matrix;
        self.matrix_ready = true;
    }

    /// Counts counter `index` up and returns its previous value.
    pub(crate) fn count(&mut self, index: usize) -> i16 {
        let value = self.counters[index];
        self.counters[index] = value.wrapping_add(1);
        value
    }

    /// Counts the fade-out after `delay` ticks of counter `index` and frees
    /// the object after 31 fade ticks.
    pub(crate) fn fade_after(&mut self, index: usize, delay: i16) {
        if self.count(index) > delay {
            let blink = self.blink as u16;
            self.blink = self.blink.wrapping_add(1);
            if blink > 0x1e {
                self.active = 0;
            }
        }
    }
}

/// Holds the object slots and the state that all objects read.
#[derive(Debug, Clone)]
pub(crate) struct Objects {
    /// Object slots.
    pub slots: Vec<Object>,
    /// Slot where the next allocation search starts.
    pub cursor: usize,
    /// Steps whose event ran.
    pub visited: Vec<bool>,
    /// Step of the last obstacle hit that scatters nearby balloons, `0` for
    /// none.
    pub scatter_step: i16,
    /// Story step of the last sign or penguin hit that moves nearby
    /// balloons and penguins.
    pub story_scatter: i16,
    /// Rotating offset index of the story tree rows.
    pub tree_row: usize,
    /// Frame of the last falling tree sound.
    pub thud_frame: u16,
    /// Volume of the last falling tree sound.
    pub thud_volume: i16,
}

impl Default for Objects {
    fn default() -> Self {
        Self {
            slots: vec![Object::default(); SLOTS],
            cursor: 0,
            visited: Vec::new(),
            scatter_step: 0,
            story_scatter: 0,
            tree_row: 0,
            thud_frame: 0,
            thud_volume: 0,
        }
    }
}

impl Objects {
    /// Frees the slots and forgets the visited steps of a run.
    pub(crate) fn reset(&mut self, run: &super::course::Run) {
        self.slots = vec![Object::default(); SLOTS];
        self.cursor = 0;
        let steps = if run.story { 0x97 * 4 } else { 0xa0 * 4 };
        self.visited = vec![false; steps];
        self.scatter_step = 0;
        self.story_scatter = 0;
    }

    /// Returns a free slot from the cursor on and moves the cursor past it.
    pub(crate) fn allocate(&mut self) -> Option<usize> {
        let count = self.slots.len();
        for offset in 0..count {
            let slot = (self.cursor + offset) % count;
            if self.slots[slot].active == 0 {
                self.cursor = (slot + 1) % count;
                return Some(slot);
            }
        }
        None
    }
}

/// Adds an object's model and attachment to the draw list.
///
/// `origin` is the course origin in world units.
fn draw_object(models: &mut Vec<ModelDraw>, object: &mut Object, origin: [i32; 3], story: bool) {
    object.refresh_matrix(story);
    if !story && object.model == 0 {
        return;
    }
    // The rows draw with row vectors; the column form is the transpose.
    let rotation =
        Mat3::from_cols_array(&object.matrix.map(|value| Q12(i32::from(value)).to_f32()));
    let translation = Vec3::new(
        (Q12(object.position[0]).floor() - origin[0]) as f32,
        (Q12(object.position[1]).floor() - origin[1]) as f32,
        (Q12(object.position[2]).floor() - origin[2]) as f32,
    );
    let kind = ModelKind::from_raw(object.draw_kind, object.draw_param);
    let attachment = (object.attachment != 0).then_some(object.attachment);
    for model in std::iter::once(object.model).chain(attachment) {
        models.push(ModelDraw {
            object: model,
            kind: kind.clone(),
            param: object.draw_param,
            rotation,
            translation,
        });
    }
}

/// Returns the Q12 matrix rows of an effect rotation.
///
/// The Gold Saucer rotates `X * Y * Z` and the story run `Y * X * Z` with
/// row vectors; each element truncates to Q12.
fn effect_matrix(angles: [i16; 3], story: bool) -> [i16; 9] {
    let radians = angles.map(|angle| (f32::from(angle) * 0.087_890_625).to_radians());
    let (sx, cx) = radians[0].sin_cos();
    let (sy, cy) = radians[1].sin_cos();
    let (sz, cz) = radians[2].sin_cos();
    // Row-vector matrices of the three axes, row-major.
    let x = Mat3::from_cols_array(&[1.0, 0.0, 0.0, 0.0, cx, sx, 0.0, -sx, cx]).transpose();
    let y = Mat3::from_cols_array(&[cy, 0.0, -sy, 0.0, 1.0, 0.0, sy, 0.0, cy]).transpose();
    let z = Mat3::from_cols_array(&[cz, sz, 0.0, -sz, cz, 0.0, 0.0, 0.0, 1.0]).transpose();
    let product = if story { y * x * z } else { x * y * z };
    // The rows of the product in row-major order.
    let rows = product.transpose().to_cols_array();
    rows.map(|value| Q12::from_f32_trunc(value).0 as i16)
}

impl SnowboardSim {
    /// Runs the step event of a global step; the first call spawns.
    pub(crate) fn step_event(&mut self, global: i16) {
        let Ok(index) = usize::try_from(global) else {
            return;
        };
        let first = match self.objects.visited.get_mut(index) {
            Some(visited) => {
                let first = !*visited;
                *visited = true;
                first
            }
            None => false,
        };
        self.run_step_event(global, first);
    }

    /// Draws the objects that the step events of `steps` would spawn, in
    /// their spawn pose.
    ///
    /// Steps whose event already ran are skipped. The spawns run against a
    /// separate pool; the course objects, the tree row offset and the sounds
    /// stay unchanged.
    pub(crate) fn preview_objects(&mut self, steps: &[i16]) {
        if steps.is_empty() {
            return;
        }
        let pool = Objects {
            slots: vec![Object::default(); PREVIEW_SLOTS],
            cursor: 0,
            visited: Vec::new(),
            ..self.objects.clone()
        };
        let objects = std::mem::replace(&mut self.objects, pool);
        let sounds = self.sounds.len();
        for global in steps {
            let visited = usize::try_from(*global)
                .ok()
                .and_then(|index| objects.visited.get(index))
                .copied()
                .unwrap_or(true);
            if !visited {
                self.spawn_step(*global);
            }
        }
        let mut preview = std::mem::replace(&mut self.objects, objects);
        self.sounds.truncate(sounds);
        let story = self.run.story;
        for object in &mut preview.slots {
            if object.active != 0 && object.blink != -1 {
                draw_object(&mut self.frame_draw.models, object, self.origin, story);
            }
        }
    }

    /// Runs the behaviours, draws the objects and tests the rider against
    /// them.
    pub(crate) fn update_objects(&mut self, rng: &mut SmallRng) {
        let player_step = self.track.global;
        let running = self.running;
        let story = self.run.story;
        let player = self.body.position.map(|value| Q12(value as i32).floor());
        for slot in 0..SLOTS {
            if self.objects.slots[slot].active == 0 {
                continue;
            }
            let object = &self.objects.slots[slot];
            let keep = !story && object.active & 2 != 0;
            if !keep && object.step < player_step {
                self.objects.slots[slot].active = 0;
                self.objects.cursor = slot;
                continue;
            }
            if running && self.objects.slots[slot].behaviour.is_some() {
                self.behave(slot, rng);
                if self.objects.slots[slot].active == 0 {
                    continue;
                }
            }
            let object = &mut self.objects.slots[slot];
            if object.blink == -1 {
                continue;
            }
            if self.frame_draw.scene && object.blink != 0 {
                object.blink_tick = object.blink_tick.wrapping_add(1);
                if object.blink_tick & 1 != 0 {
                    continue;
                }
            }
            object.refresh_matrix(story);
            if self.frame_draw.scene {
                draw_object(&mut self.frame_draw.models, object, self.origin, story);
            }
            self.hit_test(slot, player, player_step);
        }
    }

    /// Tests the rider against an object and applies the hit result.
    fn hit_test(&mut self, slot: usize, player: [i32; 3], player_step: i16) {
        let story = self.run.story;
        let crashing = self.body.state.is_crash() && self.body.state_ticks <= 7;
        let object = &self.objects.slots[slot];
        let present = if story {
            object.step == player_step
        } else {
            object.active & 2 != 0 || object.step == player_step
        };
        if object.radius == 0 || !present || crashing {
            return;
        }
        let object_y = Q12(object.position[1]).floor();
        if !(object_y - i32::from(object.height) <= player[1] && player[1] <= object_y + 0x100) {
            return;
        }
        let low = usize::from(player[1] < object_y - i32::from(object.split));
        let radius = i32::from(object.radius);
        let dx = (player[0] - Q12(object.position[0]).floor()).abs();
        let dz = (player[2] - Q12(object.position[2]).floor()).abs();
        if dx > radius || dz > radius || vector::isqrt(i64::from(dx * dx + dz * dz)) > radius {
            return;
        }
        let object = &mut self.objects.slots[slot];
        object.hit |= 1;
        if object.results[0] == HitResult::Pass {
            return;
        }
        self.restore_place();
        let mut index = low;
        if self.body.speed > 0x100 {
            index += 2;
            let object = &mut self.objects.slots[slot];
            object.hit |= 2;
            object.hit_velocity = [self.body.velocity[0] as i32, self.body.velocity[2] as i32];
        }
        let Some(result) = self.objects.slots[slot].results.get(index).cloned() else {
            return;
        };
        let mut state = match result {
            HitResult::Pass => return,
            HitResult::Stop => {
                self.body.velocity[2] = 0.0;
                self.body.velocity[0] = 0.0;
                return;
            }
            HitResult::CrashBySpeed => {
                if self.body.state == RiderState::Fall || self.body.speed < 0x281 {
                    RiderState::CrashBack
                } else {
                    RiderState::Stumble
                }
            }
            HitResult::SlowCrash => {
                self.body.velocity[0] *= 0.25;
                self.body.velocity[2] *= 0.25;
                RiderState::CrashBack
            }
            HitResult::State(state) => state,
        };
        if state == RiderState::Stumble {
            if i32::from(self.track.triangle) % 0xc > 5 {
                state = RiderState::StumbleMirrored;
            }
            self.body.velocity[0] -= self.body.velocity[0] * 0.5;
            self.body.velocity[2] -= self.body.velocity[2] * 0.5;
        }
        self.body.enter(state);
    }

    /// Runs the behaviour of an object.
    fn behave(&mut self, slot: usize, rng: &mut SmallRng) {
        let Some(behaviour) = self.objects.slots[slot].behaviour else {
            return;
        };
        if !self.gold_behaviour(slot, &behaviour, rng) {
            self.story_behaviour(slot, &behaviour, rng);
        }
    }
}
