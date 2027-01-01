//! Tracks the running randomizer game, its checks and the items it grants.
//!
//! The randomizer save section of the game memory is the source of truth.
//! [`RandomizerSession`] exists while the memory holds the section and caches
//! its state. Location signals of the patched field scripts mark locations as
//! checked and grant the placed item at once; the save section follows every
//! change, so the next save keeps it.

use crate::join::{
    grant_limit, grant_progressive_limit, granted_materia, join_character, JoinRules,
};
use crate::start;
use crate::traps::{spring, ReverseControls, TrapSiren};
use crate::{RandomizerDefinition, SAVE_SECTION};

use anyhow::{ensure, Context, Result};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Message, MessageReader, MessageWriter, Res, ResMut, Resource, State,
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::resource::{GrowthCatalog, ItemCatalog};
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::checks::BattleStatusRequest;
use lifestream_field::vm::FieldScriptSignal;
use lifestream_formats::{CharacterId, EnemySkillSet, KeyItemId, MateriaId};
use lifestream_localization::Localization;
use lifestream_media::audio::PlaySound;
use lifestream_randomizer_logic::definition::{
    Character, Definition, Effect, Item, Vehicle, MAX_GP, STABLE_SIGNAL_BASE, STATE_SIGNAL_BASE,
};
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::SaveState;
use lifestream_randomizer_logic::start_location::vehicle_place;
use lifestream_state::{BankId, FF7Memory, VehiclePlacement, WorldVehicle};
use log::{error, info};
use std::collections::VecDeque;

/// Field bank 2 address of the Gold Saucer GP, a 16-bit value.
const GP_ADDRESS: u8 = 74;
/// Holds the state of the running randomizer game.
///
/// [`sync_session`] inserts it when the game memory holds the randomizer save
/// section and removes it otherwise, for example after a vanilla save loads.
/// A load or a new game that replaces the memory reads the section again and
/// drops the queued items, so an older save does not keep the state of a later
/// one. The systems of the randomizer run only while it exists.
#[derive(Resource, Debug)]
pub struct RandomizerSession {
    /// Cached randomizer save section.
    pub state: SaveState,
    /// Items that wait for delivery, in arrival order: items from outside the
    /// game and the placed items of battle checks.
    ///
    /// Not saved: Archipelago items wait on the server until the save state
    /// counts them, and battle checks deliver before the next field or world
    /// map frame ends.
    pub pending: VecDeque<PendingItem>,
    /// [`GameMemory::replacements`] of the memory that [`Self::state`] comes from.
    ///
    /// A different value means a load or a new game replaced the memory and
    /// [`sync_session`] has not read it yet.
    pub(crate) replacements: u32,
}

/// Describes an item that waits for delivery.
#[derive(Debug, Clone)]
pub struct PendingItem {
    /// Item id of the definition.
    pub item: u32,
    /// Name of the player who sent it; `None` for an item that this game found,
    /// which the reception overlay does not show.
    pub sender: Option<String>,
    /// Place of the item in the received list of the Archipelago slot;
    /// `None` for items without one. Delivery sets [`SaveState::received`]
    /// past it.
    pub index: Option<ReceivedIndex>,
}

/// Places an Archipelago item in the received list of the slot.
#[derive(Debug, Clone, Copy)]
pub struct ReceivedIndex {
    /// Index of the item in the received list.
    pub index: u32,
    /// Whether a check of another world found the item; `false` for the
    /// starting inventory and the cheat console. Delivery counts these items
    /// in [`SaveState::received_checks`].
    pub from_check: bool,
}

/// Reports an item that arrives from outside the game, such as an
/// Archipelago item that another player found.
///
/// The Archipelago client and development tools write it. The session queues
/// it and grants it while the field or the world map runs.
#[derive(Message, Debug, Clone)]
pub struct ExternalItem {
    /// Item id of the definition.
    pub item: u32,
    /// Name of the player who sent it.
    pub sender: String,
    /// Place of the item in the received list of the Archipelago slot;
    /// `None` for development test items.
    pub index: Option<ReceivedIndex>,
}

