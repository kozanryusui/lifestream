//! Applies the control channel commands that change the game state.
//!
//! The channel poll parses these commands with [`parse`] and stores the
//! request in [`GameRequests`]. [`handle`] runs after the poll in the same
//! [`Update`], applies the request and stores the response line; the poll
//! sends it in the next frame. Requests apply between fixed ticks, so the
//! next fixed tick sees the changed memory and placement.
//!
//! | Request | Valid while | Effect |
//! | --- | --- | --- |
//! | [`GameRequest::Field`] | field ready or world map active | field transition with reload and init scripts |
//! | [`GameRequest::Place`] | field ready | player model placement without reload |
//! | [`GameRequest::Give`] | randomizer session exists | randomizer item from the sender `Control` |
//! | [`GameRequest::Item`], [`GameRequest::Materia`] | game memory exists | inventory or materia stock addition |
//! | [`GameRequest::Gil`] | game memory exists | gil replacement |
//! | [`GameRequest::Bit`], [`GameRequest::Byte`] | game memory exists | field bank read or write |
//! | [`GameRequest::Max`] | game memory exists | character records raised to their limits |
//! | [`GameRequest::Party`] | game memory and item catalog exist | active party replacement |
//! | [`GameRequest::World`] | field ready | world map entry at a world destination, as a map jump to it |
//! | [`GameRequest::Vehicle`] | game memory exists | vehicle ownership and saved world placement |
//! | [`GameRequest::Leader`] | game memory exists | saved world placement of the party leader |
//! | [`GameRequest::Chocobo`] | game memory exists | saved world placement of the ridden chocobo |
//! | [`GameRequest::Win`] | battle is the active scene | Death on every enemy, so the battle ends as won |
//! | [`GameRequest::Lose`] | battle is the active scene | Death on every party member, so the battle ends as lost |

use lifestream_app::{
    game::GameMemory,
    resource::ItemCatalog,
    scene::{FieldEntry, FieldSpawn, Scene, SceneStack},
};
use lifestream_battle::{BattleDefeatRequest, BattleWinRequest};
use lifestream_field::{
    map::{
        jump::{
            FieldDeparture, FieldMapJumpMessage, FieldMapJumpPlacement, FieldMapJumpSpawn,
            WORLD_MAP_MAX_MAP_ID,
        },
        FieldMapList,
    },
    placement::FieldPlayerPlacement,
    FieldPhase,
};
use lifestream_randomizer::{ExternalItem, RandomizerDefinition, RandomizerSession};
use lifestream_state::{rules::party_selection, BankId, FF7Memory, VehiclePlacement, WorldVehicle};

use anyhow::{anyhow, bail, ensure, Context as ContextExt, Result};
use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_formats::{
    CharacterId, EnemySkillSet, ItemId, MateriaId, MateriaInstance, ITEM_STACK_LIMIT,
    PARTY_SLOT_COUNT,
};
use lifestream_vm_field::FieldRotation;
use std::{fmt::Display, str::FromStr};

/// Raw materia identity of Enemy Skill, which stores learned skills instead of AP.
const ENEMY_SKILL_MATERIA: u8 = 0x2c;

/// Lowest AP value that the materia stock stores as the mastered marker
/// (`0xffffff`); `materia <id> max` selects it.
const MATERIA_AP_MASTERED: u32 = 0x00ff_ffff;

/// World model id of the ridden chocobo.
const RIDDEN_CHOCOBO_MODEL: u8 = 19;

