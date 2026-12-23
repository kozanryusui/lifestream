//! Finds the vehicle and chocobo networks and the land regions that they connect.
//!
//! | Network | Source | Rule into it | Reaches |
//! | --- | --- | --- | --- |
//! | Buggy, Tiny Bronco | every land region where a rider boards or leaves the component of the placement | `event.<vehicle>_ready` | the same land regions and the entrances that the vehicle enters |
//! | Highwind | every land region beside a full grass landing footprint | `event.highwind_ready` | the same land regions |
//! | Submarine | every land region beside a sub pen of the surface components that the placement reaches, also by diving and surfacing | `event.submarine_ready` | the same land regions |
//! | Stable chocobo ride (yellow or bred colour) | the Chocobo Farm stables | the colour rule | the land regions where the rider leaves the colour component of the farm exit |
//! | Highwind with a chocobo | the Highwind | the colour rule | the land regions where the rider leaves the colour components beside the Highwind landings |
//! | Wild chocobo | the land regions with chocobo triangles of a yellow component | the lure rule | the land regions where the rider leaves that component |
//!
//! A wild chocobo network takes the key and name of the first of its source
//! land regions in key order.
//!
//! The vehicles stay where the player leaves them, so a vehicle network runs
//! both ways. A chocobo runs off after the dismount, so a chocobo network
//! runs one way. The `<vehicle>_ready` event needs the vehicle and the land
//! region of its placement, which depends on the start location.

use super::encounters::{self, Coverage};
use super::flood::{self, landings, touches, Exit, Labels, Mode, Touches};
use super::grid::{Grid, GRID_X, GRID_Z, STEP};
use super::input::{
    position_node, Position, Rider, Trigger, VehicleInput, VehicleKind, WorldInput,
};
use super::surface::{FaceRef, Surface, MESH_COLUMNS};
use super::trigger::{self, TriggerPoint};

use anyhow::{anyhow, ensure, Context as _, Result};
use lifestream_formats::world::terrain::attributes::{TerrainType, TriangleSpecial};
use lifestream_formats::world::terrain::permission::CHOCOBO;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::thread;

/// Holds the underwater map and its grid.
pub struct Underwater {
    /// Underwater meshes repeated over the canonical meshes.
    pub surface: Surface,
    /// Sampled underwater map.
    pub grid: Grid,
}

/// Holds the foot flood, the blocked faces and the trigger samples.
pub struct Floods<'a> {
    /// Sampled surface.
    pub grid: &'a Grid,
    /// Surface of the stage.
    pub surface: &'a Surface,
    /// Underwater map of the submarine.
    underwater: &'a Underwater,
    /// Land regions: the components of the foot flood.
    pub foot: Labels,
    /// Faces that each mode cannot enter.
    blocked: HashMap<Mode, HashSet<FaceRef>>,
    /// Blocked faces of a mode without an entry.
    none: HashSet<FaceRef>,
    /// Trigger samples per entrance, in input order.
    pub triggers: Vec<Vec<TriggerPoint>>,
}

impl<'a> Floods<'a> {
    /// Floods the surface on foot and samples the triggers.
    pub fn new(
        input: &WorldInput,
        surface: &'a Surface,
        grid: &'a Grid,
        underwater: &'a Underwater,
    ) -> Result<Self> {
        let blocked = blocked_faces(input, surface);
        let none = HashSet::new();
        let foot = flood::label(
            grid,
            surface,
            Mode::Foot,
            blocked.get(&Mode::Foot).unwrap_or(&none),
        );
        Ok(Self {
            grid,
            surface,
            underwater,
            foot,
            blocked,
            none,
            triggers: trigger::points(input, surface)?,
        })
    }

    /// Floods the surface with a mode.
    pub fn label(&self, mode: Mode) -> Labels {
        let blocked = self.blocked.get(&mode).unwrap_or(&self.none);
        flood::label(self.grid, self.surface, mode, blocked)
    }

    /// Returns the land regions of the trigger of an entrance on foot.
    pub fn foot_triggers(&self, entrance: usize) -> BTreeSet<u32> {
        self.triggers
            .get(entrance)
            .map_or_else(BTreeSet::new, |samples| {
                trigger::components(self.grid, &self.foot, Mode::Foot, samples)
            })
    }