/// Reports a delivered item from outside the game; the reception overlay shows it.
#[derive(Message, Debug, Clone)]
pub struct ItemReceived {
    /// Item name.
    pub name: String,
    /// Name of the player who sent it.
    pub sender: String,
}

/// Inserts, replaces or removes the session to match the game memory.
///
/// Runs every update before the other randomizer systems, and in `Last`
/// before the world map accepts an arrival. The session is read
/// again from the save section when [`GameMemory::replace_memory`] installed
/// other memory, such as an older save after a game over. Its queued items are
/// dropped then; Archipelago items follow the received index of the loaded
/// save. A section that does not parse logs an error and leaves the game
/// without a session.
pub(crate) fn sync_session(
    mut commands: Commands,
    mut memory: ResMut<GameMemory>,
    session: Option<Res<RandomizerSession>>,
) {
    let active = memory.memory.has_save_section(SAVE_SECTION);
    let current = session
        .as_ref()
        .is_some_and(|session| session.replacements == memory.replacements);
    if active && current {
        return;
    }
    let state = if active {
        match memory.memory.save_section::<SaveState>(SAVE_SECTION) {
            Ok(state) => state,
            Err(failure) => {
                error!("Randomizer save section: {failure:#}");
                None
            }
        }
    } else {
        None
    };
    match state {
        Some(mut state) => {
            if memory.memory.leader().is_none() {
                adopt_leader(&mut memory.memory, &mut state);
            }
            info!(
                "Randomizer session with {} checked locations and {} owned randomizer items",
                state.checked.len(),
                state.owned.len()
            );
            commands.insert_resource(RandomizerSession {
                state,
                pending: VecDeque::new(),
                replacements: memory.replacements,
            });
        }
        None if session.is_some() => commands.remove_resource::<RandomizerSession>(),
        None => {}
    }
}

/// Makes Cloud the leader of a save from before the leader was selectable.
///
/// Such a save has Cloud outside its start roster, because he was always in
/// it, and its party member goal counts the characters besides him.
fn adopt_leader(memory: &mut FF7Memory, state: &mut SaveState) {
    state.roster.insert(0, Character::Cloud);
    if let Some(OptionValue::Integer(count)) = state.options.get_mut("friends_count") {
        *count += 1;
    }
    memory.set_character_locked(&CharacterId::Cloud, false);
    memory.set_phs_party(memory.phs_party());
}

/// `SIGNAL` id that parks the Highwind outside the Midgar exit of Sector 6.
///
/// The climb down to Sector 6 (`md0.fpatch`) sends it after a jump from the
/// Highwind into Midgar, so the player finds the Highwind at the world map
/// exit instead of over the raid area.
const HIGHWIND_PARK_SIGNAL: u16 = STATE_SIGNAL_BASE;

/// Parking position of the Highwind on the wasteland 800 units east of the
/// Midgar exit (world arrival 1, mesh (22, 15), local (5412, 445)).
const HIGHWIND_PARKING: VehiclePlacement = VehiclePlacement {
    x: 22 * MESH + 6212,
    y: 0,
    z: 15 * MESH + 445,
    heading: 0,
};

/// `SIGNAL` id that rests the party of the player before a scene with a
/// party of its own ([`FF7Memory::rest_party`]).
///
/// The field patches send it before fights with a certain character. The
/// party changes before the next script frame.
const REST_PARTY_SIGNAL: u16 = STATE_SIGNAL_BASE + 1;

/// `SIGNAL` id that ends a scene with a party of its own and returns the
/// party of the player.
const RETURN_PARTY_SIGNAL: u16 = STATE_SIGNAL_BASE + 2;

const GP_OFFERS: u16 = STATE_SIGNAL_BASE + 3;
const BP_FIRST_PAGE: u16 = STATE_SIGNAL_BASE + 4;
const BP_SECOND_PAGE: u16 = STATE_SIGNAL_BASE + 5;

