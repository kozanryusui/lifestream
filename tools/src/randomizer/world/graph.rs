//! Builds the world map regions and exits from the floods and the networks.
//!
//! A land region is a component of the foot flood that holds an entrance
//! trigger, a vehicle placement or the farm exit. The `[[land]]` table of
//! the input names it through a seed entrance whose trigger lies in it, so
//! the key changes only when the seed entrance moves to another land region.
//! An entrance belongs to every land region and network whose riders reach
//! its trigger; the field side returns to the land region of the arrival. A
//! land region without any of these only passes riders from one network to
//! another, so it becomes a direct exit between the networks. A land region
//! that nothing leads into leaves the graph.
//!
//! Every land region and network also gets the encounter areas that it
//! covers. Random encounters roll on foot and in the Buggy only; the other
//! networks list their areas with `random = false`. [`WorldGraph::random`]
//! keeps the coverage of the land regions and the Buggy network for the
//! enemies.
//!
//! [`network`](super::network) describes the networks.

use super::encounters::{self, Coverage, Travel};
use super::grid::{Grid, STEP};
use super::input::{position_node, Rider, WorldInput};
use super::network::{self, nearest, Floods, Ready, Underwater};
use super::surface::{Surface, MESH};

use anyhow::{bail, Context, Result};
use lifestream_randomizer_logic::definition::{Event, Exit as LogicExit, Region, RegionEncounters};
use lifestream_randomizer_logic::start_location::START_OPTION;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Group of the generated regions.
const GROUP: &str = "World Map";

/// Holds the field side of a world map entrance in the generated graph.
pub struct Assignment {
    /// Field destination number.
    pub destination: u8,
    /// Display name.
    pub name: String,
    /// Logic region of the field side.
    pub region: Option<String>,
    /// Rule of the entrance, such as an area key.
    pub requires: Option<String>,
    /// Generated regions whose riders reach the trigger.
    pub reached_from: Vec<String>,
    /// Exits from the field side back to the world map.
    pub returns: Vec<LogicExit>,
    /// Whether the entrance takes part in the entrance shuffle. Its trigger
    /// exits from [`Self::reached_from`] and its return are then no region
    /// exits; the logic adds them for the drawn shuffle.
    pub shuffle: bool,
}

/// Holds the generated world graph.
pub struct WorldGraph {
    /// Land and network regions in output order.
    pub regions: Vec<Region>,
    /// Keys of the network regions.
    pub networks: BTreeSet<String>,
    /// Vehicle events.
    pub events: Vec<Event>,
    /// Entrances in destination order.
    pub entrances: Vec<Assignment>,
    /// Manual exits from logic regions.
    pub manual: Vec<(String, LogicExit)>,
    /// Encounter areas per generated region, in key order.
    pub encounters: Vec<RegionEncounters>,
    /// Coverage of the regions with random encounters and their travel
    /// mode, in key order.
    pub random: Vec<(String, Travel, Coverage)>,
    /// Findings for the console report.
    pub notes: Vec<String>,
    /// Example stop and landing per network exit, for the console report.
    pub examples: Vec<String>,
}

/// Holds the generated regions while the builder collects their exits.
struct Builder {
    /// Region key per foot component, for the kept land regions.
    land_keys: HashMap<u32, String>,
    /// Exits per region key.
    exits: BTreeMap<String, Vec<LogicExit>>,
    /// Region keys and names in output order.
    order: Vec<(String, String)>,
}

impl Builder {
    /// Adds an exit once.
    fn exit(&mut self, from: &str, to: &str, requires: Option<&str>) {
        let list = self.exits.entry(from.to_string()).or_default();
        if !list
            .iter()
            .any(|exit| exit.to == to && exit.requires.as_deref() == requires)
        {
            list.push(LogicExit {
                to: to.to_string(),
                requires: requires.map(str::to_string),
            });
        }
    }
}