/// Selects a control command that reads or changes the game state.
pub(super) enum GameRequest {
    /// Leaves for the field `name` and places the player at `spawn` after its
    /// init scripts.
    Field {
        /// Field archive name in the `maplist`.
        name: String,
        /// Player placement in field units.
        spawn: FieldSpawn,
    },
    /// Places the player model in the loaded field, in field units.
    Place(FieldSpawn),
    /// Sends the randomizer item with this definition key.
    Give(String),
    /// Adds `count` units of an item to the inventory.
    Item {
        /// Item identity.
        id: ItemId,
        /// Units to add, `1..=`[`ITEM_STACK_LIMIT`].
        count: u8,
    },
    /// Adds a materia to the materia stock.
    Materia(MateriaInstance),
    /// Sets the gil.
    Gil(u32),
    /// Reads a bank bit, or sets or clears it first.
    Bit {
        /// Field bank with 8-bit addressing.
        bank: BankId,
        /// Byte address in the bank.
        address: u8,
        /// Bit index, `0..=7`.
        bit: u8,
        /// Value to write; `None` only reads.
        value: Option<bool>,
    },
    /// Reads a bank byte, or writes it first.
    Byte {
        /// Field bank with 8-bit addressing.
        bank: BankId,
        /// Byte address in the bank.
        address: u8,
        /// Value to write; `None` only reads.
        value: Option<u8>,
    },
    /// Raises every character record to its limits.
    Max,
    /// Replaces the active party; [`CharacterId::None`] marks an empty slot.
    Party([CharacterId; PARTY_SLOT_COUNT]),
    /// Leaves the field for the world map at a world destination, 1 to 64.
    World(u16),
    /// Ends the running battle as a won battle.
    Win,
    /// Ends the running battle as a lost battle.
    Lose,
    /// Saves the world placement of the party leader, which a world entry at
    /// the leader's saved position, such as arrival 53, restores.
    Leader(VehiclePlacement),
    /// Saves the world placement of the ridden chocobo (model 19) in the
    /// extra positions, where the world map creates it at the next entry,
    /// such as arrival 53 with a remount.
    Chocobo(VehiclePlacement),
    /// Gives a vehicle and saves its world placement, which a world entry at
    /// its arrival restores, such as the submarine at destination 56.
    Vehicle {
        /// Vehicle to give.
        vehicle: WorldVehicle,
        /// Placement in world units.
        placement: VehiclePlacement,
    },
}

/// Holds the request that waits for [`handle`] and its response line.
///
/// The poll stores a request only while no response waits, and takes the
/// response in the next frame.
#[derive(Resource, Default)]
pub(super) struct GameRequests {
    /// Request that [`handle`] applies in this frame.
    pub(super) request: Option<GameRequest>,
    /// Response line that the poll sends in the next frame.
    pub(super) response: Option<String>,
}

/// Parses a game state command, or returns `None` for other commands.
pub(super) fn parse(command: &str, args: &[&str]) -> Option<Result<GameRequest>> {
    let request = match (command, args) {
        ("field", [name, position @ ..]) => spawn(position).map(|spawn| GameRequest::Field {
            name: (*name).to_string(),
            spawn,
        }),
        ("place", position) => spawn(position).map(GameRequest::Place),
        ("give", [key]) => Ok(GameRequest::Give((*key).to_string())),
        ("item", [id, count @ ..]) => item(id, count),
        ("materia", [id, ap @ ..]) => materia(id, ap),
        ("gil", [amount]) => number(amount, "gil").map(GameRequest::Gil),
        ("bit", [bank, address, bit_index, value @ ..]) => bit(bank, address, bit_index, value),
        ("byte", [bank, address, value @ ..]) => byte(bank, address, value),
        ("max", []) => Ok(GameRequest::Max),
        ("party", [first, second, third]) => party([first, second, third]),
        ("world", [arrival]) => number::<u16>(arrival, "arrival").and_then(|arrival| {
            ensure!(
                (1..=WORLD_MAP_MAX_MAP_ID).contains(&arrival),
                "a world arrival is 1 to {WORLD_MAP_MAX_MAP_ID}"
            );
            Ok(GameRequest::World(arrival))
        }),
        ("vehicle", [name, x, y, z]) => vehicle(name, x, y, z),
        ("leader", [x, y, z]) => placement(x, y, z).map(GameRequest::Leader),
        ("chocobo", [x, y, z]) => placement(x, y, z).map(GameRequest::Chocobo),
        ("win", []) => Ok(GameRequest::Win),
        ("lose", []) => Ok(GameRequest::Lose),
        (
            "field" | "give" | "item" | "materia" | "gil" | "bit" | "byte" | "max" | "party"
            | "world" | "vehicle" | "leader" | "chocobo" | "win" | "lose",
            _,
        ) => Err(anyhow!("wrong argument count for {command}")),
        _ => return None,
    };
    Some(request)
}