/// Marks reported locations as checked and grants their placed items.
///
/// Runs while a session exists. A location reports once; later signals of a
/// checked location change nothing. [`HIGHWIND_PARK_SIGNAL`] moves the
/// Highwind instead, and [`REST_PARTY_SIGNAL`] and [`RETURN_PARTY_SIGNAL`]
/// change the party.
pub(crate) fn handle_signals(
    mut signals: MessageReader<FieldScriptSignal>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
    definition: Res<RandomizerDefinition>,
    mut joining: Joining,
) {
    for FieldScriptSignal(signal) in signals.read() {
        // The GP exchange shows eight rows. The BP exchange shows five per page.
        let offers = match signal.id {
            GP_OFFERS => Some(3030..3038),
            BP_FIRST_PAGE => Some(3040..3045),
            BP_SECOND_PAGE => Some(3045..3050),
            _ => None,
        };
        if let Some(offers) = offers {
            session.state.seen_offers.extend(offers);
            if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
                error!("Randomizer save section: {failure:#}");
            }
            continue;
        }
        if signal.id == HIGHWIND_PARK_SIGNAL {
            match memory
                .memory
                .place_vehicle(&WorldVehicle::Highwind, &HIGHWIND_PARKING)
            {
                Ok(()) => info!("Randomizer parks the Highwind at the Midgar exit"),
                Err(failure) => error!("Highwind parking: {failure:#}"),
            }
            continue;
        }
        if signal.id == REST_PARTY_SIGNAL {
            memory.memory.rest_party();
            continue;
        }
        if signal.id == RETURN_PARTY_SIGNAL {
            memory.memory.return_party();
            continue;
        }
        // Stables and hint sites report through their own signals.
        if signal.id >= STABLE_SIGNAL_BASE {
            continue;
        }
        let location = u32::from(signal.id);
        if !session.state.checked.insert(location) {
            continue;
        }
        info!("Randomizer location {location} is checked");
        let item = session.state.placement.get(&location).and_then(|item| {
            definition
                .0
                .items
                .iter()
                .find(|candidate| candidate.id == *item)
        });
        if let Some(item) = item {
            info!("Randomizer location {location} gives {}", item.name);
            // Traps spring at delivery, which has the sound and battle access.
            if matches!(item.effect, Effect::Trap(_)) {
                session.pending.push_back(PendingItem {
                    item: item.id,
                    sender: None,
                    index: None,
                });
            } else if let Err(failure) = grant(
                &mut memory.memory,
                &mut session.state,
                &definition.0,
                item,
                &mut joining,
            ) {
                error!("Randomizer item {}: {failure:#}", item.name);
            }
        }
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Lists item keys that development tools send from outside the game.
///
/// The session sends them as [`ExternalItem`] once a session exists, from the
/// sender `Test`, and removes the resource.
#[derive(Resource, Debug, Clone)]
pub struct RandomizerTestItems(pub Vec<String>);

/// Lists item keys that development tools send once the first battle runs.
///
/// The session sends them as [`ExternalItem`] from the sender `Test` when the
/// battle is the active scene, and removes the resource; scene tests use it
/// for items that act in battle, such as traps.
#[derive(Resource, Debug, Clone)]
pub struct RandomizerBattleTestItems(pub Vec<String>);

/// Sends the battle test items once a battle is the active scene.
pub(crate) fn send_battle_test_items(
    mut commands: Commands,
    test: Option<Res<RandomizerBattleTestItems>>,
    stack: Res<State<SceneStack>>,
    definition: Res<RandomizerDefinition>,
    mut items: MessageWriter<ExternalItem>,
) {
    let Some(test) = test else {
        return;
    };
    if stack.get().active != Scene::Battle {
        return;
    }
    for key in &test.0 {
        match definition.0.items.iter().find(|item| item.key == *key) {
            Some(item) => {
                items.write(ExternalItem {
                    item: item.id,
                    sender: "Test".to_string(),
                    index: None,
                });
            }
            None => error!("Randomizer test item {key} is not defined"),
        }
    }
    commands.remove_resource::<RandomizerBattleTestItems>();
}

/// Sends the development test items once a session exists.
pub(crate) fn send_test_items(
    mut commands: Commands,
    test: Option<Res<RandomizerTestItems>>,
    definition: Res<RandomizerDefinition>,
    mut items: MessageWriter<ExternalItem>,
) {
    let Some(test) = test else {
        return;
    };
    for key in &test.0 {
        match definition.0.items.iter().find(|item| item.key == *key) {
            Some(item) => {
                items.write(ExternalItem {
                    item: item.id,
                    sender: "Test".to_string(),
                    index: None,
                });
            }
            None => error!("Randomizer test item {key} is not defined"),
        }
    }
    commands.remove_resource::<RandomizerTestItems>();
}

/// Queues the items that arrive from outside the game.
pub(crate) fn queue_external_items(
    mut items: MessageReader<ExternalItem>,
    mut session: ResMut<RandomizerSession>,
) {
    session
        .pending
        .extend(items.read().map(|external| PendingItem {
            item: external.item,
            sender: Some(external.sender.clone()),
            index: external.index,
        }));
}

/// Grants the queued items.
///
/// Runs while a session exists; delivers only while the field or the world
/// map is the active scene, so no battle or menu holds the memory. Traps
/// spring in every scene. The
/// received index of the save advances only here, so a save never counts an
/// Archipelago item that it does not hold. A vehicle
/// that arrives on the world map appears at the next world map entry. Items
/// from outside the game show in the reception overlay.
pub(crate) fn deliver_items(
    stack: Res<State<SceneStack>>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
    definition: Res<RandomizerDefinition>,
    mut received: MessageWriter<ItemReceived>,
    mut joining: Joining,
    (mut sounds, mut siren, mut battle, mut reverse): (
        MessageWriter<PlaySound>,
        ResMut<TrapSiren>,
        MessageWriter<BattleStatusRequest>,
        ResMut<ReverseControls>,
    ),
) {
    if session.pending.is_empty() {
        return;
    }
    let scene = &stack.get().active;
    let delivers = matches!(scene, Scene::Field | Scene::World);
    let session = &mut *session;
    // Traps spring at once, also in a battle or a menu; other items wait for
    // the field or the world map.
    let is_trap = |pending: &PendingItem| {
        definition
            .0
            .items
            .iter()
            .any(|item| item.id == pending.item && matches!(item.effect, Effect::Trap(_)))
    };
    let (now, later): (VecDeque<PendingItem>, VecDeque<PendingItem>) = session
        .pending
        .drain(..)
        .partition(|pending| delivers || is_trap(pending));
    session.pending = later;
    if now.is_empty() {
        return;
    }
    for pending in now {
        // The index advances also for an item that fails, so the client does
        // not queue it again on every frame.
        if let Some(received) = pending.index {
            if received.index >= session.state.received {
                session.state.received = received.index + 1;
                if received.from_check {
                    session.state.received_checks += 1;
                }
            }
        }
        let Some(item) = definition
            .0
            .items
            .iter()
            .find(|item| item.id == pending.item)
        else {
            error!("Randomizer item {} is not defined", pending.item);
            continue;
        };
        // Archipelago includes locally granted area keys in its starting
        // inventory. Acknowledge the index above without a second grant.
        if pending.index.is_some_and(|received| !received.from_check)
            && session.state.open_keys.contains(&item.key)
            && session.state.owned.contains_key(&item.id)
        {
            continue;
        }
        match &pending.sender {
            Some(sender) => info!("Randomizer receives {} from {sender}", item.name),
            None => info!("Randomizer delivers {}", item.name),
        }
        if let Effect::Trap(trap) = &item.effect {
            spring(
                trap,
                &mut memory.memory,
                *scene == Scene::Battle,
                &mut joining.random.rng,
                &mut sounds,
                &mut siren,
                &mut battle,
                (&mut session.state.waiting_traps, &mut reverse),
            );
        } else if let Err(failure) = grant(
            &mut memory.memory,
            &mut session.state,
            &definition.0,
            item,
            &mut joining,
        ) {
            error!("Randomizer item {}: {failure:#}", item.name);
        }
        if let Some(sender) = pending.sender {
            received.write(ItemReceived {
                name: item.name.clone(),
                sender,
            });
        }
    }
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
}

/// Holds what a delivery needs besides the session: the catalogs of the join
/// rule, the application generator and the active language.
#[derive(SystemParam)]
pub(crate) struct Joining<'w> {
    /// Item and growth catalogs; absent until the game data loads.
    catalogs: Option<(Res<'w, ItemCatalog>, Res<'w, GrowthCatalog>)>,
    /// Application generator for trap draws and the AP of granted materia.
    random: ResMut<'w, GameRandom>,
    /// Active language, for the default names of joining characters.
    localization: Res<'w, Localization>,
}

