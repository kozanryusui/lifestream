//! Redirects world map entrances in randomizer games.
//!
//! While a session runs, [`WorldDestinationOverrides`] sends the desert
//! entrance of the Corel Prison (destination 16) into the prison yard
//! (`jail2`) instead of the desert (`desert2`). The `jail2` patch adds the
//! way back to the world map. The Rocket Town entrance (destination 20) leads
//! to the town before the launch (`rckt`) at every game moment; the original
//! selects the town after the launch (`rckt2`) from game moment 1308, which
//! has no way to the launching pad. The field patches of the houses lead
//! back to `rckt` as well. The Mideel entrance (destination 11) leads to
//! the intact town (`itown1a`); the original selects the destroyed town
//! (`itown1b`) from game moment 1197. [`WorldBaseTerrainBlocks`] keeps the
//! intact terrain of the town, which terrain stage 3 replaces, and of the
//! Temple of the Ancients, which terrain stage 1 replaces with the hole the
//! temple leaves.
//!
//! The original starts the Midgar Raid when the Highwind comes within 256 of
//! zone 9 (Midgar) at game moment 1596. While a session runs,
//! [`WorldZoneEntrances`] requests that destination (52) at every game moment,
//! and the override sends it to the deck of the Highwind (`fship_12`), where
//! the jump into Midgar starts. The Midgar Key locks the destination.
//!
//! The Northern Crater has two ways into the Northern Cave, both to the drop
//! into `las0_4` where the slide of `las0_3` ends: the Highwind landing
//! (destination 59) and, new in randomizer games, a ridden black or gold
//! chocobo that comes close to the crater centre (zone 14) through the
//! forest ring of the crater floor (destination 35, which no script
//! requests). The two arrivals lie one unit apart, so the `las0_4` patch
//! tells them apart and sends the party back to the world map on the
//! vehicle it came with: the Highwind boards at arrival 59; the chocobo
//! returns with arrival 53, and a rider entrance with that number puts the
//! party back on the chocobo where it stood when it entered.
//!
//! With the entrance shuffle on, [`WorldEntranceShuffle`] holds the map of
//! the session. The world scripts of North Corel (mesh (13, 15)) and Wutai
//! (mesh (4, 10)) select their second entrance by game state; the shuffle
//! takes that selection from the same state, so a trigger that leads to
//! either town enters it as the town's own trigger would. The other
//! shuffled areas use their first entrance, or an override that replaces
//! both.
//!
//! The world scripts of Junon and Costa del Sol accept the Buggy. While a
//! session runs, [`WorldEntranceRiders`] closes both to it, as the logic
//! takes the party in on foot only.
//!
//! The world script of the prison entrance accepts only the Buggy. While a
//! session runs, [`WorldEntranceRiders`] opens it to the gold chocobo too,
//! which crosses the sea and the Gold Saucer desert. The arrival back from `jail2`
//! puts a party that came on the gold chocobo back on it. Without a session,
//! both resources are empty.
//!
//! [`record_found_entrances`] keeps the shuffled triggers that the party
//! tried to enter in the save section, for the tracker.

use crate::session::RandomizerSession;
use crate::SAVE_SECTION;

use bevy::prelude::{DetectChangesMut, MessageReader, Res, ResMut};
use lifestream_app::game::entrance::{WorldEntranceChecked, WorldEntranceShuffle};
use lifestream_app::game::GameMemory;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_formats::world::{FieldEntrySelection, WorldFieldDestination, WorldFieldPlacement};
use lifestream_state::{BankId, FF7Memory};
use lifestream_vm_world::host::presentation::environment::ChocoboColor;
use lifestream_worldmap::{
    Remount, RiderEntrance, WorldBaseTerrainBlocks, WorldDestinationOverrides, WorldEntranceRiders,
    WorldModel, WorldZoneEntrances, ZoneEntrance,
};
use log::error;
use std::collections::{BTreeMap, BTreeSet};