/// Parses the `<x> <y> <z>` world units of `leader` and `chocobo`.
fn placement(x: &str, y: &str, z: &str) -> Result<VehiclePlacement> {
    Ok(VehiclePlacement {
        x: number(x, "x")?,
        y: number(y, "y")?,
        z: number(z, "z")?,
        heading: 0,
    })
}

/// Parses `vehicle <name> <x> <y> <z>` with world units.
fn vehicle(name: &str, x: &str, y: &str, z: &str) -> Result<GameRequest> {
    let vehicle = match name {
        "highwind" => WorldVehicle::Highwind,
        "buggy" => WorldVehicle::Buggy,
        "tiny_bronco" => WorldVehicle::TinyBronco,
        "submarine" => WorldVehicle::Submarine,
        _ => bail!("unknown vehicle {name}"),
    };
    Ok(GameRequest::Vehicle {
        vehicle,
        placement: VehiclePlacement {
            x: number(x, "x")?,
            y: number(y, "y")?,
            z: number(z, "z")?,
            heading: 0,
        },
    })
}

/// Parses a number argument named `what` for the error message.
fn number<T>(text: &str, what: &str) -> Result<T>
where
    T: FromStr,
    T::Err: Display,
{
    text.parse::<T>()
        .map_err(|error| anyhow!("invalid {what} {text}: {error}"))
}

/// Parses `<x> <y> <triangle> [direction]` in field units; the direction
/// defaults to `0`.
fn spawn(args: &[&str]) -> Result<FieldSpawn> {
    let (x, y, triangle, direction) = match args {
        [x, y, triangle] => (x, y, triangle, "0"),
        [x, y, triangle, direction] => (x, y, triangle, *direction),
        _ => bail!("position must read <x> <y> <triangle> [direction]"),
    };
    Ok(FieldSpawn {
        x: number(x, "x")?,
        y: number(y, "y")?,
        walkmesh: number(triangle, "triangle")?,
        direction: number(direction, "direction")?,
    })
}

/// Parses `<id> [count]`; the count defaults to `1`.
fn item(id: &str, count: &[&str]) -> Result<GameRequest> {
    let raw = number::<u16>(id, "item id")?;
    let id = ItemId::new(raw).with_context(|| format!("item id {raw} is outside the catalog"))?;
    let count = match count {
        [] => 1,
        [count] => number(count, "count")?,
        _ => bail!("item takes at most one count"),
    };
    ensure!(
        (1..=ITEM_STACK_LIMIT).contains(&count),
        "count {count} is outside 1..={ITEM_STACK_LIMIT}"
    );
    Ok(GameRequest::Item { id, count })
}

/// Parses `<id> [ap]`; the AP default to `0`, and `max` selects mastered materia.
///
/// Enemy Skill takes no AP and starts without learned skills.
fn materia(id: &str, ap: &[&str]) -> Result<GameRequest> {
    let raw = number::<u8>(id, "materia id")?;
    let id =
        MateriaId::new(raw).with_context(|| format!("materia id {raw} is outside the catalog"))?;
    let instance = match ap {
        [] | ["0"] if raw == ENEMY_SKILL_MATERIA => MateriaInstance::EnemySkill {
            id,
            learned: EnemySkillSet::from_raw(0),
        },
        _ if raw == ENEMY_SKILL_MATERIA => bail!("Enemy Skill materia takes no AP"),
        [] => MateriaInstance::Unmastered { id, ap: 0 },
        ["max"] => MateriaInstance::Mastered { id },
        [ap] => {
            let ap = number::<u32>(ap, "AP")?;
            ensure!(
                ap < MATERIA_AP_MASTERED,
                "AP {ap} reaches the mastered marker; use max"
            );
            MateriaInstance::Unmastered { id, ap }
        }
        _ => bail!("materia takes at most one AP value"),
    };
    Ok(GameRequest::Materia(instance))
}