/// Returns the character of a character item.
pub(crate) fn character_id(character: &Character) -> CharacterId {
    match character {
        Character::Cloud => CharacterId::Cloud,
        Character::Barret => CharacterId::Barret,
        Character::Tifa => CharacterId::Tifa,
        Character::Aerith => CharacterId::Aeris,
        Character::RedXiii => CharacterId::RedXIII,
        Character::Yuffie => CharacterId::Yuffie,
        Character::CaitSith => CharacterId::CaitSith,
        Character::Vincent => CharacterId::Vincent,
        Character::Cid => CharacterId::Cid,
        Character::Sephiroth => CharacterId::Sephiroth,
    }
}

/// Mesh edge length in world units.
const MESH: i32 = 0x2000;

/// Returns the world map position of a vehicle item in the game of `state`.
///
/// The definition holds the positions per start location. The height is 0;
/// the world map places the vehicle on the terrain.
fn vehicle_placement(
    definition: &Definition,
    state: &SaveState,
    vehicle: &Vehicle,
) -> Result<VehiclePlacement> {
    let place = vehicle_place(definition, vehicle, &state.start)
        .with_context(|| format!("the {vehicle:?} has no world map position"))?;
    let [mesh_x, mesh_z] = place.mesh;
    let [local_x, local_z] = place.local;
    Ok(VehiclePlacement {
        x: mesh_x * MESH + local_x,
        y: 0,
        z: mesh_z * MESH + local_z,
        heading: place.heading,
    })
}

