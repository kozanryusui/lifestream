//! Spawns Diamond WEAPON once the player owns every placed Huge Materia, and
//! holds Ultimate WEAPON back until Diamond WEAPON is won. Ruby WEAPON
//! appears when Ultimate WEAPON's crash scene ends. Also gives Ultimate
//! WEAPON its starting HP and leaves out its flight over the world map
//! ([`prepare_ultimate_weapon`]).
//!
//! Ultimate WEAPON spawns from game moment 1580 in the original, so the
//! randomizer moment would show it from the start, and an early Highwind
//! could lead to its drop. [`sync_weapon_spawns`] keeps it in
//! [`WorldModelSpawns`] until the boss location of Diamond WEAPON is won.
//!
//! The original raises Diamond WEAPON in a Highwind scene and lets him walk
//! from the sea to Midgar. Randomizer games skip both: [`sync_diamond_weapon`]
//! sets the world flags of a Diamond WEAPON that rose, walked and arrived,
//! and saves his position at the end of the walk, once the player owns as
//! many Huge Materia items as the game places (at most 4). The world map
//! shows him there from its next start. His contact clears the spawn flag
//! before the fight in `fr_e` (`fr_e.fpatch`), so he never comes back; a
//! flag of the randomizer keeps this module from spawning him again.
//!
//! | Flag | Meaning |
//! | --- | --- |
//! | `Bank4U8[82]` bit 3 | Spawned; the only spawn test of the world map |
//! | `Bank4U8[132]` bits 5 to 7 | Risen, walk started, walk sound played |
//! | `Bank4U8[133]` bit 0 | Arrived; the world script stops his walk |
//! | `Bank4U8[133]` bit 1 | Touched; keeps the Diamond music state off the world map |
//! | `Bank4U8[133]` bit 4 | Highwind boarding scene of Diamond WEAPON done |
//! | `Bank4U8[134]` bit 3 | First fight with Ultimate WEAPON started |
//! | `Bank4U8[144..146]` | Walk counter, 4037 at the end of the walk |
//! | `Bank5U8[191]` bit 5 | Randomizer: spawned once |

use crate::ending::{ULTIMATE_DEFEATED, ULTIMATE_LAST_FIGHT, WEAPON_FLAGS};
use crate::goal::{huge_materia_placed, owned_items, session_options};
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChanges, Local, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_state::{BankId, FF7Memory, VehiclePlacement};
use lifestream_worldmap::{WorldModel, WorldModelSpawns};
use log::{error, info};

/// Key of the boss location of Diamond WEAPON.
const DIAMOND_WEAPON_LOCATION: &str = "boss_diamond_weapon";

/// World model id of Diamond WEAPON.
const DIAMOND_WEAPON_MODEL: u8 = 10;

/// End of the walk of Diamond WEAPON in front of Midgar, in world units: mesh
/// (22, 14), local (4831, 1323), so x = 22 * 8192 + 4831 and z = 14 * 8192 +
/// 1323. No script stores it; it follows from the walk of his world script
/// (the start at mesh (20, 11), local (4249, 2373), and the speed and facing
/// per walk tick) from a counter of about 250 when he starts walking. His
/// facing there is 11 of 256 steps, native 11 * 16.
const DIAMOND_WEAPON_END: VehiclePlacement = VehiclePlacement {
    x: 185_055,
    y: 0,
    z: 116_011,
    heading: 176,
};

/// Addresses in bank 1 and starting values of the HP that Ultimate WEAPON
/// carries from fight to fight: 100000, highest byte first.
const ULTIMATE_HP_BYTES: [(u8, u8); 3] = [(91, 0x01), (92, 0x86), (93, 0xA0)];

/// Address in bank 4 and bit that the world script sets at the first contact
/// with Ultimate WEAPON.
const ULTIMATE_CONTACT: (u8, u8) = (134, 1 << 3);

/// Walk counter at the end of the walk; the world script holds it there.
const WALK_END: u16 = 4037;

/// Sets the world flags and the position of Diamond WEAPON once the player
/// owns every placed Huge Materia.
///
/// Runs every frame and acts when the session changes, such as when a Huge
/// Materia arrives, and on the first frame of a session.
pub(crate) fn sync_diamond_weapon(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Option<ResMut<GameMemory>>,
    mut checked: Local<bool>,
) {
    let (Some(session), Some(mut memory)) = (session, memory) else {
        *checked = false;
        return;
    };
    if *checked && !session.is_changed() {
        return;
    }
    *checked = true;
    let memory = &mut memory.memory;
    if memory.read_u8(&BankId::Bank5U8, 191) & 0x20 != 0 {
        return;
    }
    let logic = match Logic::new(&definition.0) {
        Ok(logic) => logic,
        Err(failure) => {
            error!("Randomizer rules: {failure:#}");
            return;
        }
    };
    let placed = huge_materia_placed(&logic, &session_options(&logic, &session));
    let owned = owned_items(&definition.0, &session, memory)
        .get("huge_materia")
        .copied()
        .unwrap_or(0);
    if owned < placed {
        return;
    }
    if let Err(failure) = memory.place_extra_world_model(DIAMOND_WEAPON_MODEL, &DIAMOND_WEAPON_END)
    {
        error!("Diamond WEAPON placement: {failure:#}");
        return;
    }
    let set = |memory: &mut FF7Memory, address: u8, bits: u8| {
        let value = memory.read_u8(&BankId::Bank4U8, address);
        memory.write_u8(&BankId::Bank4U8, address, value | bits);
    };
    set(memory, 82, 0x08);
    set(memory, 132, 0xE0);
    set(memory, 133, 0x13);
    let [low, high] = WALK_END.to_le_bytes();
    memory.write_u8(&BankId::Bank4U8, 144, low);
    memory.write_u8(&BankId::Bank4U8, 145, high);
    let spawned = memory.read_u8(&BankId::Bank5U8, 191) | 0x20;
    memory.write_u8(&BankId::Bank5U8, 191, spawned);
    info!("Diamond WEAPON spawned with {owned} of {placed} Huge Materia");
}