    /// Returns the entrances whose trigger a component reaches with an accepted rider.
    fn entrances(
        &self,
        input: &WorldInput,
        labels: &Labels,
        mode: Mode,
        component: u32,
        accepts: impl Fn(Rider) -> bool,
    ) -> BTreeSet<usize> {
        input
            .entrances
            .iter()
            .zip(&self.triggers)
            .enumerate()
            .filter(|(_, (entrance, samples))| {
                entrance.riders.iter().any(|rider| accepts(*rider))
                    && trigger::components(self.grid, labels, mode, samples).contains(&component)
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Returns the land region of the foot node nearest to a node, within 800 units.
    pub fn nearest_land(&self, node: usize) -> Option<u32> {
        nearest(self.grid, &self.foot, node, 800)
    }

    /// Returns the surface submarine components that the submarine reaches
    /// from a component by diving and surfacing, and the number of grid
    /// points where it changes between the maps.
    ///
    /// The submarine dives on surface sea when the underwater footprint
    /// accepts it below, and surfaces on underwater sea when the surface
    /// footprint accepts it above. A grid point joins a surface and an
    /// underwater component only when both centres are sea and both
    /// footprints accept the submarine, so the submarine can change maps
    /// there in both directions.
    fn dives(&self, surface: &Labels, start: u32) -> (BTreeSet<u32>, usize) {
        let Underwater {
            surface: below,
            grid: below_grid,
        } = self.underwater;
        let under = flood::label(below_grid, below, Mode::Submarine, &self.none);
        let sea = flood::mask(&[TerrainType::Sea]);
        // Surface components come first, underwater components follow.
        let mut parent: Vec<u32> = (0..surface.count + under.count).collect();
        let mut changes = 0;
        for point in 0..(GRID_X * GRID_Z) as usize {
            let above: Vec<u32> = self
                .grid
                .layers(point)
                .filter(|node| {
                    self.grid
                        .nodes
                        .get(*node)
                        .is_some_and(|data| flood::centre_in(self.surface, data, sea))
                })
                .filter_map(|node| surface.of(node))
                .collect();
            if above.is_empty() {
                continue;
            }
            for node in below_grid.layers(point) {
                let Some(component) = under.of(node) else {
                    continue;
                };
                if !below_grid
                    .nodes
                    .get(node)
                    .is_some_and(|data| flood::centre_in(below, data, sea))
                {
                    continue;
                }
                changes += 1;
                for label in &above {
                    flood::union(&mut parent, *label, surface.count + component);
                }
            }
        }
        let root = flood::find(&mut parent, start);
        let joined = (0..surface.count)
            .filter(|label| flood::find(&mut parent, *label) == root)
            .collect();
        (joined, changes)
    }
}

/// Describes a network region.
pub struct Network {
    /// Region key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Land regions with an exit into the network.
    pub sources: BTreeSet<u32>,
    /// Rule of the exits from the sources.
    pub rule: Option<String>,
    /// Land regions that the network reaches, with an example stop and landing.
    pub reaches: Touches,
    /// Entrances whose trigger the network reaches, by entrance index.
    pub entrances: BTreeSet<usize>,
    /// Encounter areas of the triangles that the network travels on.
    pub coverage: Coverage,
    /// Whether random encounters happen in the travel mode of the network.
    pub random: bool,
}

/// Describes the start of a chocobo ride network.
pub struct Ride {
    /// Highwind network that carries the chocobo; `None` for the farm stables.
    pub highwind: Option<String>,
    /// Ride network key.
    pub to: String,
    /// Rule of the colour.
    pub requires: String,
}

/// Describes a vehicle event.
pub struct Ready {
    /// Event key, `<vehicle>_ready`.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Rule that gives the vehicle.
    pub requires: String,
    /// Start locations and land region of each placement; the first
    /// placement has no start locations and holds for the others.
    pub lands: Vec<(Vec<String>, u32)>,
}

/// Holds the networks of the world graph.
pub struct Networks {
    /// Networks in output order.
    pub list: Vec<Network>,
    /// Starts of the chocobo rides.
    pub rides: Vec<Ride>,
    /// Vehicle events.
    pub ready: Vec<Ready>,
    /// Findings for the console report.
    pub notes: Vec<String>,
}

/// Returns the land region where the party boards a vehicle at a further place.
///
/// Fails when the vehicle cannot stand there, when no land region lies
/// beside it, or when the place lies in another travel component than the
/// first position of the vehicle, because the network then reaches other
/// land regions.
fn boarding_land(
    vehicle: &VehicleInput,
    position: &Position,
    floods: &Floods,
    modes: &HashMap<Mode, ModeFlood>,
) -> Result<u32> {
    let grid = floods.grid;
    let node_of = |position: &Position| {
        position_node(grid, position).with_context(|| format!("{} has no floor", vehicle.name))
    };
    let node = node_of(position)?;
    let (exit, mode) = match vehicle.vehicle {
        VehicleKind::Highwind => (Exit::Highwind, None),
        VehicleKind::Buggy => (Exit::Buggy, Some(Mode::Buggy)),
        VehicleKind::TinyBronco => (Exit::TinyBronco, Some(Mode::TinyBronco)),
        VehicleKind::Submarine => (Exit::Submarine, Some(Mode::Submarine)),
    };
    if let Some(mode) = mode {
        let labels = &modes.get(&mode).context("no flood")?.labels;
        let component = labels.of(node);
        ensure!(
            component.is_some()
                && component == nearest(grid, labels, node_of(&vehicle.position)?, 256),
            "{} stands outside the component of its first position",
            vehicle.name
        );
    }
    let (gx, gz) = Grid::coordinate(grid.point_of(node));
    landings(grid, floods.surface, exit, (node, gx, gz), |node| {
        floods.foot.of(node).is_some()
    })
    .into_iter()
    .find_map(|landing| floods.foot.of(landing))
    .or_else(|| floods.nearest_land(node))
    .with_context(|| format!("{} has no land region beside it", vehicle.name))
}

/// Finds the networks of the inputs.
///
/// `lands` gives the key and display name per named land region.
pub fn build(
    input: &WorldInput,
    floods: &Floods,
    lands: &HashMap<u32, (String, String)>,
) -> Result<Networks> {
    let (grid, surface, foot) = (floods.grid, floods.surface, &floods.foot);
    // The yellow chocobo flood serves the wild chocobos.
    let modes = flood_modes(floods)?;
    let flood_of = |mode: Mode| {
        modes
            .get(&mode)
            .with_context(|| format!("no {mode:?} flood"))
    };
    let mut found = Networks {
        list: Vec::new(),
        rides: Vec::new(),
        ready: Vec::new(),
        notes: Vec::new(),
    };
    for vehicle in &input.vehicles {
        let node = position_node(grid, &vehicle.position)
            .with_context(|| format!("{} placement has no floor", vehicle.name))?;
        let (ready, reaches, entrances, coverage) = match vehicle.vehicle {
            VehicleKind::Highwind => {
                let mut reaches = Touches::new();
                for (stop, gx, gz) in grid.each() {
                    for landing in landings(grid, surface, Exit::Highwind, (stop, gx, gz), |node| {
                        foot.of(node).is_some()
                    }) {
                        if let Some(land) = foot.of(landing) {
                            reaches.entry(land).or_insert((stop, landing));
                        }
                    }
                }
                let ready = floods
                    .nearest_land(node)
                    .context("the Highwind placement has no land region")?;
                // The Highwind flies over the terrain and rolls no encounters.
                (ready, reaches, BTreeSet::new(), Coverage::default())
            }
            VehicleKind::Submarine => {
                let ModeFlood { labels, touched } = flood_of(Mode::Submarine)?;
                let component = nearest(grid, labels, node, 256).with_context(|| {
                    format!("{} placement is outside its travel terrain", vehicle.name)
                })?;
                let (joined, changes) = floods.dives(labels, component);
                found.notes.push(format!(
                    "{}: {} surface components joined underwater, {changes} diving points",
                    vehicle.name,
                    joined.len()
                ));
                let mut reaches = Touches::new();
                for (land, example) in joined
                    .iter()
                    .filter_map(|component| touched.get(*component as usize))
                    .flatten()
                {
                    reaches.entry(*land).or_insert(*example);
                }
                // The rider boards from the pen landing beside the placement.
                let (gx, gz) = Grid::coordinate(grid.point_of(node));
                let ready = landings(grid, surface, Exit::Submarine, (node, gx, gz), |node| {
                    foot.of(node).is_some()
                })
                .into_iter()
                .find_map(|landing| foot.of(landing))
                .with_context(|| format!("{} placement has no pen landing", vehicle.name))?;
                // The party boards by contact, so the report names the foot
                // node of that land region nearest to the placement.
                let (px, pz) = vehicle.position.world();
                let closest = grid
                    .each()
                    .filter(|(candidate, _, _)| foot.of(*candidate) == Some(ready))
                    .map(|(_, cx, cz)| (cx * STEP - px, cz * STEP - pz))
                    .filter(|(dx, dz)| dx.abs() < 2048 && dz.abs() < 2048)
                    .min_by_key(|(dx, dz)| dx.abs().max(dz.abs()));
                found.notes.push(format!(
                    "{}: nearest foot node of the boarding land region at offset {closest:?}",
                    vehicle.name
                ));
                // The submarine enters no surface entrance and rolls no encounters.
                (ready, reaches, BTreeSet::new(), Coverage::default())
            }
            VehicleKind::Buggy | VehicleKind::TinyBronco => {
                let (mode, exit) = match vehicle.vehicle {
                    VehicleKind::Buggy => (Mode::Buggy, Exit::Buggy),
                    _ => (Mode::TinyBronco, Exit::TinyBronco),
                };
                let ModeFlood { labels, touched } = flood_of(mode)?;
                // The vehicle moves from its placement to an accepted
                // footprint within a step; the placement itself is unchecked.
                let component = nearest(grid, labels, node, 256).with_context(|| {
                    format!("{} placement is outside its travel terrain", vehicle.name)
                })?;
                let reaches = touched.get(component as usize).cloned().unwrap_or_default();
                // The rider boards where the vehicle stands: the land region
                // beside the placement.
                let (gx, gz) = Grid::coordinate(grid.point_of(node));
                let ready = landings(grid, surface, exit, (node, gx, gz), |node| {
                    foot.of(node).is_some()
                })
                .into_iter()
                .find_map(|landing| foot.of(landing))
                .or_else(|| floods.nearest_land(node))
                .with_context(|| format!("{} placement has no land region", vehicle.name))?;
                let accepted = |rider: Rider| rider == Rider::Buggy && mode == Mode::Buggy;
                for entrance in input
                    .entrances
                    .iter()
                    .filter(|entrance| entrance.riders.iter().any(|rider| accepted(*rider)))
                {
                    if let Some(arrival) = &entrance.arrival {
                        let at = position_node(grid, arrival).and_then(|node| labels.of(node));
                        found.notes.push(format!(
                            "arrival {} lies in the {} component of the placement: {}",
                            entrance.destination,
                            vehicle.name,
                            at == Some(component)
                        ));
                    }
                }
                let entrances = floods.entrances(input, labels, mode, component, accepted);
                let coverage = encounters::by_component(grid, surface, labels)
                    .remove(&component)
                    .unwrap_or_default();
                (ready, reaches, entrances, coverage)
            }
        };
        found.notes.push(format!(
            "{}: reaches {} land regions",
            vehicle.name,
            reaches.len()
        ));
        let mut ready_lands = vec![(Vec::new(), ready)];
        for place in &vehicle.places {
            let land = boarding_land(vehicle, &place.position, floods, &modes)
                .with_context(|| format!("place for {}", place.starts.join(", ")))?;
            ready_lands.push((place.starts.clone(), land));
        }
        let key = format!("{}_ready", vehicle.vehicle.key());
        found.list.push(Network {
            key: format!("world_{}", vehicle.vehicle.key()),
            name: vehicle.name.clone(),
            sources: reaches.keys().copied().collect(),
            rule: Some(format!("event.{key}")),
            reaches,
            entrances,
            coverage,
            // The Buggy is the only vehicle with random encounters.
            random: vehicle.vehicle == VehicleKind::Buggy,
        });
        found.ready.push(Ready {
            key,
            name: format!("{} Ready", vehicle.name),
            requires: vehicle.requires.clone(),
            lands: ready_lands,
        });
    }

    // Highwind landings where a carried chocobo leaves the Highwind with the
    // yellow chocobo footprint.
    let chocobo_bits = flood::mask(CHOCOBO);
    let mut carried = Vec::new();
    for (stop, gx, gz) in grid.each() {
        carried.extend(landings(
            grid,
            surface,
            Exit::HighwindChocobo,
            (stop, gx, gz),
            |node| {
                grid.nodes
                    .get(node)
                    .is_some_and(|node| node.near & !chocobo_bits == 0)
            },
        ));
    }
    let highwind = input
        .vehicles
        .iter()
        .find(|vehicle| vehicle.vehicle == VehicleKind::Highwind)
        .map(|vehicle| format!("world_{}", vehicle.vehicle.key()));

    let farm = position_node(grid, &input.farm_exit).context("the farm exit has no floor")?;
    for chocobo in &input.chocobos {
        let ModeFlood { labels, touched } = flood_of(chocobo.mode)?;
        let gold = chocobo.mode == Mode::Gold;
        let accepts =
            |rider: Rider| rider == Rider::RiddenChocobo || (gold && rider == Rider::GoldChocobo);
        let Some(component) = nearest(grid, labels, farm, 256) else {
            found.notes.push(format!(
                "the farm exit is outside the {} terrain",
                chocobo.name
            ));
            continue;
        };
        let covered = encounters::by_component(grid, surface, labels);
        let key = format!("world_chocobo_{}", chocobo.key);
        found.list.push(Network {
            key: key.clone(),
            name: format!("{} Ride", chocobo.name),
            sources: BTreeSet::new(),
            rule: None,
            reaches: touched.get(component as usize).cloned().unwrap_or_default(),
            entrances: floods.entrances(input, labels, chocobo.mode, component, accepts),
            coverage: covered.get(&component).cloned().unwrap_or_default(),
            random: false,
        });
        found.rides.push(Ride {
            highwind: None,
            to: key,
            requires: chocobo.requires.clone(),
        });
        let Some(highwind) = &highwind else {
            continue;
        };
        // The chocobo boards the Highwind where the Highwind lands beside the
        // colour component of the farm exit.
        let beside: BTreeSet<u32> = carried.iter().filter_map(|node| labels.of(*node)).collect();
        if !beside.contains(&component) {
            found.notes.push(format!(
                "the {} from the farm reaches no Highwind landing",
                chocobo.name
            ));
            continue;
        }
        let mut reaches = Touches::new();
        let mut entrances = BTreeSet::new();
        let mut coverage = Coverage::default();
        for component in &beside {
            if let Some(more) = covered.get(component) {
                coverage.add(more);
            }
            for (land, example) in touched.get(*component as usize).into_iter().flatten() {
                reaches.entry(*land).or_insert(*example);
            }
            entrances.extend(floods.entrances(input, labels, chocobo.mode, *component, accepts));
        }
        let key = format!("world_highwind_chocobo_{}", chocobo.key);
        found.list.push(Network {
            key: key.clone(),
            name: format!("Highwind with {}", chocobo.name),
            sources: BTreeSet::new(),
            rule: None,
            reaches,
            entrances,
            coverage,
            random: false,
        });
        found.rides.push(Ride {
            highwind: Some(highwind.clone()),
            to: key,
            requires: chocobo.requires.clone(),
        });
    }

    // Wild chocobos on the chocobo triangles of a land region.
    let ModeFlood {
        labels: yellow,
        touched,
    } = flood_of(Mode::Chocobo)?;
    let mut wild: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (node, data) in grid.nodes.iter().enumerate() {
        let appears = surface.face(data.face).is_some_and(|face| face.chocobo);
        if let (true, Some(land), Some(component)) = (appears, foot.of(node), yellow.of(node)) {
            wild.entry(component).or_default().insert(land);
        }
    }
    let covered = encounters::by_component(grid, surface, yellow);
    for (component, sources) in &wild {
        let reaches = touched
            .get(*component as usize)
            .cloned()
            .unwrap_or_default();
        // A component that leads back only to its own sources adds nothing.
        if reaches.keys().all(|land| sources.contains(land)) {
            continue;
        }
        let Some((land_key, land_name)) = sources
            .iter()
            .filter_map(|land| lands.get(land))
            .min_by(|a, b| a.0.cmp(&b.0))
        else {
            found.notes.push(format!(
                "a wild chocobo component starts in no named land region: {} sources",
                sources.len()
            ));
            continue;
        };
        found.list.push(Network {
            key: format!(
                "world_wild_chocobo_{}",
                land_key.trim_start_matches("world_")
            ),
            name: format!("Wild Chocobo in {land_name}"),
            sources: sources.clone(),
            rule: Some(input.wild_chocobo.clone()),
            reaches,
            entrances: BTreeSet::new(),
            coverage: covered.get(component).cloned().unwrap_or_default(),
            random: false,
        });
    }
    Ok(found)
}

/// Holds the flood of a mode and the land regions where riders leave each component.
struct ModeFlood {
    labels: Labels,
    touched: Vec<Touches>,
}

/// Floods the surface with every mode but foot, one thread per mode.
fn flood_modes(floods: &Floods) -> Result<HashMap<Mode, ModeFlood>> {
    let modes = Mode::ALL.into_iter().filter(|mode| *mode != Mode::Foot);
    thread::scope(|scope| {
        let handles: Vec<_> = modes
            .map(|mode| {
                scope.spawn(move || {
                    let exit = match mode {
                        Mode::Buggy => Exit::Buggy,
                        Mode::TinyBronco => Exit::TinyBronco,
                        Mode::Submarine => Exit::Submarine,
                        _ => Exit::Chocobo,
                    };
                    let labels = floods.label(mode);
                    let touched = touches(floods.grid, floods.surface, &labels, exit, &floods.foot);
                    (mode, ModeFlood { labels, touched })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().map_err(|_| anyhow!("a flood worker failed")))
            .collect()
    })
}

/// Returns the component of the labelled node nearest to a node, within a
/// distance in world units, searched in square rings of grid points.
pub fn nearest(grid: &Grid, labels: &Labels, node: usize, distance: i32) -> Option<u32> {
    let height = grid.nodes.get(node)?.height;
    let (gx, gz) = Grid::coordinate(grid.point_of(node));
    (0..=distance / STEP).find_map(|ring| {
        (-ring..=ring)
            .flat_map(|dz| (-ring..=ring).map(move |dx| (dx, dz)))
            .filter(|(dx, dz)| dx.abs().max(dz.abs()) == ring)
            .find_map(|(dx, dz)| {
                grid.layer(Grid::point(gx + dx, gz + dz), height)
                    .and_then(|candidate| labels.of(candidate))
            })
    })
}

/// Returns the faces that each travel mode cannot enter.
///
/// Besides the manual blocks, a ground rider never passes a mesh event 4
/// triangle: the scheduler puts the player back to the previous X/Z on every
/// tick on such a triangle. An entrance on another mesh event pulls each
/// rider that its script accepts into the field.
fn blocked_faces(input: &WorldInput, surface: &Surface) -> HashMap<Mode, HashSet<FaceRef>> {
    let mut blocked: HashMap<Mode, HashSet<FaceRef>> = HashMap::new();
    let mut block = |modes: &[Mode], mesh: u16, triangle: usize| {
        for mode in modes {
            blocked.entry(*mode).or_default().insert(FaceRef {
                mesh,
                triangle: triangle as u16,
            });
        }
    };
    for (mesh, faces) in surface.meshes.iter().enumerate() {
        for (triangle, face) in faces.faces.iter().enumerate() {
            if face.special == TriangleSpecial::MeshEvent4 {
                block(&Mode::ALL, mesh as u16, triangle);
            }
        }
    }
    for entrance in &input.entrances {
        let Trigger::Mesh { mesh, event } = entrance.trigger else {
            continue;
        };
        let id = (mesh[1] * MESH_COLUMNS + mesh[0]) as u16;
        let Some(faces) = surface.meshes.get(usize::from(id)) else {
            continue;
        };
        let modes: Vec<Mode> = entrance
            .riders
            .iter()
            .flat_map(|rider| match rider {
                Rider::Foot => vec![Mode::Foot],
                Rider::Buggy => vec![Mode::Buggy],
                Rider::RiddenChocobo => {
                    vec![
                        Mode::Chocobo,
                        Mode::Green,
                        Mode::Blue,
                        Mode::Black,
                        Mode::Gold,
                    ]
                }
                Rider::GoldChocobo => vec![Mode::Gold],
            })
            .collect();
        for (triangle, face) in faces.faces.iter().enumerate() {
            if face.special.event_index() == Some(event) {
                block(&modes, id, triangle);
            }
        }
    }
    for rule in &input.blocked {
        for [mesh_x, mesh_z] in &rule.meshes {
            let mesh = (mesh_z * MESH_COLUMNS + mesh_x) as u16;
            let Some(faces) = surface.meshes.get(usize::from(mesh)) else {
                continue;
            };
            for (triangle, face) in faces.faces.iter().enumerate() {
                let terrain_ok = rule
                    .terrain
                    .is_none_or(|terrain| TerrainType::from_packed(terrain) == face.terrain);
                let event_ok = rule
                    .event
                    .is_none_or(|event| face.special.event_index() == Some(event));
                if terrain_ok && event_ok {
                    block(&rule.modes, mesh, triangle);
                }
            }
        }
    }
    blocked
}
