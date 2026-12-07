//! Runs a released wild chocobo away from the player along a searched triangle path.
//!
//! Dismounting a wild chocobo (model 4) requests a path search that starts at
//! the player's triangle on the next fixed tick and advances one step per tick.
//! When the chocobo's script sets chocobo state 3, the chocobo moves along the
//! found path and is released at its end. The VM tick removes the released
//! entity before the next script pass.
//!
//! # Search
//!
//! The search walks shared triangle edges depth first with a stack of at most
//! [`MAX_ROUTE`] triangles. The first edge points along the camera yaw; later
//! edges prefer the side farther from the player. Triangles must be unvisited,
//! chocobo terrain and not mesh event 4. Edges on a mesh boundary continue in
//! the neighbouring mesh through a probe [`BOUNDARY_INSET`] units inside it.
//! The search ends when a stack push would exceed [`MAX_ROUTE`], when its
//! triangle is no longer drawn, or when a boundary crossing reaches a mesh
//! that is not drawn. Inside the swamp region the fixed route target replaces
//! the camera yaw and the player, and drawing does not end the search.
//!
//! Lifestream's drawn terrain covers its own view distance and screen, so a
//! path can reach farther than in the original before it leaves the view.

use super::route::{FIXED_TARGET, FIXED_TARGET_X, FIXED_TARGET_Z};
use crate::{
    angle,
    coordinates::{self, NearbyImage},
    render::{TerrainScene, WorldRenderView},
    terrain::{TerrainAccess, WorldTerrain},
};

use bevy::prelude::*;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_vm_world::entity::EntityRef;
use std::collections::HashSet;

/// Maximum number of triangles on a release path.
const MAX_ROUTE: usize = 40;
/// Distance in world units that a boundary probe reaches into the neighbouring mesh.
const BOUNDARY_INSET: f32 = 10.0;
/// Mesh-local coordinate at or above which a vertex lies on the far mesh boundary, `0x1ff7`.
const FAR_BOUNDARY: f32 = 8183.0;
/// Mesh-local coordinate of a probe placed inside the far boundary, `0x1ff6`.
const FAR_PROBE: f32 = 8182.0;
/// Release follower movement in world units per fixed tick, `0x78`.
const FOLLOWER_STEP: f32 = 120.0;
/// Manhattan distance in world units at which a follower stops near the fixed swamp target.
const SWAMP_ARRIVAL: f32 = 2000.0;
/// Starting value of a follower's previous target distance, `0x7fff`.
const FAR_DISTANCE: f32 = 32767.0;

/// Identifies a terrain triangle by canonical mesh coordinate and face index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Triangle {
    /// Canonical X/Z mesh indices.
    mesh: IVec2,
    /// Face index within the mesh.
    face: usize,
}

/// Holds a searched triangle and the edges already tried from it.
#[derive(Clone, Debug)]
struct Entry {
    /// Triangle on the path.
    triangle: Triangle,
    /// Edge bits tried or entered: `1` for vertices 0-1, `2` for 1-2, `4` for 2-0.
    edges: u8,
}

/// Describes a pending crossing into a neighbouring mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Crossing {
    /// No crossing is pending.
    #[default]
    None,
    /// The neighbouring mesh is not drawn; the next step ends the search with the current path.
    Unresolved,
    /// The neighbouring triangle is not usable; the next step drops the current triangle.
    Failed,
}

/// Describes release search progress.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum SearchStatus {
    /// No search has run.
    #[default]
    Idle,
    /// The search advances one step per fixed tick.
    Searching,
    /// The search ended with a path.
    Found,
    /// The search ran out of triangles; no follower starts.
    Exhausted,
}

/// Moves the released chocobo along the found path.
#[derive(Debug)]
struct Follower {
    /// Released chocobo actor.
    identity: EntityRef,
    /// Path index of the current target triangle.
    index: usize,
    /// Target X/Z in world units.
    target: Vec2,
    /// Movement heading toward the target in radians.
    heading: f32,
    /// Manhattan distance to the target in the previous tick, in world units.
    previous: f32,
    /// Whether the next tick advances to the next target triangle.
    refresh: bool,
    /// Whether the follower waited its first tick at the path start.
    started: bool,
}

