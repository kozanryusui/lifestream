//! Replays the Satan Slam receiver: its phases, the actor heights on its surface and its breakup.
//!
//! The receiver is the compiled ground [`data::GROUND`] drawn with the arena
//! capture. Its phases run on its own clock from owner age 15. Every update
//! draws it and samples the actor heights; the phase decides the drawing.
//!
//! | Phase | Values on phase age `a` | Events and transition |
//! | --- | --- | --- |
//! | 0 | Y scale `a * 219`, lift `(a + 1) * 219`, gray weight `a * 256` | Sound `0x14c` at age 0; age 16 enters phase 1 at age 0 in the same update. |
//! | 1 | Y scale and lift `0xdb6`, gray weight `0x1000` | Flash pair and sound `0x189` at age 4; age 21 signals and skips age 22; age 32 enters phase 2, or phase 4 on the self-only route, at age 0. |
//! | 2 | As phase 1; the shape moves toward [`data::RAISED`] by `a * 256` (Q12) | Sound `0x14b` at age 1; age 16 enters phase 3 at age 0 in the same update. |
//! | 3 | As phase 1 | Sound `0x1a5` at age 0, projectile emitter at age 6; age 70 enters phase 4 at age 0. |
//! | 4 | Y scale `0xdb6`, lift `max(0, 0xdb6 - (a + 1) * 109)`; breakup | Sound `0x152` at age 1; age 33 enters phase 5 at age 0. |
//! | 5 | Y scale, lift and gray weight 0; breakup | Age 2 ends the receiver in the same update. |
//!
//! A transition that only changes the phase number takes effect in the
//! update after it, except the drawing: an update that ends in phase 4 or
//! later draws the breakup. The phase age then advances by one.
//!
//! # Heights
//!
//! Every update samples all formation actors inside the receiver-local
//! rectangle X `±0x888`, Z `-0xe70..0xd58`, where the receiver lies in its
//! own axes. A 9x14 grid of 512-unit cells (offsets `0x888` and `0xe70`)
//! lists the faces by their ground centroid. The sampler searches the cells
//! `c - 1..c + 2` around the actor's cell, clamped to `0..8` and `0..13`, and
//! accepts faces whose X/Z contain the actor and whose normal does not point
//! down. Among them it takes the face with the smallest average Y below 1. The
//! actor's height becomes `saved - (h * lift >> 12)`, where `h` is the
//! distance from the saved height up to the face plane.
//!
//! # Breakup
//!
//! Each face keeps a record from the raised shape: centroid, delay
//! `trunc((y + 0x8ce)^2 / 0x4d85c)` from the centroid's Y, X and Z turn speeds
//! `±12 * (random & 7)` and `±12 * ((random >> 3) & 7)`, and vertical speed
//! `-(trunc(delay / 2) + 28) * ((random & 7) + 2)`. A face draws while its age
//! is below 12. On an update with breakup reach `r` (phase age plus 4), a face
//! whose delay is below `r` turns, falls and ages first. The face draws turned
//! about its centroid by `Rx * Rz`, moved by its displacement before this
//! update's fall, then scaled by the receiver's Y scale. From age 5 its gray
//! mixes toward black by `(age - 4) * 0x200`.

use super::{data, Route, CAPTURE_SIZE};
use crate::native::word;
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::{
    asset::{FrameMesh, FrameQuad, FrameVertices},
    table::TexturedFace,
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::{math::I64Vec3, prelude::*};
use rand::{rngs::SmallRng, SeedableRng};

const RISE_SOUND: u16 = 0x14c;
const FLASH_SOUND: u16 = 0x189;
const MORPH_SOUND: u16 = 0x14b;
const PROJECTILE_SOUND: u16 = 0x1a5;
const BREAKUP_SOUND: u16 = 0x152;

/// Defines the receiver-local X half extent of the sampled rectangle.
const HALF_X: i32 = 0x888;

/// Defines the receiver-local Z offset of the grid.
const OFFSET_Z: i32 = 0xe70;

/// Defines the grid's cell size in native units.
const CELL: i32 = 512;

/// Defines the grid's column count.
const COLUMNS: usize = 9;

/// Defines the grid's row count.
const ROWS: usize = 14;

/// Defines the random seed of the breakup's turn and fall speeds.
///
/// The breakup frames are built once into a frame mesh, so every Satan Slam
/// breaks up with the same speeds.
const BREAKUP_SEED: u64 = 0x5a7a_4e00;

/// Lists the events of a receiver update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    /// Plays a sound at the target-mask center.
    Sound(u16),
    /// Births the flash pair.
    Pair,
    /// Births the projectile emitter.
    Emitter,
    /// Signals the first action's release.
    Release,
}

