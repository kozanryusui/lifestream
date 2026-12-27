//! Locks and redirects world map entrances to fields.
//!
//! [`WorldDestinationOverrides`] replaces the field placement of a
//! destination: the entrance leads to the given field position instead of
//! the placement from `field.tbl`. Plugins fill it; the vanilla game leaves it
//! empty.
//!
//! [`WorldEntranceLocks`] lists the locked field destinations with the text of
//! their refusal. Plugins fill it; the vanilla game leaves it empty. When a
//! world script requests a locked destination, the world map does not leave
//! for the field: the player stays outside the entrance, and dialog slot 1
//! shows the text while player control pauses. OK closes the window and
//! gives control back. World scripts use dialog slot 0 only, so the refusal
//! window does not change their window settings.
//!
//! Mesh entrances request their destination once per entry; contact
//! entrances repeat the request every tick. A request of the destination
//! refused in the previous tick, or while the refusal window shows, opens no
//! window, so the text shows once per approach.
//!
//! [`WorldEntranceRiders`] adds mesh entrances for ridden chocobos of
//! selected colors and closes entrances to the Buggy. Plugins fill it; the
//! vanilla game leaves it empty. After
//! each script pass, the world VM host requests the destination of a rider
//! entrance when the special value below the chocobo changes to the entrance
//! value, as the scheduler does for mesh events. At world entry,
//! [`remount_rider`] puts a party that left on the chocobo back on it.
//!
//! [`WorldZoneEntrances`] adds entrances that a controlled model enters by
//! coming close to a script zone. Plugins fill it; the vanilla game leaves it
//! empty. After each script pass, the world VM host requests the destination
//! when the model comes within the entrance distance, once per approach. A
//! locked solid entrance also holds the model outside that distance.
//!
//! [`WorldCraterBarrier`] raises the barrier of the original over the Northern
//! Crater at a game moment at which the world scripts do not. The Highwind
//! bounces off it with the scripted event of the original.

use crate::audio::AudioCommand;
use crate::model::WorldModel;
use crate::session::WorldSimulation;
use crate::vehicles::RiderState;
use crate::vm::WorldRuntime;
use crate::WorldArrival;
use lifestream_ui::dialog::{DialogHost, DialogPhase};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_formats::world::{WorldFieldDestination, WorldFieldPlacement};
use lifestream_state::{BankId, FF7Memory};
use lifestream_types::{WindowId, WindowMode};
use lifestream_vm_world::host::presentation::{environment::ChocoboColor, MusicSelection};
use log::info;
use std::collections::{BTreeMap, BTreeSet};

/// Dialog slot of the refusal window; world scripts use slot 0 only.
const REFUSAL_WINDOW: WindowId = WindowId::SECOND;

/// Geometry of the refusal window in logical UI pixels: x, y, width and height.
///
/// A one-line window is 25 pixels high: 16 pixels of text plus the borders.
const REFUSAL_BOUNDS: (i16, i16, u16, u16) = (16, 16, 288, 25);

/// Raises the barrier over the Northern Crater.
///
/// Plugins write it at any time; the world map reads it before each script
/// pass. While it holds a text, the barrier model stands over the crater, and
/// the Highwind bounces off as before game moment 1580 of the original, with
/// this text instead of Cid's line. The vanilla game leaves it empty: the
/// world scripts then raise the barrier by game moment.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldCraterBarrier {
    /// Text of the barrier while it is up. It has one line.
    pub text: Option<String>,
}

/// Lists the locked world map entrances.
///
/// Plugins write it at any time; the world map reads it before each script
/// pass. The vanilla game leaves it empty.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldEntranceLocks {
    /// Refusal text per locked field destination, 1 to 64, as the world
    /// scripts number them. The text has one line.
    pub locked: BTreeMap<u8, String>,
}

/// Lists the world map entrances that lead to other field placements.
///
/// Plugins write it at any time; the world map reads it before each script
/// pass. The vanilla game leaves it empty. A lock in [`WorldEntranceLocks`]
/// applies before the override.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldDestinationOverrides {
    /// Field placement per field destination, 1 to 64, as the world scripts
    /// number them. It replaces both entrances of the destination.
    pub placements: BTreeMap<u8, WorldFieldPlacement>,
}