/// Owns the release path search and the released chocobo's run.
#[derive(Default)]
pub(crate) struct ReleaseRun {
    /// Set by a wild chocobo dismount; the next tick starts the search.
    pub requested: bool,
    /// Search progress.
    status: SearchStatus,
    /// Search stack, then the found path from the player's triangle outward.
    stack: Vec<Entry>,
    /// Triangles entered by the current search within a mesh.
    visited: HashSet<Triangle>,
    /// Triangle expanded by the latest step, cleared while it stays drawn.
    pending: Option<Triangle>,
    /// Pending boundary crossing result.
    crossing: Crossing,
    /// Whether the player started the search inside the fixed-target swamp region.
    swamp: bool,
    /// Active release follower.
    follower: Option<Follower>,
}

/// Supplies camera data that decides whether a triangle is drawn.
pub(crate) struct DrawnTerrain<'a> {
    /// Terrain display neighborhood and bend view.
    pub scene: &'a TerrainScene,
    /// World camera and its global transform.
    pub camera: (&'a Camera, &'a GlobalTransform),
}

impl DrawnTerrain<'_> {
    /// Reports whether some vertex projects inside the viewport horizontally and some vertex vertically.
    fn shows(&self, terrain: &WorldTerrain, triangle: &Triangle) -> bool {
        if !self.scene.draws(triangle.mesh) {
            return false;
        }
        let (_, mesh) = terrain.mesh(triangle.mesh);
        let Some(face) = mesh.faces.get(triangle.face) else {
            return false;
        };
        let view: &WorldRenderView = &self.scene.view;
        let origin = (triangle.mesh * coordinates::MESH_EXTENT).as_vec2();
        let (mut horizontal, mut vertical) = (false, false);
        for index in face.vertices {
            let Some(local) = mesh.positions.get(usize::from(index)) else {
                return false;
            };
            let world = Vec3::new(origin.x + local.x, local.y, origin.y + local.z);
            let delta = coordinates::displacement(&view.focus, &world, NearbyImage::Display);
            let display = view.vertex(Vec3::new(delta.x, world.y - view.focus.y, delta.y));
            let (camera, transform) = self.camera;
            let Some(ndc) = camera.world_to_ndc(transform, display) else {
                continue;
            };
            horizontal |= (-1.0..1.0).contains(&ndc.x);
            vertical |= ndc.y > -1.0 && ndc.y <= 1.0;
        }
        horizontal && vertical
    }
}

impl ReleaseRun {
    /// Starts a requested search from the player's triangle when no search is running.
    pub fn begin(&mut self, player: &Vec3, triangle: Option<(IVec2, usize)>) {
        if !self.requested || self.status == SearchStatus::Searching {
            return;
        }
        self.requested = false;
        let Some((mesh, face)) = triangle else {
            return;
        };
        let root = Triangle { mesh, face };
        self.stack = vec![Entry {
            triangle: root,
            edges: 0,
        }];
        self.visited = HashSet::from([root]);
        self.pending = None;
        self.crossing = Crossing::None;
        self.status = SearchStatus::Searching;
        self.swamp = FIXED_TARGET_X.contains(&player.x) && FIXED_TARGET_Z.contains(&player.z);
    }

    /// Advances the search by one step.
    ///
    /// `player` is the player's current position and `yaw` the camera yaw in radians.
    pub fn step(
        &mut self,
        terrain: &WorldTerrain,
        player: &Vec3,
        yaw: f32,
        drawn: Option<&DrawnTerrain>,
    ) {
        if self.status != SearchStatus::Searching {
            return;
        }
        // Drawing the expanded triangle lets the search continue.
        if self
            .pending
            .is_some_and(|triangle| drawn.is_some_and(|drawn| drawn.shows(terrain, &triangle)))
        {
            self.pending = None;
        }
        if self.crossing != Crossing::None || (self.pending.is_some() && !self.swamp) {
            if std::mem::replace(&mut self.crossing, Crossing::None) == Crossing::Failed {
                self.stack.pop();
                if self.stack.is_empty() {
                    self.status = SearchStatus::Exhausted;
                }
            } else {
                self.status = SearchStatus::Found;
            }
            return;
        }
        let Some(top) = self.stack.last().cloned() else {
            self.status = SearchStatus::Exhausted;
            return;
        };
        self.pending = Some(top.triangle);
        let reference = if self.swamp {
            Vec3::new(FIXED_TARGET.x, player.y, FIXED_TARGET.y)
        } else {
            *player
        };
        let edge = match top.edges & 7 {
            0 => {
                let Some(edge) = self.first_edge(terrain, &top.triangle, &reference, yaw) else {
                    self.status = SearchStatus::Exhausted;
                    return;
                };
                edge
            }
            7 => {
                self.stack.pop();
                if self.stack.is_empty() {
                    self.status = SearchStatus::Exhausted;
                }
                return;
            }
            tried @ (1 | 2 | 4) => {
                // The farther of the two untried edges goes first; a tie takes the second.
                let first = next_edge(tried);
                let second = next_edge(first);
                let (Some(near), Some(far)) = (
                    edge_distance(terrain, &top.triangle, first, &reference),
                    edge_distance(terrain, &top.triangle, second, &reference),
                ) else {
                    self.status = SearchStatus::Exhausted;
                    return;
                };
                if far >= near {
                    second
                } else {
                    first
                }
            }
            tried => 7 & !tried,
        };
        if let Some(entry) = self.stack.last_mut() {
            entry.edges |= edge;
        }
        self.cross(terrain, &top.triangle, edge, drawn);
    }