/// Places a spawned Diamond WEAPON without a world map position in front of
/// Midgar.
///
/// Runs in `Last` before the world map accepts an arrival. Saves of version
/// 0.1.2 and earlier can hold him at the world origin; [`sync_diamond_weapon`]
/// places him only once.
pub(crate) fn repair_diamond_weapon(mut memory: ResMut<GameMemory>) {
    let memory = &mut memory.memory;
    let spawned = memory.read_u8(&BankId::Bank4U8, 82) & 0x08 != 0
        && memory.read_u8(&BankId::Bank5U8, 191) & 0x20 != 0;
    if !spawned {
        return;
    }
    match memory.has_world_position(DIAMOND_WEAPON_MODEL) {
        Ok(true) => {}
        Ok(false) => {
            match memory.place_extra_world_model(DIAMOND_WEAPON_MODEL, &DIAMOND_WEAPON_END) {
                Ok(()) => info!("Diamond WEAPON had no world position; placed at Midgar"),
                Err(failure) => error!("Diamond WEAPON placement: {failure:#}"),
            }
        }
        Err(failure) => error!("Diamond WEAPON position: {failure:#}"),
    }
}

/// Delays Ultimate WEAPON until Diamond WEAPON falls and enables Ruby WEAPON
/// when Ultimate WEAPON's crash scene ends.
///
/// Runs every frame in `Last`, after the session follows the memory and
/// before world entry. Games without a session use the original spawn rules.
pub(crate) fn sync_weapon_spawns(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut spawns: ResMut<WorldModelSpawns>,
) {
    let held = session.as_ref().is_some_and(|session| {
        !definition
            .0
            .locations
            .iter()
            .filter(|location| location.key == DIAMOND_WEAPON_LOCATION)
            .any(|location| {
                // The boss shuffle can place another boss at the Diamond WEAPON site.
                let state = &session.state;
                let boss = state.boss_map.get(&location.id).unwrap_or(&location.id);
                state.defeated.contains(boss)
            })
    });
    let models = if held {
        vec![WorldModel::UltimaWeapon]
    } else {
        Vec::new()
    };
    if spawns.withheld != models {
        info!("Randomizer holds back the world models {models:?}");
        spawns.withheld = models;
    }
    if spawns.immediate_ruby != session.is_some() {
        spawns.immediate_ruby = session.is_some();
    }
}

/// Gives Ultimate WEAPON its starting HP while its carried HP is 0, and opens
/// the last fight once the first one started.
///
/// The battle scripts carry the HP in the save. The original sets it in the
/// fight in Mideel, which a randomizer game does not have. At 0 HP it would
/// flee from the first hit and never die in the last fight. An undefeated
/// Ultimate WEAPON has HP above 0 in every other case, so this also repairs
/// older saves.
///
/// The original opens the last fight at 20000 HP or less, after several fights
/// between flights over the world map. Here it goes to the place of the last
/// fight right after the first one and keeps its remaining HP. It never flees
/// from the last fight.
///
/// Runs only with an arrival on the world map: the battle scripts of Bizarro
/// and Safer Sephiroth use the HP bytes during their fights.
pub(crate) fn prepare_ultimate_weapon(mut memory: ResMut<GameMemory>) {
    let bank = BankId::Bank1U8;
    let flags = memory.memory.read_u8(&bank, WEAPON_FLAGS);
    if flags & ULTIMATE_DEFEATED != 0 {
        return;
    }
    if ULTIMATE_HP_BYTES
        .iter()
        .all(|(address, _)| memory.memory.read_u8(&bank, *address) == 0)
    {
        info!("Randomizer sets the starting HP of Ultimate WEAPON");
        for (address, value) in ULTIMATE_HP_BYTES {
            memory.memory.write_u8(&bank, address, value);
        }
    }
    let (address, contact) = ULTIMATE_CONTACT;
    let met = memory.memory.read_u8(&BankId::Bank4U8, address) & contact != 0;
    if met && flags & ULTIMATE_LAST_FIGHT == 0 {
        info!("Randomizer opens the last fight with Ultimate WEAPON");
        memory
            .memory
            .write_u8(&bank, WEAPON_FLAGS, flags | ULTIMATE_LAST_FIGHT);
    }
}