/// Trigger destinations of Junon (7) and Costa del Sol (13). Their scripts
/// accept the Buggy, but the logic takes the party in on foot only: the
/// Buggy has no logic way to Junon, and an entrance shuffle may lead the
/// triggers into other areas, whose exits do not board the Buggy.
const FOOT_ONLY_TRIGGERS: [u8; 2] = [7, 13];

/// World map destination of the desert entrance that the Buggy reaches.
const PRISON_DESTINATION: u8 = 16;

/// Field request code of the desert entrance: destination 16 in the high
/// byte and entrance 0 in the low byte, as the mesh (14, 18) script writes it.
const PRISON_REQUEST: u16 = (PRISON_DESTINATION as u16) << 8;

/// Mesh of the desert entrance: column 14, row 18.
const PRISON_MESH: (u8, u8) = (14, 18);

/// Facing at the prison arrival in 256 steps per turn: 64 faces right on
/// the screen, into the yard and away from the exit line.
const PRISON_FACING: u8 = 64;

/// Arrival at the left edge of `jail2` (map id 473), level with the door of
/// the Shin-Ra trailer, in field units. The exit line lies about 90 units to
/// the left.
const PRISON_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: -1060,
    y: -900,
    triangle: 335,
    field: 473,
    facing: PRISON_FACING,
    // Stock records repeat the facing byte.
    unused: [PRISON_FACING; 3],
};

/// World map destination of Rocket Town.
const ROCKET_TOWN_DESTINATION: u8 = 20;

/// Arrival at the town entrance of `rckt` (map id 557) in field units, where
/// the original places the party below game moment 1308. The facing of 140
/// of 256 steps looks into the town.
const ROCKET_TOWN_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: 24,
    y: -794,
    triangle: 2,
    field: 557,
    facing: 140,
    // Stock records repeat the facing byte.
    unused: [140; 3],
};

/// Field destination of the Mideel entrance at mesh (26, 24).
const MIDEEL_DESTINATION: u8 = 11;

/// Arrival in `itown1a` (map id 712) in field units, the placement of the
/// original before game moment 1197. The facing of 128 of 256 steps looks
/// into the town.
const MIDEEL_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: -64,
    y: -2420,
    triangle: 67,
    field: 712,
    facing: 128,
    // Stock records repeat the facing byte.
    unused: [128; 3],
};

/// Surface block of Mideel: column 6 and row 6 hold mesh (26, 24).
const MIDEEL_BLOCK: (u8, u8) = (6, 6);

/// Surface block of the Temple of the Ancients: column 5 and row 5 hold
/// mesh (20, 22).
const TEMPLE_BLOCK: (u8, u8) = (5, 5);

/// Field destination of the Highwind over Midgar.
const RAID_DESTINATION: u8 = 52;

/// Field request code of the raid: destination 52 in the high byte and
/// entrance 0 in the low byte, as the Highwind script writes it.
const RAID_REQUEST: u16 = (RAID_DESTINATION as u16) << 8;

/// Script zone of Midgar, which the Highwind script measures the distance to.
const MIDGAR_ZONE: u8 = 9;

/// Largest zone distance of the raid start, as the Highwind script tests it.
const RAID_DISTANCE: i32 = 256;

/// Arrival on the deck of the Highwind, `fship_12` (map id 67), in field
/// units, where `fship_42` places the party before the jump. The facing of
/// 192 of 256 steps looks along the deck.
const RAID_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: -139,
    y: -1127,
    triangle: 24,
    field: 67,
    facing: 192,
    // Stock records repeat the facing byte.
    unused: [192; 3],
};

/// Field destination of the Highwind landing in the Northern Crater.
const CRATER_HIGHWIND_DESTINATION: u8 = 59;

/// Field destination of the chocobo entrance of the Northern Crater: the
/// second `yougan` destination, which no world script or field requests.
const CRATER_CHOCOBO_DESTINATION: u8 = 35;

/// Field request code of the chocobo entrance: destination 35 in the high
/// byte and entrance 0 in the low byte.
const CRATER_CHOCOBO_REQUEST: u16 = (CRATER_CHOCOBO_DESTINATION as u16) << 8;

/// Script zone of the Northern Crater centre.
const CRATER_ZONE: u8 = 14;

