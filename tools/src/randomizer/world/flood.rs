//! Floods the grid per travel mode and finds where riders leave a vehicle.
//!
//! [`label`] joins the grid nodes that a travel mode connects into
//! components. A node connects to the floor closest to its height at each
//! neighbouring point, including diagonal neighbours, when the mode accepts
//! both footprints. Riders without a vehicle (on foot and on chocobos)
//! leave a bridge deck only onto a footprint of bridge and bridgehead
//! terrain, as the world map movement does after a bridge step.
//!
//! [`landings`] and [`touches`] find the land regions where a rider leaves a
//! vehicle or a chocobo ([`Exit`]). The rider lands 300 units beside a land
//! vehicle or chocobo and 800 units ahead of the Tiny Bronco and the
//! submarine. The heading is free, so the search tries 16 headings with the
//! landing point rounded to the grid.

use super::grid::{Grid, Node, GRID_X, GRID_Z, MISSING, STEP};
use super::surface::{FaceRef, Surface};

use lifestream_formats::world::terrain::attributes::TerrainType;
use lifestream_formats::world::terrain::permission::{
    BLACK_CHOCOBO, BLUE_CHOCOBO, BRIDGE_RECOVERY, BUGGY, BUGGY_DISMOUNT, CHOCOBO, CHOCOBO_DISMOUNT,
    GOLD_CHOCOBO, GREEN_CHOCOBO, HIGHWIND, LARGE_VEHICLE_EXIT, ON_FOOT, SUBMARINE,
    SUBMARINE_DISMOUNT, TINY_BRONCO, TINY_BRONCO_EXIT,
};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::f64::consts::TAU;

/// Component label of a node that the mode does not accept.
const NONE: u32 = u32::MAX;
/// Highest height difference in world units between a land vehicle and the
/// rider landing point and its probes.
const RIDER_STEP: f32 = 200.0;

/// Names the travel modes that the flood covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Party leader on foot, models 0 to 2.
    Foot,
    /// Wild or yellow ridden chocobo, models 4 and 19.
    Chocobo,
    /// Green ridden chocobo.
    Green,
    /// Blue ridden chocobo.
    Blue,
    /// Black ridden chocobo.
    Black,
    /// Gold ridden chocobo.
    Gold,
    /// Buggy, model 6.
    Buggy,
    /// Tiny Bronco, model 5.
    TinyBronco,
    /// Submarine on the surface, model 13.
    Submarine,
}

impl Mode {
    /// Lists every mode.
    pub const ALL: [Mode; 9] = [
        Self::Foot,
        Self::Chocobo,
        Self::Green,
        Self::Blue,
        Self::Black,
        Self::Gold,
        Self::Buggy,
        Self::TinyBronco,
        Self::Submarine,
    ];

    /// Returns the terrain bits that the mode travels on.
    pub fn allowed(&self) -> u32 {
        mask(match self {
            Self::Foot => ON_FOOT,
            Self::Chocobo => CHOCOBO,
            Self::Green => GREEN_CHOCOBO,
            Self::Blue => BLUE_CHOCOBO,
            Self::Black => BLACK_CHOCOBO,
            Self::Gold => GOLD_CHOCOBO,
            Self::Buggy => BUGGY,
            Self::TinyBronco => TINY_BRONCO,
            Self::Submarine => SUBMARINE,
        })
    }

    /// Returns the footprint bits of a node at the probe radius of the mode.
    fn footprint(&self, node: &Node) -> u32 {
        match self {
            Self::TinyBronco => node.far,
            _ => node.near,
        }
    }

    /// Reports whether the footprint of a node lies on terrain of the mode.
    pub fn accepts(&self, node: &Node) -> bool {
        let bits = self.footprint(node);
        bits & !self.allowed() == 0 && bits & MISSING == 0
    }

    /// Reports whether the mode follows the bridge rule of riders without a vehicle.
    fn keeps_bridges(&self) -> bool {
        !matches!(self, Self::Buggy | Self::TinyBronco | Self::Submarine)
    }
}

/// Returns the terrain bits of a permission set.
pub fn mask(set: &[TerrainType]) -> u32 {
    set.iter()
        .fold(0, |bits, terrain| bits | 1 << (*terrain as u32))
}

