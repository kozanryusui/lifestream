//! Samples the entrance triggers finer than the grid.
//!
//! A trigger fires when the footprint centre of an accepted rider stands on
//! a trigger triangle. Some triggers are thin strips beside a cliff, where
//! the window of accepted centres is narrower than the 64-unit grid. The
//! triggers are therefore sampled every 16 units with the probes of the
//! world map footprint. A sample joins the component of the nearest grid
//! node of the mode within 128 units. Trigger triangles themselves stay out
//! of the floods, because their event or the position reset stops the rider
//! there.

use super::flood::{Labels, Mode};
use super::grid::{footprint, Grid, Node, STEP};
use super::input::{Trigger, WorldInput};
use super::surface::{FaceRef, Surface, MESH, MESH_COLUMNS};

use anyhow::{Context, Result};
use std::collections::BTreeSet;

/// Sample step on a trigger in world units.
const FINE: i32 = 16;
/// Largest distance in grid points between a sample and its grid node.
const ATTACH: i32 = 2;

/// Holds a sampled position on a trigger.
pub struct TriggerPoint {
    /// World X in world units.
    x: i32,
    /// World Z in world units.
    z: i32,
    /// Footprint at the position.
    node: Node,
}

/// Returns the trigger samples of every entrance, in input order.
pub fn points(input: &WorldInput, surface: &Surface) -> Result<Vec<Vec<TriggerPoint>>> {
    let mut all = Vec::with_capacity(input.entrances.len());
    for entrance in &input.entrances {
        let mut samples = Vec::new();
        match &entrance.trigger {
            Trigger::Mesh { mesh, event } => {
                let id = (mesh[1] * MESH_COLUMNS + mesh[0]) as u16;
                let faces = surface
                    .meshes
                    .get(usize::from(id))
                    .context("entrance mesh outside the world")?;
                let (origin_x, origin_z) = (mesh[0] * MESH, mesh[1] * MESH);
                for (triangle, face) in faces.faces.iter().enumerate() {
                    if face.special.event_index() != Some(*event) {
                        continue;
                    }
                    let (low, high) = face.bounds();
                    let range = |low: f64, high: f64| {
                        (low as i32).div_euclid(FINE)..=(high as i32).div_euclid(FINE)
                    };
                    for cell_z in range(low[1], high[1]) {
                        for cell_x in range(low[0], high[0]) {
                            let (local_x, local_z) = (cell_x * FINE, cell_z * FINE);
                            let Some(height) = face.height(f64::from(local_x), f64::from(local_z))
                            else {
                                continue;
                            };
                            let (x, z) = (origin_x + local_x, origin_z + local_z);
                            // The floor query decides which face the centre stands on.
                            let selected = surface.sample(x, z, height).map(|hit| hit.face);
                            let reference = FaceRef {
                                mesh: id,
                                triangle: triangle as u16,
                            };
                            if selected == Some(reference) {
                                samples.push(TriggerPoint {
                                    x,
                                    z,
                                    node: footprint(surface, reference, x, z, height),
                                });
                            }
                        }
                    }
                }
            }
            Trigger::Contact { contact, distance } => {
                let (x0, z0) = contact.world();
                let cells = distance / FINE;
                for dz in -cells..=cells {
                    for dx in -cells..=cells {
                        if (dx * dx + dz * dz) * FINE * FINE > distance * distance {
                            continue;
                        }
                        let (x, z) = (x0 + dx * FINE, z0 + dz * FINE);
                        if let Some(hit) = surface.sample(x, z, 0.0) {
                            samples.push(TriggerPoint {
                                x,
                                z,
                                node: footprint(surface, hit.face, x, z, hit.height),
                            });
                        }
                    }
                }
            }
        }
        all.push(samples);
    }
    Ok(all)
}

/// Returns the components of a mode whose riders stand on the samples.
pub fn components(
    grid: &Grid,
    labels: &Labels,
    mode: Mode,
    samples: &[TriggerPoint],
) -> BTreeSet<u32> {
    let mut found = BTreeSet::new();
    for sample in samples {
        if !mode.accepts(&sample.node) {
            continue;
        }
        let (gx, gz) = (sample.x.div_euclid(STEP), sample.z.div_euclid(STEP));
        let mut best: Option<(i32, u32)> = None;
        for oz in -ATTACH..=ATTACH + 1 {
            for ox in -ATTACH..=ATTACH + 1 {
                let point = Grid::point(gx + ox, gz + oz);
                let Some(label) = grid
                    .layer(point, sample.node.height)
                    .and_then(|node| labels.of(node))
                else {
                    continue;
                };
                let (dx, dz) = ((gx + ox) * STEP - sample.x, (gz + oz) * STEP - sample.z);
                let distance = dx * dx + dz * dz;
                if best.is_none_or(|(prior, _)| distance < prior) {
                    best = Some((distance, label));
                }
            }
        }
        found.extend(best.map(|(_, label)| label));
    }
    found
}