/// Places the owned vehicles that have no world map position at their start
/// positions.
///
/// Runs in `Last` before the world map accepts an arrival, which reads the
/// positions. Saves of version 0.1.2 and earlier can hold an owned vehicle at
/// the world origin, where the player cannot reach it.
pub(crate) fn repair_vehicles(
    session: Res<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    mut memory: ResMut<GameMemory>,
) {
    for item in &definition.0.items {
        let Effect::Vehicle(vehicle) = &item.effect else {
            continue;
        };
        if session.state.owned.get(&item.id).copied().unwrap_or(0) == 0 {
            continue;
        }
        let world = world_vehicle(vehicle);
        match memory.memory.has_world_position(world.model()) {
            Ok(true) => {}
            Ok(false) => {
                let placed = vehicle_placement(&definition.0, &session.state, vehicle)
                    .and_then(|placement| memory.memory.place_vehicle(&world, &placement));
                match placed {
                    Ok(()) => info!("{} had no world position; placed at its start", item.name),
                    Err(failure) => error!("{} placement: {failure:#}", item.name),
                }
            }
            Err(failure) => error!("{} position: {failure:#}", item.name),
        }
    }
}

/// Returns the world map vehicle of a vehicle item.
fn world_vehicle(vehicle: &Vehicle) -> WorldVehicle {
    match vehicle {
        Vehicle::Highwind => WorldVehicle::Highwind,
        Vehicle::Buggy => WorldVehicle::Buggy,
        Vehicle::TinyBronco => WorldVehicle::TinyBronco,
        Vehicle::Submarine => WorldVehicle::Submarine,
    }
}