/// Parses `<bank> <address> <bit> [on|off]`.
fn bit(bank_text: &str, address: &str, bit: &str, value: &[&str]) -> Result<GameRequest> {
    let bit = number::<u8>(bit, "bit")?;
    ensure!(bit <= 7, "bit {bit} is outside 0..=7");
    let value = match value {
        [] => None,
        ["on"] => Some(true),
        ["off"] => Some(false),
        _ => bail!("bit value must be on or off"),
    };
    Ok(GameRequest::Bit {
        bank: bank(bank_text)?,
        address: number(address, "address")?,
        bit,
        value,
    })
}

/// Parses `<bank> <address> [value]`.
fn byte(bank_text: &str, address: &str, value: &[&str]) -> Result<GameRequest> {
    let value = match value {
        [] => None,
        [value] => Some(number(value, "value")?),
        _ => bail!("byte takes at most one value"),
    };
    Ok(GameRequest::Byte {
        bank: bank(bank_text)?,
        address: number(address, "address")?,
        value,
    })
}

/// Maps the field VM bank numbers `1..=5` to their 8-bit bank.
fn bank(text: &str) -> Result<BankId> {
    match number::<u8>(text, "bank")? {
        1 => Ok(BankId::Bank1U8),
        2 => Ok(BankId::Bank2U8),
        3 => Ok(BankId::Bank3U8),
        4 => Ok(BankId::Bank4U8),
        5 => Ok(BankId::Bank5U8),
        other => bail!("bank {other} is outside 1..=5"),
    }
}

/// Parses three character names or `empty` into party slots.
///
/// A character can fill one slot only, and at least one slot holds a character.
fn party(names: [&&str; PARTY_SLOT_COUNT]) -> Result<GameRequest> {
    let mut members = [CharacterId::None; PARTY_SLOT_COUNT];
    for (slot, name) in members.iter_mut().zip(names) {
        *slot = match *name {
            "cloud" => CharacterId::Cloud,
            "barret" => CharacterId::Barret,
            "tifa" => CharacterId::Tifa,
            "aerith" => CharacterId::Aeris,
            "red_xiii" => CharacterId::RedXIII,
            "yuffie" => CharacterId::Yuffie,
            "cait_sith" => CharacterId::CaitSith,
            "vincent" => CharacterId::Vincent,
            "cid" => CharacterId::Cid,
            "sephiroth" => CharacterId::Sephiroth,
            "empty" => CharacterId::None,
            other => bail!("unknown character {other}"),
        };
    }
    for (index, member) in members.iter().enumerate() {
        ensure!(
            *member == CharacterId::None || !members[..index].contains(member),
            "{member:?} fills more than one slot"
        );
    }
    ensure!(
        members.iter().any(|member| *member != CharacterId::None),
        "the party needs a character"
    );
    Ok(GameRequest::Party(members))
}

/// Borrows the game state that the requests read and change.
#[derive(SystemParam)]
pub(super) struct GameAccess<'w, 's> {
    stack: Option<Res<'w, State<SceneStack>>>,
    phase: Option<Res<'w, State<FieldPhase>>>,
    departure: Option<Res<'w, FieldDeparture>>,
    map_list: Option<Res<'w, FieldMapList>>,
    memory: Option<ResMut<'w, GameMemory>>,
    catalog: Option<Res<'w, ItemCatalog>>,
    session: Option<Res<'w, RandomizerSession>>,
    definition: Option<Res<'w, RandomizerDefinition>>,
    /// Absent when the randomizer definition does not load.
    external_items: Option<ResMut<'w, Messages<ExternalItem>>>,
    jumps: MessageWriter<'w, FieldMapJumpMessage>,
    wins: MessageWriter<'w, BattleWinRequest>,
    defeats: MessageWriter<'w, BattleDefeatRequest>,
    entries: MessageWriter<'w, FieldEntry>,
    placement: FieldPlayerPlacement<'w, 's>,
}

