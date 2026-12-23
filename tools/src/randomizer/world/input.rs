//! Reads the hand-written inputs of the world graph from `randomizer/data/world.toml`.
//!
//! The file names the terrain stage, the start region, the land region
//! names, the vehicle placements, the farm exit, the world map entrances
//! with their logic regions and rules, and the manual cases that the terrain
//! alone does not decide. For the enemies it names the rule of the formations
//! that need two party members, the active encounter table of the fields that
//! switch tables, the fields with encounters outside the logic regions, the
//! hand-reviewed decisions for hidden enemies and the enemies that the player
//! cannot defeat.

use super::flood::Mode;
use super::grid::Grid;
use super::surface::{MESH, MESH_COLUMNS, MESH_ROWS};

use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::fs;
use std::path::Path;

/// Holds the inputs of the world graph.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldInput {
    /// Terrain stage of the surface, 0 to 4.
    pub stage: u8,
    /// Canonical blocks, column and row of the 9 by 7 grid, that keep their
    /// base geometry at every stage.
    pub base_blocks: Vec<[u8; 2]>,
    /// Region where the game starts.
    pub start: StartInput,
    /// Keys and names of the land regions.
    #[serde(rename = "land")]
    pub lands: Vec<LandInput>,
    /// Arrival of a rider who leaves a stable of the Chocobo Farm.
    pub farm_exit: Position,
    /// Rule of the wild chocobo network and of the wild chocobo formations.
    pub wild_chocobo: String,
    /// Rule of the world formations that need at least two party members.
    pub multiple_party: String,
    /// Stable chocobo colours: yellow and the bred colours.
    #[serde(rename = "chocobo")]
    pub chocobos: Vec<ChocoboInput>,
    /// Vehicle placements.
    #[serde(rename = "vehicle")]
    pub vehicles: Vec<VehicleInput>,
    /// World map entrances.
    #[serde(rename = "entrance")]
    pub entrances: Vec<EntranceInput>,
    /// Terrain that a travel mode cannot cross.
    #[serde(default, rename = "blocked")]
    pub blocked: Vec<Blocked>,
    /// Exits that the terrain does not give.
    #[serde(default, rename = "exit")]
    pub exits: Vec<ManualExit>,
    /// Active encounter tables of the region fields that switch tables.
    #[serde(default, rename = "field_table")]
    pub field_tables: Vec<FieldTable>,
    /// Fields with encounters that no logic region lists.
    #[serde(default, rename = "excluded_fields")]
    pub excluded_fields: Vec<ExcludedFields>,
    /// Hand-reviewed decisions for enemies that start hidden or untargetable.
    #[serde(default, rename = "hidden_enemy")]
    pub hidden_enemies: Vec<HiddenEnemy>,
    /// Enemies of the random encounters without an enemy check.
    #[serde(default, rename = "unbeatable_enemy")]
    pub unbeatable_enemies: Vec<UnbeatableEnemy>,
}

/// Names an enemy of the random encounters that the player cannot defeat,
/// so that it gets no enemy check.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnbeatableEnemy {
    /// Enemy name of the scene data; every enemy with the name is excluded.
    pub name: String,
    /// AI evidence for the decision.
    pub reason: String,
}

/// Decides whether an enemy that starts hidden or untargetable in its
/// formations can die in the fight.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenEnemy {
    /// Enemy id of the scene data.
    pub enemy: u16,
    /// Whether the enemy counts as a source.
    pub counts: bool,
    /// AI evidence for the decision.
    pub reason: String,
}

/// Names the encounter table that is active in a field at the game moment of
/// a randomizer game.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldTable {
    /// Field name from `maplist`.
    pub field: String,
    /// Active table, 0 or 1.
    pub table: u8,
    /// Script analysis that selects the table.
    pub reason: String,
}

/// Lists fields with encounters that no logic region lists, for one reason.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcludedFields {
    /// Reason, for the header of the generated file.
    pub reason: String,
    /// Field names from `maplist`.
    pub fields: Vec<String>,
}