/// Holds the values of a receiver update.
#[derive(Clone, Debug)]
pub(super) struct Update {
    /// Draws the breakup instead of the whole receiver.
    pub breakup: bool,
    /// Q12 receiver-local Y scale.
    pub scale: i32,
    /// Q12 weight of the actor heights.
    pub lift: i32,
    /// Q12 weight from raw gray 128 toward the face gray.
    pub gray: i32,
    /// Q12 weight of the raised shape.
    pub morph: i32,
    /// Breakup reach: faces with a smaller delay move.
    pub reach: i32,
    /// Events of the update.
    pub events: Vec<Event>,
}

/// Replays the receiver's updates from its birth through the update that ends it.
pub(super) fn updates(route: &Route) -> Vec<Update> {
    let mut updates = Vec::new();
    let mut phase = 0;
    let mut age: i32 = 0;
    let mut morph = 0;
    loop {
        let mut events = Vec::new();
        let mut done = false;
        let (scale, lift, gray);
        // A case that ends its phase runs the next phase's case in the same update.
        let mut case = phase;
        loop {
            match case {
                0 => {
                    if age == 0 {
                        events.push(Event::Sound(RISE_SOUND));
                    }
                    if age < 16 {
                        (scale, lift, gray) = (age * 0xdb, (age + 1) * 0xdb, age << 8);
                        break;
                    }
                    phase = 1;
                    age = 0;
                    case = 1;
                }
                1 => {
                    (scale, lift, gray) = (0xdb6, 0xdb6, 0x1000);
                    if age == 4 {
                        events.push(Event::Pair);
                        events.push(Event::Sound(FLASH_SOUND));
                    }
                    if age == 21 {
                        events.push(Event::Release);
                        age += 1;
                    }
                    if age > 31 {
                        phase = if route.self_only { 4 } else { 2 };
                        age = 0;
                    }
                    break;
                }
                2 => {
                    if age == 1 {
                        events.push(Event::Sound(MORPH_SOUND));
                    }
                    morph = age << 8;
                    if age < 16 {
                        (scale, lift, gray) = (0xdb6, 0xdb6, 0x1000);
                        break;
                    }
                    phase = 3;
                    age = 0;
                    case = 3;
                }
                3 => {
                    (scale, lift, gray) = (0xdb6, 0xdb6, 0x1000);
                    if age == 0 {
                        events.push(Event::Sound(PROJECTILE_SOUND));
                    }
                    if age == 6 {
                        events.push(Event::Emitter);
                    }
                    if age > 69 {
                        phase = 4;
                        age = 0;
                    }
                    break;
                }
                4 => {
                    // The breakup does not read the gray weight.
                    (scale, lift, gray) = (0xdb6, (0xdb6 - (age + 1) * 0x6d).max(0), 0);
                    if age == 1 {
                        events.push(Event::Sound(BREAKUP_SOUND));
                    }
                    if age > 32 {
                        phase = 5;
                        age = 0;
                    }
                    break;
                }
                5 => {
                    if age < 2 {
                        (scale, lift, gray) = (0, 0, 0);
                        break;
                    }
                    phase = 6;
                    age = 0;
                    case = 6;
                }
                _ => {
                    (scale, lift, gray) = (0, 0, 0);
                    done = true;
                    break;
                }
            }
        }
        updates.push(Update {
            breakup: phase >= 4,
            scale,
            lift,
            gray,
            morph,
            reach: age + 4,
            events,
        });
        if done {
            break;
        }
        age += 1;
    }
    updates
}