/// Applies the stored request and stores its response line.
///
/// Runs in [`Update`] after the channel poll.
pub(super) fn handle(mut requests: ResMut<GameRequests>, mut access: GameAccess) {
    let Some(request) = requests.request.take() else {
        return;
    };
    requests.response = Some(match access.apply(request) {
        Ok(text) if text.is_empty() => "ok".to_string(),
        Ok(text) => format!("ok {text}"),
        Err(error) => format!("error {error:#}"),
    });
}

impl GameAccess<'_, '_> {
    /// Applies `request` and returns the text after `ok`.
    fn apply(&mut self, request: GameRequest) -> Result<String> {
        match request {
            GameRequest::Field { name, spawn } => self.leave_for(name, spawn),
            GameRequest::Place(spawn) => {
                ensure!(self.field_ready(), "place needs a ready field");
                self.placement.place(&spawn)?;
                Ok(format!(
                    "x={} y={} triangle={} direction={}",
                    spawn.x, spawn.y, spawn.walkmesh, spawn.direction
                ))
            }
            GameRequest::Give(key) => {
                ensure!(self.session.is_some(), "give needs a randomizer game");
                let (Some(definition), Some(messages)) =
                    (&self.definition, &mut self.external_items)
                else {
                    bail!("the randomizer definition is not loaded");
                };
                let item = definition
                    .0
                    .items
                    .iter()
                    .find(|item| item.key == key)
                    .with_context(|| format!("randomizer item {key} is not defined"))?;
                // The session delivers the item while the field or the world
                // map is the active scene.
                messages.write(ExternalItem {
                    item: item.id,
                    sender: "Control".to_string(),
                    index: None,
                });
                Ok(format!("item={key}"))
            }
            GameRequest::Item { id, count } => {
                let memory = self.memory()?;
                ensure!(
                    memory.try_add_item_stack(&id, count),
                    "the inventory cannot take {count} of item {}",
                    id.raw()
                );
                Ok(format!("item={} count={count}", id.raw()))
            }
            GameRequest::Gil(amount) => {
                self.memory()?.set_gil(amount);
                Ok(format!("gil={amount}"))
            }
            GameRequest::Materia(instance) => {
                let raw = instance.id().raw();
                ensure!(
                    self.memory()?.add_materia(instance),
                    "the materia stock is full"
                );
                Ok(format!("materia={raw}"))
            }
            GameRequest::Bit {
                bank,
                address,
                bit,
                value,
            } => {
                let memory = self.memory()?;
                let mask = 1u8 << bit;
                let mut byte = memory.read_u8(&bank, address);
                if let Some(value) = value {
                    byte = if value { byte | mask } else { byte & !mask };
                    memory.write_u8(&bank, address, byte);
                }
                Ok(format!("value={}", u8::from(byte & mask != 0)))
            }
            GameRequest::Byte {
                bank,
                address,
                value,
            } => {
                let memory = self.memory()?;
                if let Some(value) = value {
                    memory.write_u8(&bank, address, value);
                }
                Ok(format!("value={}", memory.read_u8(&bank, address)))
            }
            GameRequest::Max => {
                self.memory()?.max_character_records();
                Ok(String::new())
            }
            GameRequest::Party(members) => {
                let (Some(catalog), Some(memory)) = (&self.catalog, &mut self.memory) else {
                    bail!("party needs the game memory and the item catalog");
                };
                let memory = &mut memory.memory;
                for member in &members {
                    if *member != CharacterId::None {
                        memory.set_character_available(member, true);
                    }
                }
                if memory.leader().is_some() {
                    memory.set_phs_party(members);
                } else {
                    memory.set_party_members(members);
                    memory.set_field_party_members(members);
                }
                // Refreshes the derived values that the menus and battles read.
                party_selection::prepare(memory, &catalog.0);
                let names: Vec<String> = members
                    .iter()
                    .map(|member| match member {
                        CharacterId::None => "empty".to_string(),
                        member => format!("{member:?}"),
                    })
                    .collect();
                Ok(format!("party={}", names.join(",")))
            }
            GameRequest::World(arrival) => {
                ensure!(self.field_ready(), "world needs a ready field");
                self.jumps.write(FieldMapJumpMessage {
                    field: arrival,
                    spawn: None,
                });
                Ok(format!("arrival={arrival}"))
            }
            GameRequest::Win => {
                ensure!(
                    self.active_scene() == Some(&Scene::Battle),
                    "win needs a running battle"
                );
                self.wins.write(BattleWinRequest);
                Ok(String::new())
            }
            GameRequest::Lose => {
                ensure!(
                    self.active_scene() == Some(&Scene::Battle),
                    "lose needs a running battle"
                );
                self.defeats.write(BattleDefeatRequest);
                Ok(String::new())
            }
            GameRequest::Leader(placement) => {
                self.memory()?.place_world_leader(&placement)?;
                Ok(format!(
                    "x={} y={} z={}",
                    placement.x, placement.y, placement.z
                ))
            }
            GameRequest::Chocobo(placement) => {
                self.memory()?
                    .place_extra_world_model(RIDDEN_CHOCOBO_MODEL, &placement)?;
                Ok(format!(
                    "x={} y={} z={}",
                    placement.x, placement.y, placement.z
                ))
            }
            GameRequest::Vehicle { vehicle, placement } => {
                let memory = self.memory()?;
                memory.give_vehicle(&vehicle);
                memory.place_vehicle(&vehicle, &placement)?;
                Ok(format!(
                    "x={} y={} z={}",
                    placement.x, placement.y, placement.z
                ))
            }
        }
    }