    /// Chooses the edge whose midpoint direction from the centroid is closest to the reference direction.
    fn first_edge(
        &self,
        terrain: &WorldTerrain,
        triangle: &Triangle,
        reference: &Vec3,
        yaw: f32,
    ) -> Option<u8> {
        let centroid = centroid(terrain, triangle)?;
        let target = if self.swamp {
            native_heading(centroid, Vec2::new(reference.x, reference.z))
        } else {
            i32::from(angle::to_native(yaw))
        };
        let mut best: Option<(i32, u8)> = None;
        for edge in [1, 2, 4] {
            let midpoint = edge_midpoint(terrain, triangle, edge)?;
            let mut turn = (native_heading(centroid, midpoint) - target) & 0xfff;
            if turn > 0x7ff {
                turn = 0x1000 - turn;
            }
            if best.is_none_or(|(smallest, _)| turn < smallest) {
                best = Some((turn, edge));
            }
        }
        best.map(|(_, edge)| edge)
    }

    /// Crosses an edge of `triangle` and pushes the neighbouring triangle when it is usable.
    fn cross(
        &mut self,
        terrain: &WorldTerrain,
        triangle: &Triangle,
        edge: u8,
        drawn: Option<&DrawnTerrain>,
    ) {
        let (_, mesh) = terrain.mesh(triangle.mesh);
        let Some(face) = mesh.faces.get(triangle.face) else {
            self.status = SearchStatus::Exhausted;
            return;
        };
        let (a, b) = edge_vertices(face.vertices, edge);
        let neighbour = mesh.faces.iter().enumerate().find_map(|(index, other)| {
            (index != triangle.face)
                .then(|| shared_edge(other.vertices, a, b))
                .flatten()
                .map(|entered| (index, entered))
        });
        if let Some((index, entered)) = neighbour {
            let next = Triangle {
                mesh: triangle.mesh,
                face: index,
            };
            if !self.visited.contains(&next) && usable(terrain, &next) {
                self.visited.insert(next);
                if self.stack.len() < MAX_ROUTE {
                    self.stack.push(Entry {
                        triangle: next,
                        edges: entered,
                    });
                } else {
                    self.status = SearchStatus::Found;
                }
            }
            return;
        }
        if self.stack.len() >= MAX_ROUTE {
            self.status = SearchStatus::Found;
            return;
        }
        let (Some(start), Some(end)) = (
            mesh.positions.get(usize::from(a)),
            mesh.positions.get(usize::from(b)),
        ) else {
            self.status = SearchStatus::Exhausted;
            return;
        };
        let middle = (*start + *end) / 2.0;
        // Sides follow the boundary that both edge vertices lie on.
        let (side, step, probe) = if start.x < BOUNDARY_INSET && end.x < BOUNDARY_INSET {
            (Side::West, IVec2::NEG_X, Vec2::new(FAR_PROBE, middle.z))
        } else if start.z < BOUNDARY_INSET && end.z < BOUNDARY_INSET {
            (Side::North, IVec2::NEG_Y, Vec2::new(middle.x, FAR_PROBE))
        } else if start.x < FAR_BOUNDARY || end.x < FAR_BOUNDARY {
            if start.z < FAR_BOUNDARY || end.z < FAR_BOUNDARY {
                return;
            }
            (Side::South, IVec2::Y, Vec2::new(middle.x, BOUNDARY_INSET))
        } else {
            (Side::East, IVec2::X, Vec2::new(BOUNDARY_INSET, middle.z))
        };
        let next_mesh = IVec2::new(
            (triangle.mesh.x + step.x).rem_euclid(coordinates::MESH_COLUMNS),
            (triangle.mesh.y + step.y).rem_euclid(coordinates::MESH_ROWS),
        );
        if !drawn.is_some_and(|drawn| drawn.scene.draws(next_mesh)) {
            self.crossing = Crossing::Unresolved;
            return;
        }
        let origin = (next_mesh * coordinates::MESH_EXTENT).as_vec2();
        let position = Vec3::new(origin.x + probe.x, middle.y, origin.y + probe.y);
        let entered = terrain.sample(&position, middle.y).and_then(|hit| {
            let next = Triangle {
                mesh: hit.mesh,
                face: hit.triangle,
            };
            if self.visited.contains(&next) || !usable(terrain, &next) {
                return None;
            }
            let (_, other) = terrain.mesh(next.mesh);
            let face = other.faces.get(next.face)?;
            boundary_edge(&other.positions, face.vertices, &side).map(|edges| (next, edges))
        });
        match entered {
            // A triangle entered across a mesh boundary is not marked visited.
            Some((next, edges)) => self.stack.push(Entry {
                triangle: next,
                edges,
            }),
            None => self.crossing = Crossing::Failed,
        }
    }