/// Builds the world graph from the inputs.
///
/// Fails when a land region in reach has no
/// [`LandInput`](super::input::LandInput) name, when a seed
/// entrance lies in more than one land region, or when two names share a
/// land region.
pub fn build(
    input: &WorldInput,
    surface: &Surface,
    grid: &Grid,
    underwater: &Underwater,
) -> Result<WorldGraph> {
    let floods = Floods::new(input, surface, grid, underwater)?;
    let foot = &floods.foot;
    let mut notes = vec![format!("foot components: {}", foot.count)];
    let farm = position_node(grid, &input.farm_exit).context("the farm exit has no floor")?;

    // Land regions: entrances on foot, placements and network contacts.
    let mut land_entrances: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (index, entrance) in input.entrances.iter().enumerate() {
        if !entrance.riders.contains(&Rider::Foot) {
            continue;
        }
        let lands = floods.foot_triggers(index);
        if lands.is_empty() {
            notes.push(format!(
                "entrance {} ({}) has no trigger on foot",
                entrance.destination, entrance.name
            ));
        }
        for land in lands {
            land_entrances.entry(land).or_default().push(index);
        }
    }

    // The seed entrance of a land name selects its foot component.
    let mut lands: HashMap<u32, (String, String)> = HashMap::new();
    for land in &input.lands {
        let index = input
            .entrances
            .iter()
            .position(|entrance| entrance.destination == land.entrance)
            .with_context(|| format!("land {} has no seed entrance", land.key))?;
        let components = floods.foot_triggers(index);
        let [component] = components.iter().copied().collect::<Vec<_>>()[..] else {
            bail!(
                "land {}: entrance {} lies in {} land regions; choose another seed",
                land.key,
                land.entrance,
                components.len()
            );
        };
        if let Some((other, _)) = lands.get(&component) {
            bail!("lands {other} and {} name the same land region", land.key);
        }
        lands.insert(component, (land.key.clone(), land.name.clone()));
    }

    let found = network::build(input, &floods, &lands)?;
    let networks = &found.list;
    notes.extend(found.notes.iter().cloned());
    let mut kept: BTreeSet<u32> = land_entrances.keys().copied().collect();
    kept.extend(
        found
            .ready
            .iter()
            .flat_map(|ready| ready.lands.iter().map(|(_, land)| *land)),
    );
    kept.extend(floods.nearest_land(farm));

    let mut builder = Builder {
        land_keys: HashMap::new(),
        exits: BTreeMap::new(),
        order: Vec::new(),
    };
    // An unnamed land region gets a key from its mesh. It must leave the
    // graph as out of reach; otherwise the build fails below.
    let mut unnamed = BTreeMap::new();
    for land in &kept {
        let (key, name) = match lands.get(land) {
            Some(named) => named.clone(),
            None => {
                let node = foot
                    .label
                    .iter()
                    .position(|label| label == land)
                    .context("land component without nodes")?;
                let (mesh_x, mesh_z) = grid
                    .nodes
                    .get(node)
                    .map(|node| node.face.mesh_xz())
                    .context("land node out of range")?;
                let names: Vec<String> = land_entrances
                    .get(land)
                    .into_iter()
                    .flatten()
                    .filter_map(|index| input.entrances.get(*index))
                    .map(|entrance| format!("{} ({})", entrance.destination, entrance.name))
                    .collect();
                let key = format!("world_land_{mesh_x}_{mesh_z}");
                unnamed.insert(
                    key.clone(),
                    format!(
                        "mesh ({mesh_x}, {mesh_z}), entrances [{}]",
                        names.join(", ")
                    ),
                );
                (key, format!("Land at Mesh ({mesh_x}, {mesh_z})"))
            }
        };
        builder.land_keys.insert(*land, key.clone());
        builder.order.push((key, name));
    }

    // Entrance exits from land regions.
    for (land, list) in &land_entrances {
        let Some(from) = builder.land_keys.get(land).cloned() else {
            continue;
        };
        for index in list {
            let Some(entrance) = input.entrances.get(*index) else {
                continue;
            };
            if let (Some(region), false) = (&entrance.region, entrance.shuffle) {
                builder.exit(&from, region, entrance.requires.as_deref());
            }
        }
    }

    // Network regions and their exits.
    let mut examples = Vec::new();
    for network in networks {
        builder
            .order
            .push((network.key.clone(), network.name.clone()));
        for land in &network.sources {
            if let Some(from) = builder.land_keys.get(land).cloned() {
                builder.exit(&from, &network.key, network.rule.as_deref());
            }
        }
        for (land, (stop, landing)) in &network.reaches {
            let Some(to) = builder.land_keys.get(land).cloned() else {
                continue;
            };
            builder.exit(&network.key, &to, None);
            examples.push(format!(
                "{} -> {to}: stop {}, landing {}",
                network.key,
                describe(grid, surface, *stop),
                describe(grid, surface, *landing)
            ));
        }
        // A land region without entrances only passes riders from one
        // network to another, so it becomes a direct exit.
        for other in networks {
            let passes = network
                .reaches
                .keys()
                .any(|land| !builder.land_keys.contains_key(land) && other.sources.contains(land));
            if passes && other.key != network.key {
                builder.exit(&network.key, &other.key, other.rule.as_deref());
            }
        }
        for index in &network.entrances {
            if let Some(entrance) = input.entrances.get(*index) {
                if let (Some(region), false) = (&entrance.region, entrance.shuffle) {
                    builder.exit(&network.key, region, entrance.requires.as_deref());
                }
            }
        }
    }
    let mut manual = Vec::new();
    for ride in &found.rides {
        // Rides start in the farm stables, a logic region, or aboard the Highwind.
        match &ride.highwind {
            Some(highwind) => builder.exit(highwind, &ride.to, Some(&ride.requires)),
            None => manual.push((
                farm_region(input)?,
                LogicExit {
                    to: ride.to.clone(),
                    requires: Some(ride.requires.clone()),
                },
            )),
        }
    }
    let generated: BTreeSet<String> = builder.order.iter().map(|(key, _)| key.clone()).collect();
    for exit in &input.exits {
        let to = LogicExit {
            to: exit.to.clone(),
            requires: exit.requires.clone(),
        };
        if generated.contains(&exit.from) {
            builder.exit(&exit.from, &exit.to, exit.requires.as_deref());
        } else {
            manual.push((exit.from.clone(), to));
        }
    }

    // Returns from the field side.
    let mut entrances = Vec::new();
    for (index, entrance) in input.entrances.iter().enumerate() {
        let mut reached_from: Vec<String> = land_entrances
            .iter()
            .filter(|(_, list)| list.contains(&index))
            .filter_map(|(land, _)| builder.land_keys.get(land).cloned())
            .collect();
        let mut returns = Vec::new();
        if let Some(arrival) = &entrance.arrival {
            // The arrival places the rider without a footprint check; the
            // rider walks off to an accepted footprint within a step.
            match position_node(grid, arrival).and_then(|node| nearest(grid, foot, node, 192)) {
                Some(land) => match builder.land_keys.get(&land) {
                    Some(key) => returns.push(LogicExit {
                        to: key.clone(),
                        requires: None,
                    }),
                    None => notes.push(format!(
                        "arrival {} lies in a land region without exits",
                        entrance.destination
                    )),
                },
                None => notes.push(format!(
                    "arrival {} stands on no foot footprint",
                    entrance.destination
                )),
            }
        }
        for network in networks {
            if network.entrances.contains(&index) {
                reached_from.push(network.key.clone());
                // A rider who arrives in a vehicle leaves in it.
                if network.rule.is_some() && entrance.riders.contains(&Rider::Buggy) {
                    returns.push(LogicExit {
                        to: network.key.clone(),
                        requires: network.rule.clone(),
                    });
                }
            }
        }
        entrances.push(Assignment {
            destination: entrance.destination,
            name: entrance.name.clone(),
            region: entrance.region.clone(),
            requires: entrance.requires.clone(),
            reached_from,
            returns,
            shuffle: entrance.shuffle,
        });
    }
    entrances.sort_by_key(|entrance| entrance.destination);

    // A land region that no exit, return or event leads into stays out of
    // reach, so it leaves the graph with its exits.
    let mut reached: BTreeSet<String> = builder
        .exits
        .values()
        .flatten()
        .chain(entrances.iter().flat_map(|entrance| &entrance.returns))
        .chain(manual.iter().map(|(_, exit)| exit))
        .map(|exit| exit.to.clone())
        .collect();
    reached.extend(
        found
            .ready
            .iter()
            .flat_map(|ready| &ready.lands)
            .filter_map(|(_, land)| builder.land_keys.get(land).cloned()),
    );
    let unreached: BTreeSet<String> = builder
        .land_keys
        .values()
        .filter(|key| !reached.contains(*key))
        .cloned()
        .collect();
    for key in &unreached {
        notes.push(format!("{key} is out of reach and leaves the graph"));
    }
    let reachable_unnamed: Vec<&String> = unnamed
        .iter()
        .filter(|(key, _)| !unreached.contains(*key))
        .map(|(_, description)| description)
        .collect();
    if !reachable_unnamed.is_empty() {
        let list: Vec<&str> = reachable_unnamed.iter().map(|text| text.as_str()).collect();
        bail!(
            "add a [[land]] name to world.toml for the land regions at {}",
            list.join("; ")
        );
    }
    builder.order.retain(|(key, _)| !unreached.contains(key));
    for entrance in &mut entrances {
        entrance.reached_from.retain(|key| !unreached.contains(key));
    }
    // A shuffled entrance returns to the land region of its trigger, so a
    // trigger always leads back to where the party entered. An entrance that
    // takes no riders on foot returns them on the vehicle that they came
    // with, so it has no return; the draw gives it a closed area.
    for entrance in entrances.iter_mut().filter(|entrance| entrance.shuffle) {
        let riders = input
            .entrances
            .iter()
            .find(|candidate| candidate.destination == entrance.destination)
            .map(|candidate| candidate.riders.as_slice())
            .unwrap_or_default();
        let back = match entrance.returns.as_slice() {
            [exit] if exit.requires.is_none() => Some(&exit.to),
            _ => None,
        };
        let valid = match riders {
            [Rider::Foot] => back.is_some_and(|land| entrance.reached_from.contains(land)),
            _ => !riders.contains(&Rider::Foot),
        };
        if entrance.region.is_none() || !valid {
            bail!(
                "shuffled entrance {} {} needs a logic region and either riders on foot only \
                 with an arrival in a land region that reaches its trigger, or no riders on foot",
                entrance.destination,
                entrance.name
            );
        }
        if !riders.contains(&Rider::Foot) {
            entrance.returns.clear();
        }
    }

    let events = found
        .ready
        .iter()
        .map(|ready| Event {
            key: ready.key.clone(),
            name: ready.name.clone(),
            // The rule names the land region, which depends on the start.
            region: input.start.region.clone(),
            requires: Some(ready_rule(ready, &builder.land_keys)),
            pool: None,
        })
        .collect();
    let land_coverage = encounters::by_component(grid, surface, foot);
    let mut covered = Vec::new();
    let mut random = Vec::new();
    for (land, key) in &builder.land_keys {
        if !unreached.contains(key) {
            let coverage = land_coverage.get(land).cloned().unwrap_or_default();
            covered.push(region_encounters(key, true, &coverage));
            random.push((key.clone(), Travel::Foot, coverage));
        }
    }
    for network in networks {
        covered.push(region_encounters(
            &network.key,
            network.random,
            &network.coverage,
        ));
        // The Buggy is the only network with random encounters.
        if network.random {
            random.push((network.key.clone(), Travel::Buggy, network.coverage.clone()));
        }
    }
    covered.sort_by(|a, b| a.region.cmp(&b.region));
    random.sort_by(|a, b| a.0.cmp(&b.0));
    let regions = builder
        .order
        .iter()
        .map(|(key, name)| Region {
            key: key.clone(),
            name: name.clone(),
            group: GROUP.to_string(),
            start: false,
            exits: builder.exits.get(key).cloned().unwrap_or_default(),
            fields: Vec::new(),
        })
        .collect();
    Ok(WorldGraph {
        regions,
        networks: networks.iter().map(|network| network.key.clone()).collect(),
        events,
        entrances,
        manual,
        encounters: covered,
        random,
        notes,
        examples,
    })
}