    /// Requests the field transition to `name`.
    ///
    /// From a field, the map jump fades out, loads the field and runs its init
    /// scripts; the placement applies after them. From the world map, the
    /// field entry that minigame returns use loads the field; its placement
    /// applies only when the init scripts enable movement control.
    fn leave_for(&mut self, name: String, spawn: FieldSpawn) -> Result<String> {
        let map_list = self.map_list.as_ref().context("no map list")?;
        let map_id = map_list
            .map_id_for_field_name(&name)
            .map_err(|error| anyhow!("{error}"))?;
        ensure!(
            map_id > WORLD_MAP_MAX_MAP_ID,
            "map id {map_id} of {name} targets the world map"
        );
        match self.active_scene() {
            Some(Scene::Field) => {
                ensure!(self.field_ready(), "the field is not ready");
                self.jumps.write(FieldMapJumpMessage {
                    field: map_id,
                    spawn: Some(FieldMapJumpSpawn {
                        x: spawn.x,
                        y: spawn.y,
                        walkmesh: spawn.walkmesh,
                        direction: FieldRotation::from_raw(spawn.direction),
                        placement: FieldMapJumpPlacement::Always,
                    }),
                });
            }
            Some(Scene::World) => {
                self.entries.write(FieldEntry {
                    name: name.clone(),
                    spawn: Some(spawn),
                });
            }
            _ => bail!("field needs a field or the world map as the active scene"),
        }
        Ok(format!("field={name} map={map_id}"))
    }

    /// Returns the active scene, or `None` before the scene stack exists.
    fn active_scene(&self) -> Option<&Scene> {
        self.stack.as_ref().map(|stack| &stack.get().active)
    }

    /// Returns whether the field is the active scene, runs and does not leave.
    fn field_ready(&self) -> bool {
        self.active_scene() == Some(&Scene::Field)
            && self
                .phase
                .as_ref()
                .is_some_and(|phase| *phase.get() == FieldPhase::Ready)
            && self.departure.is_none()
    }

    /// Returns the game memory, or an error before it exists.
    fn memory(&mut self) -> Result<&mut FF7Memory> {
        Ok(&mut self.memory.as_mut().context("no game memory")?.memory)
    }
}