/// Names the start region of the game.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartInput {
    /// Logic or generated region key.
    pub region: String,
}

/// Names a land region after an entrance whose trigger lies in it.
///
/// The key stays the same while the seed entrance stays in the region, so
/// rules and locations can name it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandInput {
    /// Region key, starting with `world_`.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Field destination number of the seed entrance, reached on foot.
    pub entrance: u8,
}

/// Holds a world position as mesh coordinates and a mesh-local offset.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// Mesh X and Z, 0 to 35 and 0 to 27.
    pub mesh: [i32; 2],
    /// Mesh-local X and Z in world units, 0 to `0x1fff`.
    pub local: [i32; 2],
}

impl Position {
    /// Returns the world X and Z in world units.
    pub fn world(&self) -> (i32, i32) {
        (
            self.mesh[0] * MESH + self.local[0],
            self.mesh[1] * MESH + self.local[1],
        )
    }

    /// Fails when the position lies outside the world.
    fn check(&self) -> Result<()> {
        ensure!(
            (0..MESH_COLUMNS).contains(&self.mesh[0])
                && (0..MESH_ROWS).contains(&self.mesh[1])
                && (0..MESH).contains(&self.local[0])
                && (0..MESH).contains(&self.local[1]),
            "position ({:?}, {:?}) lies outside the world",
            self.mesh,
            self.local
        );
        Ok(())
    }
}

/// Describes a stable chocobo colour.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChocoboInput {
    /// Travel mode of the colour.
    pub mode: Mode,
    /// Key part of the generated regions, such as `green`.
    pub key: String,
    /// Display name of the colour.
    pub name: String,
    /// Rule that gives the colour, such as `progressive_chocobo >= 1`.
    pub requires: String,
}

/// Names the vehicles that stay where the player leaves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VehicleKind {
    /// Buggy, model 6.
    Buggy,
    /// Tiny Bronco, model 5.
    TinyBronco,
    /// Highwind, model 3.
    Highwind,
    /// Submarine, model 13.
    Submarine,
}

impl VehicleKind {
    /// Returns the key part of the generated region and event.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Buggy => "buggy",
            Self::TinyBronco => "tiny_bronco",
            Self::Highwind => "highwind",
            Self::Submarine => "submarine",
        }
    }
}

/// Describes the placement of a vehicle item.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleInput {
    /// Vehicle of the placement.
    pub vehicle: VehicleKind,
    /// Display name of the vehicle.
    pub name: String,
    /// Rule that gives the vehicle, such as the item key.
    pub requires: String,
    /// World position where the vehicle stands.
    pub position: Position,
    /// Heading in native units, `0x1000` per turn.
    #[serde(default)]
    pub heading: u16,
    /// Positions for some start locations.
    #[serde(default, rename = "place")]
    pub places: Vec<PlaceInput>,
}

/// Places a vehicle elsewhere for some start locations.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceInput {
    /// Keys of the start locations.
    pub starts: Vec<String>,
    /// World position where the vehicle stands.
    pub position: Position,
}

impl VehicleInput {
    /// Returns every place with its start locations; the first one has none
    /// and holds for the other start locations.
    pub fn all_places(&self) -> impl Iterator<Item = (&[String], &Position)> {
        [(&[][..], &self.position)].into_iter().chain(
            self.places
                .iter()
                .map(|place| (place.starts.as_slice(), &place.position)),
        )
    }
}

/// Names the riders that an entrance script accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rider {
    /// Models 0 to 2 on foot.
    Foot,
    /// Buggy, model 6.
    Buggy,
    /// Ridden chocobo of any colour, model 19.
    RiddenChocobo,
    /// Ridden gold chocobo, through the rider entrances of a randomizer game.
    GoldChocobo,
}

/// Selects what triggers an entrance.
#[derive(Clone, Copy, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Trigger {
    /// The triangles of a mesh event: special value `event + 3` in the mesh.
    Mesh {
        /// Mesh X and Z.
        mesh: [i32; 2],
        /// Mesh event 0 to 4.
        event: u8,
    },
    /// Contact with a model at a world position.
    Contact {
        /// Model position.
        contact: Position,
        /// Largest distance in world units between the model and a rider
        /// footprint centre that counts as contact.
        distance: i32,
    },
}