/// Returns the rule of a vehicle event: the vehicle and the land region of
/// its placement for the start location.
fn ready_rule(ready: &Ready, land_keys: &HashMap<u32, String>) -> String {
    let test =
        |start: &String, operator: &str| format!("option.{START_OPTION} {operator} \"{start}\"");
    let mut starts_of: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    let mut others = Vec::new();
    let mut parts = Vec::new();
    for (starts, land) in &ready.lands {
        let Some(key) = land_keys.get(land) else {
            continue;
        };
        if starts.is_empty() {
            others.push(key);
        } else {
            starts_of.entry(key).or_default().extend(starts);
        }
    }
    for key in others {
        let rest: Vec<String> = starts_of
            .values()
            .flatten()
            .map(|start| test(start, "!="))
            .chain([format!("region.{key}")])
            .collect();
        parts.push(rest.join(" & "));
    }
    for (key, starts) in &starts_of {
        let any: Vec<String> = starts.iter().map(|start| test(start, "==")).collect();
        parts.push(format!("({}) & region.{key}", any.join(" | ")));
    }
    format!("{} & ({})", ready.requires, parts.join(" | "))
}

/// Returns the encounter table of a region.
fn region_encounters(region: &str, random: bool, coverage: &Coverage) -> RegionEncounters {
    RegionEncounters {
        region: region.to_string(),
        random,
        areas: coverage.areas.iter().copied().collect(),
        chocobo_areas: coverage.chocobo_areas.iter().copied().collect(),
    }
}

/// Returns the logic region of the Chocobo Farm entrance.
fn farm_region(input: &WorldInput) -> Result<String> {
    match input
        .entrances
        .iter()
        .find(|entrance| entrance.riders.contains(&Rider::RiddenChocobo))
        .and_then(|entrance| entrance.region.clone())
    {
        Some(region) => Ok(region),
        None => bail!("no entrance accepts a ridden chocobo, so the rides have no start"),
    }
}

/// Returns the world position, mesh and terrain of a node.
fn describe(grid: &Grid, surface: &Surface, node: usize) -> String {
    let (gx, gz) = Grid::coordinate(grid.point_of(node));
    let (x, z) = (gx * STEP, gz * STEP);
    let face = grid.nodes.get(node).map(|node| node.face);
    let terrain = face
        .and_then(|face| surface.face(face))
        .map_or("none".to_string(), |face| format!("{:?}", face.terrain));
    format!(
        "mesh ({}, {}) local ({}, {}) triangle {} {terrain}",
        x / MESH,
        z / MESH,
        x % MESH,
        z % MESH,
        face.map_or(0, |face| face.triangle)
    )
}