/// Returns the receiver's native vertex positions at a Q12 weight of the raised shape.
///
/// Each axis adds `(raised - ground) * weight >> 12`.
pub(super) fn positions(morph: i32) -> Vec<IVec3> {
    data::GROUND_POSITIONS
        .iter()
        .zip(&data::RAISED)
        .map(|(ground, raised)| {
            let ground = IVec3::from_array(ground.map(i32::from));
            let raised = IVec3::from_array(raised.map(i32::from));
            ground + Q12Vec3(raised - ground).scale(morph)
        })
        .collect()
}

/// Describes a receiver face: its corners and gray.
#[derive(Clone)]
struct Face {
    /// Vertex indices; triangles repeat their last corner.
    vertices: [usize; 4],
    /// Corner count: 3 or 4.
    count: usize,
    /// Texture coordinates in capture pixels.
    uv: [[u8; 2]; 4],
    /// Display brightness from 0 through 255.
    brightness: u8,
}

/// Lists the receiver faces in record order: triangles, then quads.
fn faces() -> Vec<Face> {
    data::GROUND
        .textured
        .iter()
        .map(|face| match face {
            TexturedFace::Triangle {
                vertices,
                uv,
                brightness,
            } => Face {
                vertices: [vertices[0], vertices[1], vertices[2], vertices[2]].map(usize::from),
                count: 3,
                uv: [uv[0], uv[1], uv[2], uv[2]],
                brightness: *brightness,
            },
            TexturedFace::Quad {
                vertices,
                uv,
                brightness,
            } => Face {
                vertices: vertices.map(usize::from),
                count: 4,
                uv: *uv,
                brightness: *brightness,
            },
        })
        .collect()
}

/// Returns a face's centroid: the truncated mean of its corners.
fn centroid(face: &Face, positions: &[IVec3]) -> Option<IVec3> {
    let mut sum = IVec3::ZERO;
    for vertex in &face.vertices[..face.count] {
        sum += *positions.get(*vertex)?;
    }
    Some(sum / face.count as i32)
}

/// Lists the faces of each grid cell, newest insertion first.
#[derive(Clone)]
pub(super) struct Grid {
    /// Receiver faces in record order.
    faces: Vec<Face>,
    /// Face lists of each cell, indexed by row and column.
    cells: Vec<Vec<usize>>,
}

impl Grid {
    /// Lists the faces by the cell of their ground centroid.
    pub(super) fn new() -> Self {
        let ground = positions(0);
        let faces = faces();
        let mut cells = vec![Vec::new(); COLUMNS * ROWS];
        for (index, face) in faces.iter().enumerate() {
            let Some(center) = centroid(face, &ground) else {
                continue;
            };
            let column = (center.x + HALF_X) / CELL;
            let row = (center.z + OFFSET_Z) / CELL;
            if (0..COLUMNS as i32).contains(&column) && (0..ROWS as i32).contains(&row) {
                // A face joins the front of its cell's list, so later faces come first.
                if let Some(cell) = cells.get_mut(row as usize * COLUMNS + column as usize) {
                    cell.insert(0, index);
                }
            }
        }
        Self { faces, cells }
    }