/// Reports whether a node lies on terrain of a bit set.
pub fn centre_in(surface: &Surface, node: &Node, bits: u32) -> bool {
    surface
        .face(node.face)
        .is_some_and(|face| bits & 1 << (face.terrain as u32) != 0)
}

/// Holds the component labels of a travel mode.
pub struct Labels {
    /// Component per node, dense from 0 in node order; [`NONE`] where the mode
    /// does not stand.
    pub label: Vec<u32>,
    /// Number of components.
    pub count: u32,
}

impl Labels {
    /// Returns the component of a node.
    pub fn of(&self, node: usize) -> Option<u32> {
        self.label.get(node).copied().filter(|label| *label != NONE)
    }
}

/// Floods the grid with a travel mode.
///
/// Nodes whose centre face is in `blocked` stay outside every component.
pub fn label(grid: &Grid, surface: &Surface, mode: Mode, blocked: &HashSet<FaceRef>) -> Labels {
    let recovery = mask(BRIDGE_RECOVERY);
    let bridges = mask(&[TerrainType::CorelBridge, TerrainType::WutaiBridge]);
    let valid: Vec<bool> = grid
        .nodes
        .iter()
        .map(|node| mode.accepts(node) && !blocked.contains(&node.face))
        .collect();
    let on_bridge: Vec<bool> = grid
        .nodes
        .iter()
        .map(|node| mode.keeps_bridges() && centre_in(surface, node, bridges))
        .collect();
    // Node ids come from the grid layers, so they index `valid`, `on_bridge`
    // and the nodes.
    let step_ok = |from: usize, to: usize| !on_bridge[from] || grid.nodes[to].near & !recovery == 0;
    let mut parent: Vec<u32> = (0..grid.nodes.len() as u32).collect();
    let points = (GRID_X * GRID_Z) as usize;
    for point in 0..points {
        let (gx, gz) = Grid::coordinate(point);
        for node in grid.layers(point) {
            if !valid[node] {
                continue;
            }
            let height = grid.nodes[node].height;
            for (dx, dz) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                let next_point = Grid::point(gx + dx, gz + dz);
                let Some(next) = grid.layer(next_point, height) else {
                    continue;
                };
                if !valid[next] {
                    continue;
                }
                if !step_ok(node, next) || !step_ok(next, node) {
                    continue;
                }
                union(&mut parent, node as u32, next as u32);
            }
        }
    }
    let mut label = vec![NONE; grid.nodes.len()];
    let mut dense = vec![NONE; grid.nodes.len()];
    let mut count = 0;
    for (node, valid) in valid.iter().enumerate() {
        if !valid {
            continue;
        }
        let root = find(&mut parent, node as u32) as usize;
        if let Some(slot) = dense.get_mut(root) {
            if *slot == NONE {
                *slot = count;
                count += 1;
            }
            if let Some(entry) = label.get_mut(node) {
                *entry = *slot;
            }
        }
    }
    Labels { label, count }
}

/// Returns the root of a node and halves the path on the way.
pub fn find(parent: &mut [u32], mut node: u32) -> u32 {
    // Parent entries are node ids, so they index the table.
    while parent[node as usize] != node {
        let grand = parent[parent[node as usize] as usize];
        parent[node as usize] = grand;
        node = grand;
    }
    node
}

/// Joins the components of two nodes under the smaller root.
pub fn union(parent: &mut [u32], a: u32, b: u32) {
    let a = find(parent, a);
    let b = find(parent, b);
    parent[a.max(b) as usize] = a.min(b);
}

/// Names how a rider leaves a vehicle, a chocobo or the Highwind.
#[derive(Clone, Copy)]
pub enum Exit {
    /// A chocobo stops on chocobo dismount terrain; the rider lands on
    /// chocobo terrain beside it.
    Chocobo,
    /// The Buggy stops on Buggy dismount terrain; the rider lands on large
    /// vehicle exit terrain beside it.
    Buggy,
    /// The Highwind lands on a grass footprint; the rider lands on large
    /// vehicle exit terrain beside it.
    Highwind,
    /// The Highwind lands on a grass footprint; a carried chocobo lands on
    /// large vehicle exit terrain beside it, with the yellow chocobo footprint.
    HighwindChocobo,
    /// The Tiny Bronco stops on its travel terrain; the rider lands on
    /// riverside or beach terrain ahead of it, without height or event checks.
    TinyBronco,
    /// The submarine stops on a sub pen; the rider lands on foot terrain
    /// ahead of it, without height or event checks.
    Submarine,
}