    /// Starts the release run once chocobo state 3 is set and the search found a path.
    pub fn start(&mut self, terrain: &WorldTerrain, chocobo: &EntityRef) -> Option<Vec2> {
        if self.status != SearchStatus::Found || self.follower.is_some() {
            return None;
        }
        let start = centroid(terrain, &self.stack.first()?.triangle)?;
        self.follower = Some(Follower {
            identity: *chocobo,
            index: 0,
            target: start,
            heading: 0.0,
            previous: FAR_DISTANCE,
            refresh: true,
            started: false,
        });
        Some(start)
    }

    /// Moves the released chocobo one tick and returns it when the run ends.
    ///
    /// Each target triangle is averaged with the following one while both lie
    /// inside the path. The chocobo turns once per target and moves
    /// [`FOLLOWER_STEP`] units along that heading; it takes the next target once
    /// its Manhattan distance to the current one starts to grow.
    pub fn advance(
        &mut self,
        terrain: &WorldTerrain,
        position: &mut Vec3,
        heading: &mut f32,
    ) -> Option<EntityRef> {
        let follower = self.follower.as_mut()?;
        if !follower.started {
            follower.started = true;
            return None;
        }
        let last = self.stack.len().saturating_sub(1);
        if follower.refresh {
            follower.refresh = false;
            follower.index += 1;
            // A one-triangle path has no next target; the run ends at once.
            let Some(target) = self
                .stack
                .get(follower.index)
                .and_then(|entry| centroid(terrain, &entry.triangle))
            else {
                return self.finish();
            };
            follower.target = target;
            if follower.index > 0 && follower.index < last {
                if let Some(next) = self
                    .stack
                    .get(follower.index + 1)
                    .and_then(|entry| centroid(terrain, &entry.triangle))
                {
                    follower.target = ((target + next) / 2.0).floor();
                }
            }
            follower.heading = angle::from_native(f32::from(native_heading(
                Vec2::new(position.x, position.z),
                follower.target,
            ) as u16));
            follower.previous = FAR_DISTANCE;
        }
        *heading = follower.heading;
        let before = Vec2::new(position.x, position.z);
        *position = coordinates::canonical(&Vec3::new(
            position.x + follower.heading.sin() * FOLLOWER_STEP,
            position.y,
            position.z + follower.heading.cos() * FOLLOWER_STEP,
        ));
        let distance = (before - follower.target).abs().element_sum();
        if follower.previous < distance {
            if follower.index < last {
                follower.refresh = true;
            } else {
                return self.finish();
            }
        }
        follower.previous = distance;
        if self.swamp && (before - FIXED_TARGET).abs().element_sum() < SWAMP_ARRIVAL {
            return self.finish();
        }
        None
    }

    /// Ends the run and returns the chocobo for release.
    fn finish(&mut self) -> Option<EntityRef> {
        self.status = SearchStatus::Idle;
        self.follower.take().map(|follower| follower.identity)
    }

    /// Reports the actor that the release run currently moves.
    pub fn runner(&self) -> Option<&EntityRef> {
        self.follower.as_ref().map(|follower| &follower.identity)
    }
}