    /// Returns the native height `h` above a saved actor height, or `None` when no face accepts the actor.
    ///
    /// `local` is the actor's receiver-local native X/Z and `saved` its saved native Y.
    pub(super) fn height(&self, positions: &[IVec3], local: IVec2, saved: i32) -> Option<i32> {
        let column = (local.x + HALF_X) / CELL;
        let row = (local.y + OFFSET_Z) / CELL;
        let span = |center: i32, last: i32| {
            let clamp = |value: i32| if value < 0 { 0 } else { value.min(last) };
            clamp(center - 1)..clamp(center + 2)
        };
        let mut best = 1;
        let mut found = None;
        for row in span(row, ROWS as i32 - 1) {
            for column in span(column, COLUMNS as i32 - 1) {
                let Some(cell) = self.cells.get(row as usize * COLUMNS + column as usize) else {
                    continue;
                };
                for index in cell {
                    let Some(face) = self.faces.get(*index) else {
                        continue;
                    };
                    let corner = |slot: usize| {
                        face.vertices
                            .get(slot)
                            .and_then(|vertex| positions.get(*vertex))
                            .cloned()
                    };
                    let (Some(v0), Some(v1), Some(v2), Some(v3)) =
                        (corner(0), corner(1), corner(2), corner(3))
                    else {
                        continue;
                    };
                    let mut inside = contains(local, &v0, &v1, &v2);
                    let average = if face.count == 3 {
                        (v0.y + v1.y + v2.y) / 3
                    } else {
                        if !inside {
                            inside = contains(local, &v1, &v3, &v2);
                        }
                        (v0.y + v1.y + v2.y + v3.y) / 4
                    };
                    if !inside || average >= best {
                        continue;
                    }
                    let normal = (v1 - v2).as_i64vec3().cross((v0 - v1).as_i64vec3());
                    if normal.y >= 1 {
                        continue;
                    }
                    best = average;
                    found = Some((v0, normal));
                }
            }
        }
        let (point, normal) = found?;
        let length = normal.as_dvec3().length();
        if length < 1.0 {
            return None;
        }
        let unit = (normal.as_dvec3() * 4096.0 / length).as_i64vec3();
        if unit.y == 0 {
            return None;
        }
        let actor = I64Vec3::new(i64::from(local.x), i64::from(saved), i64::from(local.y));
        let height = (point.as_i64vec3().dot(unit) - actor.dot(unit)) / -unit.y;
        Some(i32::from(height as i16))
    }
}

/// Returns whether the X/Z point lies inside the triangle `a, b, c`.
///
/// Each edge value is `(p.x - a.x) * -(b.z - a.z) + (p.z - a.z) * (b.x - a.x)`;
/// zero counts as negative, and the point lies inside when all three are negative.
fn contains(point: IVec2, a: &IVec3, b: &IVec3, c: &IVec3) -> bool {
    let edge = |from: &IVec3, to: &IVec3| {
        let value = i64::from(point.x - from.x) * -i64::from(to.z - from.z)
            + i64::from(point.y - from.z) * i64::from(to.x - from.x);
        if value == 0 {
            -1
        } else {
            value
        }
    };
    edge(a, b) < 0 && edge(b, c) < 0 && edge(c, a) < 0
}

/// Holds a breakup face's record.
struct Record {
    /// Native centroid of the raised face.
    centroid: IVec3,
    /// Delay against the breakup reach.
    delay: i32,
    /// Native X turn.
    turn_x: i32,
    /// Native Z turn.
    turn_z: i32,
    /// Native X turn speed per update.
    speed_x: i32,
    /// Native Z turn speed per update.
    speed_z: i32,
    /// Native downward displacement.
    fall: i32,
    /// Native vertical speed per update.
    rise: i32,
    /// Age; the face draws below 12.
    age: i32,
}

/// Returns the number of breakup frames of the ordinary route; the self-only frames follow them.
pub(super) fn breakup_frames(ordinary: &[Update]) -> usize {
    ordinary.iter().filter(|update| update.breakup).count()
}

/// Builds the opaque breakup frames: faces of ages 0 to 4.
pub(super) fn breakup_opaque() -> Result<FrameMesh> {
    breakup(false)
}

/// Builds the fading breakup frames: faces of ages 5 to 11, whose gray falls to black.
pub(super) fn breakup_fading() -> Result<FrameMesh> {
    breakup(true)
}