/// Applies the effect of a received item to the game memory and the save state.
///
/// A character that joins takes the first free party slot. A full party
/// stays as it is. Its limit items that arrived before the join teach their
/// limits again after it, so the save state counts the limit items.
fn grant(
    memory: &mut FF7Memory,
    state: &mut SaveState,
    definition: &Definition,
    item: &Item,
    joining: &mut Joining,
) -> Result<()> {
    let rules = JoinRules::of(definition, state);
    let (catalog, growth) = joining
        .catalogs
        .as_ref()
        .map(|(items, growth)| (&**items, &**growth))
        .context("the item and growth catalogs are not loaded")?;
    match &item.effect {
        Effect::Item(id) => {
            memory.add_item(*id, 1);
            // Rules count received items, also after a trade or a feed
            // used them up.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::ItemPack(pack) => {
            memory.add_item(pack.item, pack.amount);
            // Rules count received packs, also after the climb used them up.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Materia(id) => {
            let id = MateriaId::new(*id).context("materia id")?;
            let materia = granted_materia(catalog, &rules, &id, &mut joining.random.rng)?;
            if !memory.add_materia(materia) {
                error!("The materia stock is full; {} is lost", item.name);
            }
            // Rules and goal queries count received materia, also after the
            // player sold it.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Equipment(key) => {
            let definition = catalog
                .extended_equipment_by_key(key)
                .with_context(|| format!("extended equipment {key} is unknown"))?;
            memory.add_equipment_items(&definition.id, 1);
            // Rules count received equipment, also after the player equipped it.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Gil(amount) => memory.add_gil(*amount),
        Effect::Gp(amount) => {
            let gp = memory.read_u16(&BankId::Bank2U16, u16::from(GP_ADDRESS));
            memory.write_u16(
                &BankId::Bank2U16,
                GP_ADDRESS,
                gp.saturating_add(*amount).min(MAX_GP),
            );
        }
        Effect::KeyItem(bit) => {
            let key_item = KeyItemId::new(*bit).context("key item bit")?;
            memory.set_key_item(&key_item, true);
        }
        Effect::Character(character) => {
            let character = character_id(character);
            // A character of the start roster is available already; Archipelago
            // sends its item as a starting item.
            if !memory.is_character_available(&character) {
                join_character(
                    memory,
                    (catalog, growth),
                    &rules,
                    &character,
                    &joining.localization,
                )?;
                // The character takes the first free party slot, so a party
                // of fewer than three fills up without the PHS.
                let mut members = memory.phs_party();
                if let Some(slot) = members
                    .iter_mut()
                    .find(|member| matches!(member, CharacterId::None))
                {
                    *slot = character;
                    memory.set_phs_party(members);
                }
                // The join forgets every limit, also those of limit items
                // that arrived before it, so the owned limit items of the
                // character teach their limits again.
                for limit_item in &definition.items {
                    let count = state.owned.get(&limit_item.id).copied().unwrap_or(0);
                    match &limit_item.effect {
                        Effect::Limit(limit)
                            if count > 0 && character_id(&limit.character) == character =>
                        {
                            grant_limit(memory, &character, limit)?
                        }
                        Effect::ProgressiveLimit(owner) if character_id(owner) == character => {
                            for _ in 0..count {
                                grant_progressive_limit(memory, catalog, &character)?;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Effect::EnemySkill(index) => {
            ensure!(*index < 24, "invalid Enemy Skill index {index}");
            state.enemy_skill_bits |= 1 << index;
            memory.teach_enemy_skills(EnemySkillSet::from_raw(state.enemy_skill_bits));
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Limit(limit) => {
            grant_limit(memory, &character_id(&limit.character), limit)?;
            // A later join of the character teaches it again.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::ProgressiveLimit(character) => {
            grant_progressive_limit(memory, catalog, &character_id(character))?;
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Vehicle(vehicle) => {
            let world = world_vehicle(vehicle);
            memory.give_vehicle(&world);
            memory.place_vehicle(&world, &vehicle_placement(definition, state, vehicle)?)?;
            // The key item menu and the rules count owned vehicles.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        // Traps spring in the delivery, which knows the scene.
        Effect::Trap(_) => {}
        // The stables patch places the chocobo on the next farm visit.
        Effect::ProgressiveChocobo => {
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Flag(flag) => {
            let bank = start::bank_id(flag.bank)?;
            let value = memory.read_u8(&bank, flag.address);
            memory.write_u8(&bank, flag.address, value | (1 << flag.bit));
            // The key item menu lists owned flag items.
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
        Effect::Key(_) | Effect::Goal(_) | Effect::Counted(_) => {
            *state.owned.entry(item.id).or_insert(0) += 1;
        }
    }
    Ok(())
}