/// Largest zone distance of the chocobo entrance. The zone distance adds
/// the height above the zone to the ground distance: a chocobo reaches the
/// forest ring of the crater floor from about 140 on the ground, 15 to 115
/// (500 to 3600 world units) above the zone, so 270 holds the inner part of
/// the forest ring all around.
const CRATER_DISTANCE: i32 = 270;

/// World arrival at the position where the world map was left, as the
/// return from `fr_e` uses it.
const SAVED_POSITION_ARRIVAL: u16 = 53;

/// Mesh of the crater centre: column 16, row 4. Its mesh event 4 triangles
/// are the impassable centre (terrain 27), so the remount entry below never
/// fires as an entrance.
const CRATER_MESH: (u8, u8) = (16, 4);

/// Drop into `las0_4` (map id 747) in field units, where the slide of
/// `las0_3` ends; the field plays the drop from above. The facing of 212 of
/// 256 steps looks into the cave.
const CRATER_HIGHWIND_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: 353,
    y: 975,
    triangle: 160,
    field: 747,
    facing: 212,
    // Stock records repeat the facing byte.
    unused: [212; 3],
};

/// Drop into `las0_4` for the chocobo entrance: one unit to the right of
/// [`CRATER_HIGHWIND_ARRIVAL`], which the `las0_4` patch reads to choose the
/// way back.
const CRATER_CHOCOBO_ARRIVAL: WorldFieldPlacement = WorldFieldPlacement {
    x: 354,
    ..CRATER_HIGHWIND_ARRIVAL
};

/// World map destination of North Corel.
const NORTH_COREL_DESTINATION: u8 = 15;

/// World map destination of Wutai.
const WUTAI_DESTINATION: u8 = 23;

/// Game moment from which the Wutai trigger always selects its first
/// entrance, as the mesh (4, 10) script tests it.
const WUTAI_LATE_MOMENT: u16 = 1602;

/// Returns the entrances that the world scripts of North Corel and Wutai
/// select at the state of `memory`.
///
/// | Area | Second entrance when |
/// | --- | --- |
/// | North Corel (15) | `bank5[145]` bit 2 |
/// | Wutai (23) | game moment below 1602, `bank2[207]` bit 0 set, bits 5 and 6 clear |
fn area_selections(memory: &FF7Memory) -> BTreeMap<u8, FieldEntrySelection> {
    let selection = |second: bool| {
        if second {
            FieldEntrySelection::Second
        } else {
            FieldEntrySelection::First
        }
    };
    let north_corel = memory.read_u8(&BankId::Bank5U8, 145) & 0x04 != 0;
    let wutai = memory.read_u8(&BankId::Bank2U8, 207);
    let chase = memory.game_moment() < WUTAI_LATE_MOMENT
        && wutai & 0x01 != 0
        && wutai & 0x20 == 0
        && wutai & 0x40 == 0;
    BTreeMap::from([
        (NORTH_COREL_DESTINATION, selection(north_corel)),
        (WUTAI_DESTINATION, selection(chase)),
    ])
}