/// Lists the extra world map entrances for ridden chocobos.
///
/// Plugins write it at any time; the world map reads it before each script
/// pass and at world entry. The vanilla game leaves it empty.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldEntranceRiders {
    /// Entrances that the controlled ridden chocobo (model 19) uses.
    pub entrances: Vec<RiderEntrance>,
    /// Trigger destinations, 1 to 64 as the world scripts number them, that
    /// the party enters on foot only. Their scripts also accept the Buggy;
    /// the world map drops their requests while the party rides it, so the
    /// Buggy drives over the trigger.
    pub foot_only: BTreeSet<u8>,
}

/// Describes a world map entrance for ridden chocobos of selected colors.
///
/// The entrance fires when the special value of the triangle below a ridden
/// chocobo of an accepted color changes to [`RiderEntrance::special`] in mesh
/// [`RiderEntrance::mesh_x`], [`RiderEntrance::mesh_z`]. It requests
/// [`RiderEntrance::destination`] as a script field request does, so
/// [`WorldEntranceLocks`] and [`WorldDestinationOverrides`] apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiderEntrance {
    /// Mesh column of the entrance, 0 to 35.
    pub mesh_x: u8,
    /// Mesh row of the entrance, 0 to 27.
    pub mesh_z: u8,
    /// Mesh event special value of the entrance triangles, 3 to 7.
    pub special: TriangleSpecial,
    /// Field destination and entrance that the request selects.
    pub destination: WorldFieldDestination,
    /// Chocobo colors that use the entrance.
    pub colors: Vec<ChocoboColor>,
    /// How a world arrival with the number of [`RiderEntrance::destination`]
    /// puts the party back on a ridden chocobo of an accepted color.
    ///
    /// The arrival remounts when the save marks the chocobo as ridden
    /// (`bank1[126]` bit 1) and the world scripts did not board a vehicle.
    pub remount: Remount,
}

/// Selects where an arrival puts the party back on its ridden chocobo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remount {
    /// The arrival does not remount.
    No,
    /// The chocobo takes the arrival position and facing that the arrival
    /// script gave the leader.
    AtArrival,
    /// The leader mounts the chocobo where the world map left it: the saved
    /// position of the small vehicle slot. It serves arrivals whose script
    /// places nobody, such as arrival 53, which restores the saved leader
    /// slot, which a ridden chocobo does not update.
    AtChocobo,
}

/// Lists the extra world map entrances near script zones.
///
/// Plugins write it at any time; the world map reads it before each script
/// pass. The vanilla game leaves it empty.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldZoneEntrances {
    /// Entrances in check order; the first one in range applies.
    pub entrances: Vec<ZoneEntrance>,
}

/// Describes a world map entrance that a controlled model enters near a zone.
///
/// The entrance requests [`ZoneEntrance::destination`] as a script field
/// request does, so [`WorldEntranceLocks`] and [`WorldDestinationOverrides`]
/// apply. It fires when the controlled model comes within
/// [`ZoneEntrance::distance`] of the zone, and again only after the model left
/// that distance. A model that starts the world map inside the distance does
/// not fire it until it leaves and comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneEntrance {
    /// Controlled model that uses the entrance, such as the Highwind.
    pub model: WorldModel,
    /// Script zone, 0 to 15, of the world environment.
    pub zone: u8,
    /// Largest distance to the zone, as the `zone_distance` script query
    /// computes it: wrapped Manhattan distance in world units divided by 32.
    pub distance: i32,
    /// Field destination and entrance that the request selects.
    pub destination: WorldFieldDestination,
    /// Whether the model cannot come closer while the destination is locked.
    /// The entrance then also fires at the first step after the lock opens.
    pub solid: bool,
}