impl Exit {
    /// Returns the terrain bits on which the vehicle may stop.
    fn gate(&self) -> u32 {
        match self {
            Self::Chocobo => mask(CHOCOBO_DISMOUNT),
            Self::Buggy => mask(BUGGY_DISMOUNT),
            Self::Highwind | Self::HighwindChocobo => mask(HIGHWIND),
            Self::TinyBronco => mask(TINY_BRONCO),
            Self::Submarine => mask(SUBMARINE_DISMOUNT),
        }
    }

    /// Returns the terrain bits that the landing point centre needs.
    fn landing(&self) -> u32 {
        match self {
            Self::Chocobo => mask(CHOCOBO),
            Self::Buggy | Self::Highwind | Self::HighwindChocobo => mask(LARGE_VEHICLE_EXIT),
            Self::TinyBronco => mask(TINY_BRONCO_EXIT),
            Self::Submarine => mask(ON_FOOT),
        }
    }

    /// Returns the landing distance in world units.
    fn distance(&self) -> f64 {
        match self {
            Self::TinyBronco | Self::Submarine => 800.0,
            _ => 300.0,
        }
    }
}

/// Finds the rider landing nodes of a stopping node.
///
/// `stands` tells whether the rider footprint fits a landing node: the foot
/// footprint for a party leader, the yellow chocobo footprint for a carried
/// chocobo. The Highwind needs a full grass footprint at the stopping node.
pub fn landings(
    grid: &Grid,
    surface: &Surface,
    exit: Exit,
    (node, gx, gz): (usize, i32, i32),
    stands: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let Some(vehicle) = grid.nodes.get(node) else {
        return Vec::new();
    };
    if !centre_in(surface, vehicle, exit.gate()) {
        return Vec::new();
    }
    if matches!(exit, Exit::Highwind | Exit::HighwindChocobo) && vehicle.near & !mask(HIGHWIND) != 0
    {
        return Vec::new();
    }
    let step = f64::from(STEP);
    let mut found = Vec::new();
    for heading in 0..16 {
        let angle = TAU * f64::from(heading) / 16.0;
        let dx = (exit.distance() * angle.sin() / step).round() as i32;
        let dz = (exit.distance() * angle.cos() / step).round() as i32;
        let Some(candidate) = grid.layer(Grid::point(gx + dx, gz + dz), vehicle.height) else {
            continue;
        };
        let Some(landing) = grid.nodes.get(candidate) else {
            continue;
        };
        if !stands(candidate) || !centre_in(surface, landing, exit.landing()) {
            continue;
        }
        let land = !matches!(exit, Exit::TinyBronco | Exit::Submarine);
        if land
            && (landing.event4
                || (landing.height - vehicle.height).abs() >= RIDER_STEP
                || vehicle.height - f32::from(landing.low) >= RIDER_STEP
                || f32::from(landing.high) - vehicle.height >= RIDER_STEP)
        {
            continue;
        }
        found.push(candidate);
    }
    found
}

/// Maps land regions to an example stopping node and landing node.
pub type Touches = BTreeMap<u32, (usize, usize)>;

/// Collects, per component of a mode, the land regions where riders leave it.
///
/// Each land region maps to the first stopping node and landing node found,
/// as an example for the report.
pub fn touches(
    grid: &Grid,
    surface: &Surface,
    labels: &Labels,
    exit: Exit,
    land: &Labels,
) -> Vec<Touches> {
    let mut touched = vec![Touches::new(); labels.count as usize];
    for (node, gx, gz) in grid.each() {
        let Some(component) = labels.of(node) else {
            continue;
        };
        for landing in landings(grid, surface, exit, (node, gx, gz), |candidate| {
            land.of(candidate).is_some()
        }) {
            if let (Some(region), Some(set)) =
                (land.of(landing), touched.get_mut(component as usize))
            {
                set.entry(region).or_insert((node, landing));
            }
        }
    }
    touched
}