/// Writes the entrance overrides, rider and zone entrances, base terrain
/// blocks and entrance shuffle of the session.
///
/// Runs every frame. The world map reads the entrances before its next
/// script pass and the terrain blocks at the next world entry.
pub(crate) fn sync_world_entrances(
    session: Option<Res<RandomizerSession>>,
    overrides: Option<ResMut<WorldDestinationOverrides>>,
    riders: Option<ResMut<WorldEntranceRiders>>,
    base_blocks: Option<ResMut<WorldBaseTerrainBlocks>>,
    zones: Option<ResMut<WorldZoneEntrances>>,
    (shuffle, memory): (
        Option<ResMut<WorldEntranceShuffle>>,
        Option<Res<GameMemory>>,
    ),
) {
    let (Some(mut overrides), Some(mut riders), Some(mut base_blocks), Some(mut zones)) =
        (overrides, riders, base_blocks, zones)
    else {
        return;
    };
    let mut placements = BTreeMap::new();
    let mut entrances = Vec::new();
    let mut blocks = Vec::new();
    let mut zone_entrances = Vec::new();
    if session.is_some() {
        placements.insert(RAID_DESTINATION, RAID_ARRIVAL);
        match WorldFieldDestination::try_from(RAID_REQUEST) {
            Ok(destination) => zone_entrances.push(ZoneEntrance {
                model: WorldModel::Highwind,
                zone: MIDGAR_ZONE,
                distance: RAID_DISTANCE,
                destination,
                solid: false,
            }),
            Err(error) => error!("Randomizer Midgar Raid entrance is invalid: {error:#}"),
        }
        placements.insert(MIDEEL_DESTINATION, MIDEEL_ARRIVAL);
        blocks.extend([MIDEEL_BLOCK, TEMPLE_BLOCK]);
        placements.insert(PRISON_DESTINATION, PRISON_ARRIVAL);
        placements.insert(ROCKET_TOWN_DESTINATION, ROCKET_TOWN_ARRIVAL);
        placements.insert(CRATER_HIGHWIND_DESTINATION, CRATER_HIGHWIND_ARRIVAL);
        placements.insert(CRATER_CHOCOBO_DESTINATION, CRATER_CHOCOBO_ARRIVAL);
        match WorldFieldDestination::try_from(CRATER_CHOCOBO_REQUEST) {
            Ok(destination) => zone_entrances.push(ZoneEntrance {
                model: WorldModel::RiddenChocobo,
                zone: CRATER_ZONE,
                distance: CRATER_DISTANCE,
                destination,
                solid: true,
            }),
            Err(error) => error!("Randomizer crater entrance is invalid: {error:#}"),
        }
        match WorldFieldDestination::try_from(SAVED_POSITION_ARRIVAL << 8) {
            Ok(destination) => entrances.push(RiderEntrance {
                mesh_x: CRATER_MESH.0,
                mesh_z: CRATER_MESH.1,
                special: TriangleSpecial::MeshEvent4,
                destination,
                colors: vec![ChocoboColor::Black, ChocoboColor::Gold],
                remount: Remount::AtChocobo,
            }),
            Err(error) => error!("Randomizer crater remount is invalid: {error:#}"),
        }
        match WorldFieldDestination::try_from(PRISON_REQUEST) {
            Ok(destination) => entrances.push(RiderEntrance {
                mesh_x: PRISON_MESH.0,
                mesh_z: PRISON_MESH.1,
                // The entrance triangles of the mesh carry mesh event 4.
                special: TriangleSpecial::MeshEvent4,
                destination,
                colors: vec![ChocoboColor::Gold],
                remount: Remount::AtArrival,
            }),
            Err(error) => error!("Randomizer prison rider entrance is invalid: {error:#}"),
        }
    }
    if let Some(mut shuffle) = shuffle {
        let areas = session
            .as_ref()
            .map(|session| session.state.entrance_map.clone())
            .unwrap_or_default();
        let selections = match &memory {
            Some(memory) if !areas.is_empty() => area_selections(&memory.memory),
            _ => BTreeMap::new(),
        };
        shuffle.set_if_neq(WorldEntranceShuffle { areas, selections });
    }
    overrides.set_if_neq(WorldDestinationOverrides { placements });
    let foot_only = if session.is_some() {
        BTreeSet::from(FOOT_ONLY_TRIGGERS)
    } else {
        BTreeSet::new()
    };
    riders.set_if_neq(WorldEntranceRiders {
        entrances,
        foot_only,
    });
    base_blocks.set_if_neq(WorldBaseTerrainBlocks { blocks });
    zones.set_if_neq(WorldZoneEntrances {
        entrances: zone_entrances,
    });
}

/// Records the shuffled world map entrances that the party tried to enter.
///
/// Runs while a session exists. Triggers outside the shuffle map do not
/// show on the tracker, so they are not recorded.
pub(crate) fn record_found_entrances(
    mut checked: MessageReader<WorldEntranceChecked>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
) {
    for WorldEntranceChecked { trigger } in checked.read() {
        let state = &mut session.state;
        if !state.entrance_map.contains_key(trigger) || !state.found_entrances.insert(*trigger) {
            continue;
        }
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}