/// Puts the arriving party back on its ridden chocobo at a remounting rider entrance.
///
/// Runs once at world entry, after the first script pass and before saved
/// control restores. It boards the ridden chocobo (model 19) as the world
/// scripts do at the chocobo arrivals 3, 32 and 34. With
/// [`Remount::AtArrival`] it moves the chocobo to the position and facing
/// that the arrival script gave the leader; with [`Remount::AtChocobo`] the
/// chocobo stays where it was saved. It does nothing when the arrival is not
/// a remounting [`RiderEntrance`], when `bank1[126]` bit 1 is clear, or when
/// the script boarded a vehicle.
pub(crate) fn remount_rider(
    runtime: &mut WorldRuntime,
    memory: &FF7Memory,
    simulation: &mut WorldSimulation,
) -> Result<()> {
    let WorldArrival::Field { destination } = runtime.state.configuration.arrival else {
        return Ok(());
    };
    // The system script selects the color from the color bits 2 to 6 of
    // `bank1[126]`, so a color is present only when a bred chocobo exists.
    let Some(color) = runtime.state.chocobo_color else {
        return Ok(());
    };
    let remount = runtime
        .state
        .entrance_riders
        .entrances
        .iter()
        .find(|entrance| {
            entrance.remount != Remount::No
                && u16::from(entrance.destination.number()) == destination
                && entrance.colors.contains(&color)
        })
        .map(|entrance| entrance.remount);
    let ridden = memory.read_u8(&BankId::Bank1U8, 126) & 0b10 != 0;
    let Some(remount) = remount else {
        return Ok(());
    };
    if !ridden || !matches!(simulation.riders, RiderState::Unattached) {
        return Ok(());
    }
    let Some(leader) = simulation.controlled.filter(|leader| {
        simulation
            .actors
            .get(leader)
            .and_then(|actor| actor.model.as_ref())
            .is_some_and(WorldModel::is_leader)
    }) else {
        return Ok(());
    };
    let chocobo = simulation
        .actors
        .iter()
        .find(|(_, actor)| actor.model.as_ref() == Some(&WorldModel::RiddenChocobo))
        .map(|(identity, _)| *identity)
        .context("ridden world chocobo is missing")?;
    let source = simulation
        .actors
        .get(&leader)
        .context("arriving world leader is missing")?;
    let (position, previous_position, terrain, heading) = (
        source.position,
        source.previous_position,
        source.terrain.clone(),
        source.target_heading,
    );
    let player = simulation
        .mount_vehicle(&chocobo)
        .context("ridden world chocobo refuses the leader")?;
    if remount == Remount::AtArrival {
        let actor = simulation
            .actors
            .get_mut(&player)
            .context("mounted world chocobo is missing")?;
        actor.position = position;
        actor.previous_position = previous_position;
        actor.terrain = terrain;
        actor.target_heading = heading;
        actor.movement_heading = heading;
        actor.pending_position = None;
    }
    runtime.vm.select_player(&player)?;
    // Mounting a chocobo selects music state 2, the chocobo theme.
    runtime
        .commands
        .audio
        .push(AudioCommand::VehicleMusic(MusicSelection::Other {
            index: 1,
        }));
    info!("World arrival {destination} remounts the {color:?} chocobo");
    Ok(())
}

/// Tracks the refusal window and the refused destinations of the last ticks.
#[derive(Default)]
pub(crate) struct EntranceRefusal {
    /// Script control permission from before the refusal window opened;
    /// `Some` while the window shows.
    window: Option<bool>,
    /// Destination refused in the current tick.
    current: Option<u8>,
    /// Destination refused in the previous tick.
    previous: Option<u8>,
}

impl EntranceRefusal {
    /// Advances the tick latch and gives control back once the refusal window closed.
    ///
    /// Runs before each script pass. While the window shows, the latch keeps
    /// the refused destination, so a contact entrance that the player still
    /// touches after the window closes opens no second window.
    pub(crate) fn advance(&mut self, control: &mut bool, dialogs: &DialogHost) {
        if let Some(previous_control) = self.window {
            if dialogs.slot(&REFUSAL_WINDOW).phase() != DialogPhase::Idle {
                return;
            }
            *control = previous_control;
            self.window = None;
        }
        self.previous = self.current.take();
    }

    /// Refuses a request of a locked destination and shows its text once per approach.
    pub(crate) fn refuse(
        &mut self,
        destination: u8,
        text: &str,
        control: &mut bool,
        dialogs: &mut DialogHost,
    ) {
        let repeated = self.window.is_some() || self.previous == Some(destination);
        self.current = Some(destination);
        if repeated {
            return;
        }
        info!("World entrance {destination} is locked");
        show_refusal(dialogs, &REFUSAL_WINDOW, text);
        self.window = Some(*control);
        *control = false;
    }
}

/// Shows a refusal text in the given dialog slot.
pub(crate) fn show_refusal(dialogs: &mut DialogHost, window: &WindowId, text: &str) {
    let (x, y, width, height) = REFUSAL_BOUNDS;
    dialogs.place(window, x, y, width, height);
    dialogs.set_mode(window, WindowMode::Normal, true);
    dialogs.show(window, Text::<FieldText>::from_str_lossy(text).text, None);
}