/// Describes a world map entrance.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntranceInput {
    /// Field destination number of the entrance.
    pub destination: u8,
    /// Display name, which names the land region of the entrance.
    pub name: String,
    /// Logic region of the field side; absent while the logic has none.
    pub region: Option<String>,
    /// Rule of the entrance in the logic, such as an area key.
    pub requires: Option<String>,
    /// Trigger of the entrance.
    pub trigger: Trigger,
    /// Riders that the entrance script accepts.
    pub riders: Vec<Rider>,
    /// Arrival position of the return from the field; absent when a manual
    /// exit gives the return.
    pub arrival: Option<Position>,
    /// Whether the entrance takes part in the entrance shuffle. A shuffled
    /// entrance accepts riders on foot only, and its arrival lies in a land
    /// region that reaches its trigger.
    #[serde(default)]
    pub shuffle: bool,
}

/// Describes terrain that a travel mode cannot cross.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocked {
    /// Reason, for the header of the generated file.
    pub reason: String,
    /// Travel modes that the block applies to.
    pub modes: Vec<Mode>,
    /// Meshes of the blocked triangles.
    pub meshes: Vec<[i32; 2]>,
    /// Terrain type number 0 to 31 of the blocked triangles; absent for all.
    pub terrain: Option<u8>,
    /// Mesh event 0 to 4 of the blocked triangles; absent for all.
    pub event: Option<u8>,
}

/// Describes an exit that the terrain does not give.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualExit {
    /// Reason, for the header of the generated file.
    pub reason: String,
    /// Source region key, a logic or a generated region.
    pub from: String,
    /// Destination region key, a logic or a generated region.
    pub to: String,
    /// Rule of the exit.
    pub requires: Option<String>,
}

impl WorldInput {
    /// Reads and checks the input file.
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        let input: Self =
            toml_edit::de::from_str(&text).with_context(|| format!("{}", path.display()))?;
        ensure!(input.stage <= 4, "stage must be 0 to 4");
        for land in &input.lands {
            ensure!(
                land.key.starts_with("world_"),
                "land key {} must start with world_",
                land.key
            );
            ensure!(
                input
                    .entrances
                    .iter()
                    .any(|entrance| entrance.destination == land.entrance
                        && entrance.riders.contains(&Rider::Foot)),
                "land {} names destination {}, which no entrance on foot has",
                land.key,
                land.entrance
            );
        }
        input.farm_exit.check()?;
        for vehicle in &input.vehicles {
            for (_, position) in vehicle.all_places() {
                position.check()?;
            }
        }
        for entrance in &input.entrances {
            if let Some(arrival) = &entrance.arrival {
                arrival.check()?;
            }
            match &entrance.trigger {
                Trigger::Mesh { mesh, event } => {
                    Position {
                        mesh: *mesh,
                        local: [0, 0],
                    }
                    .check()?;
                    ensure!(
                        *event <= 4,
                        "entrance {} event above 4",
                        entrance.destination
                    );
                }
                Trigger::Contact { contact, distance } => {
                    contact.check()?;
                    ensure!(
                        *distance > 0 && *distance < MESH,
                        "entrance {} contact distance",
                        entrance.destination
                    );
                }
            }
        }
        for blocked in &input.blocked {
            ensure!(
                blocked.terrain.is_none_or(|terrain| terrain < 32),
                "blocked terrain above 31"
            );
            ensure!(
                blocked.event.is_none_or(|event| event <= 4),
                "blocked event above 4"
            );
        }
        for table in &input.field_tables {
            ensure!(table.table <= 1, "field {} table above 1", table.field);
        }
        Ok(input)
    }
}

/// Returns the grid node of a position on the floor closest to height 0.
pub fn position_node(grid: &Grid, position: &Position) -> Option<usize> {
    let (x, z) = position.world();
    grid.nearest(x, z, 0.0)
}