/// Builds the breakup frames of both routes: the ordinary route, then the self-only route.
///
/// The ordinary route breaks the raised shape apart; the self-only route
/// breaks the ground shape with the raised centroids. A frame draws a quad per
/// face: four vertices with a gray and capture coordinates. `fading` selects
/// the faces of ages 5 and up; the other faces, and faces that do not draw,
/// collapse onto their first corner.
fn breakup(fading: bool) -> Result<FrameMesh> {
    let faces = faces();
    let raised = positions(0x1000);
    let mut quads = Vec::with_capacity(faces.len());
    for (index, face) in faces.iter().enumerate() {
        let first = index * 4;
        let uvs = face.uv.map(|uv| {
            Vec2::new(
                f32::from(uv[0]) / CAPTURE_SIZE.x as f32,
                f32::from(uv[1]) / CAPTURE_SIZE.y as f32,
            )
        });
        quads.push(FrameQuad {
            vertices: [first, first + 1, first + 2, first + 3],
            uvs,
        });
    }
    let mut frames = Vec::new();
    for route in [Route { self_only: false }, Route { self_only: true }] {
        let mesh = if route.self_only {
            positions(0)
        } else {
            raised.clone()
        };
        let mut random = SmallRng::seed_from_u64(BREAKUP_SEED);
        let mut records = Vec::with_capacity(faces.len());
        for face in &faces {
            let center = centroid(face, &raised).context("satan slam face is incomplete")?;
            let delay = word(((center.y + 0x8ce) * (center.y + 0x8ce)) / 0x4d85c);
            let value = rand15(&mut random);
            let sign = |positive: bool| if positive { 1 } else { -1 };
            records.push(Record {
                centroid: center,
                delay,
                turn_x: 0,
                turn_z: 0,
                speed_x: (value & 7) * 12 * sign(value & 0x800 != 0),
                speed_z: ((value >> 3) & 7) * 12 * sign(value & 0x4080 != 0),
                fall: 0,
                rise: word(-((delay >> 1) + 28) * ((value & 7) + 2)),
                age: 0,
            });
        }
        for update in updates(&route).iter().filter(|update| update.breakup) {
            let mut positions = Vec::with_capacity(faces.len() * 4);
            let mut colors = Vec::with_capacity(faces.len() * 4);
            for (face, record) in faces.iter().zip(&mut records) {
                let corners = face.vertices.map(|vertex| mesh.get(vertex).cloned());
                if record.age >= 12 {
                    let hidden = corners[0].unwrap_or(record.centroid);
                    positions.extend([scaled_world(hidden.as_vec3(), update.scale); 4]);
                    colors.extend([Vec4::new(0.0, 0.0, 0.0, 1.0); 4]);
                    continue;
                }
                let lift = IVec3::new(0, record.fall, 0);
                if record.delay < update.reach {
                    record.turn_x += record.speed_x;
                    record.turn_z += record.speed_z;
                    record.fall += record.rise;
                    record.age += 1;
                }
                if (record.age >= 5) != fading {
                    let hidden = corners[0].unwrap_or(record.centroid);
                    positions.extend([scaled_world(hidden.as_vec3(), update.scale); 4]);
                    colors.extend([Vec4::new(0.0, 0.0, 0.0, 1.0); 4]);
                    continue;
                }
                // Native Rx * Rz with column vectors turns about Z first.
                let turn = Mat3::from_rotation_x(Angle(record.turn_x).radians())
                    * Mat3::from_rotation_z(Angle(record.turn_z).radians());
                let origin = record.centroid + lift;
                // Raw gray g doubles; the brightness holds min(2g, 255).
                let gray = (i32::from(face.brightness) + 1) / 2;
                let gray = if record.age < 5 {
                    gray
                } else {
                    gray - Q12(gray).mul(((record.age - 4) * 0x200).min(0x1000))
                };
                let color = Vec3::splat(color::modulation(gray)).extend(1.0);
                for corner in corners {
                    let corner = corner.context("satan slam corner is absent")?;
                    let local = (corner - record.centroid).as_vec3();
                    let turned = origin.as_vec3() + turn * local;
                    positions.push(scaled_world(turned, update.scale));
                    colors.push(color);
                }
            }
            frames.push(FrameVertices {
                positions,
                colors,
                uvs: None,
            });
        }
    }
    Ok(FrameMesh { quads, frames })
}

/// Scales a native point's Y by a Q12 scale and converts it to Bevy units: `(x, -y, -z) * 0.01`.
fn scaled_world(point: Vec3, scale: i32) -> Vec3 {
    Vec3::new(point.x, -point.y * Q12(scale).to_f32(), -point.z) * BATTLE_SCALE
}