/// Names the mesh boundary that a crossing leaves through.
enum Side {
    /// Local X below [`BOUNDARY_INSET`]; the next mesh has a smaller X index.
    West,
    /// Local Z below [`BOUNDARY_INSET`]; the next mesh has a smaller Z index.
    North,
    /// Local X at or above [`FAR_BOUNDARY`]; the next mesh has a larger X index.
    East,
    /// Local Z at or above [`FAR_BOUNDARY`]; the next mesh has a larger Z index.
    South,
}

/// Returns the edge bit that follows `edge` in the order 1, 2, 4.
fn next_edge(edge: u8) -> u8 {
    match edge {
        1 => 2,
        2 => 4,
        _ => 1,
    }
}

/// Returns the vertex indices of an edge bit.
fn edge_vertices(vertices: [u8; 3], edge: u8) -> (u8, u8) {
    let [v0, v1, v2] = vertices;
    match edge {
        1 => (v0, v1),
        2 => (v1, v2),
        _ => (v2, v0),
    }
}

/// Returns the edge bit of `vertices` that joins `a` and `b`.
fn shared_edge(vertices: [u8; 3], a: u8, b: u8) -> Option<u8> {
    [1, 2, 4].into_iter().find(|edge| {
        let (start, end) = edge_vertices(vertices, *edge);
        (start == a && end == b) || (start == b && end == a)
    })
}

/// Returns the edge bit of a triangle entered across `side`, whose vertices both lie on that boundary.
fn boundary_edge(positions: &[Vec3], vertices: [u8; 3], side: &Side) -> Option<u8> {
    let on = |index: u8| {
        positions
            .get(usize::from(index))
            .is_some_and(|point| match side {
                Side::West => point.x >= FAR_BOUNDARY,
                Side::North => point.z >= FAR_BOUNDARY,
                Side::East => point.x < BOUNDARY_INSET,
                Side::South => point.z < BOUNDARY_INSET,
            })
    };
    [1, 2, 4].into_iter().find(|edge| {
        let (start, end) = edge_vertices(vertices, *edge);
        on(start) && on(end)
    })
}

/// Reports whether a triangle is chocobo terrain outside mesh event 4.
fn usable(terrain: &WorldTerrain, triangle: &Triangle) -> bool {
    let (_, mesh) = terrain.mesh(triangle.mesh);
    mesh.faces.get(triangle.face).is_some_and(|face| {
        face.attributes.special != TriangleSpecial::MeshEvent4
            && TerrainAccess::Chocobo.allows(&face.attributes.terrain)
    })
}

/// Returns the world X/Z centroid of a triangle.
fn centroid(terrain: &WorldTerrain, triangle: &Triangle) -> Option<Vec2> {
    let (_, mesh) = terrain.mesh(triangle.mesh);
    let face = mesh.faces.get(triangle.face)?;
    let mut sum = Vec2::ZERO;
    for index in face.vertices {
        let point = mesh.positions.get(usize::from(index))?;
        sum += Vec2::new(point.x, point.z);
    }
    Some((triangle.mesh * coordinates::MESH_EXTENT).as_vec2() + (sum / 3.0).trunc())
}

/// Returns the world X/Z midpoint of a triangle edge.
fn edge_midpoint(terrain: &WorldTerrain, triangle: &Triangle, edge: u8) -> Option<Vec2> {
    let (_, mesh) = terrain.mesh(triangle.mesh);
    let face = mesh.faces.get(triangle.face)?;
    let (a, b) = edge_vertices(face.vertices, edge);
    let (start, end) = (
        mesh.positions.get(usize::from(a))?,
        mesh.positions.get(usize::from(b))?,
    );
    let middle = ((Vec2::new(start.x, start.z) + Vec2::new(end.x, end.z)) / 2.0).floor();
    Some((triangle.mesh * coordinates::MESH_EXTENT).as_vec2() + middle)
}

/// Returns the Manhattan distance in world units from `reference` to an edge midpoint.
fn edge_distance(
    terrain: &WorldTerrain,
    triangle: &Triangle,
    edge: u8,
    reference: &Vec3,
) -> Option<f32> {
    let midpoint = edge_midpoint(terrain, triangle, edge)?;
    Some((reference.x - midpoint.x).abs() + (reference.z - midpoint.y).abs())
}

/// Returns the native heading in `0..0x1000` from one world X/Z point toward another.
fn native_heading(from: Vec2, to: Vec2) -> i32 {
    let delta = to - from;
    i32::from(angle::to_native(delta.x.atan2(delta.y)))
}
