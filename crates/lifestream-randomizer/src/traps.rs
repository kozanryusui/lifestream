//! Springs trap items.
//!
//! | Trap | Effect |
//! | --- | --- |
//! | Sound | Plays the sound of Ultima (`0x136` with `0x137`), Trine (`0xa0`), the Leviathan summon (`19`), the Leviathan shout (`17`, about 6.9 s) or the Junon siren (`60`, which `junbin4` plays before "Emergency!") |
//! | Depression | Sadness on the party; Fury cancels it instead, as in battle |
//! | Aggression | Fury on the party; Sadness cancels it instead |
//! | Damage | The HP of the party to a tenth, at least 1 |
//! | Limit Reset | The limit gauge of every character to zero |
//! | Frog, Mini, Poison, Slow, Confusion | The status on the party in the current or the next battle |
//! | Gil Tax | Half of the gil, rounded down, goes |
//! | AP Drain | Every materia loses a quarter of the AP span of its current level, never below the level start |
//! | Reverse Controls | Field and world map movement reads opposite directions for 30 s of field and world map time |
//! | Encounter | A battle from the encounter table of the place, at the next point where a random battle could start |
//! | Tonberry | A Master Tonberry battle without escape on the black stage of the debug battle, at the next point where a random battle could start |
//!
//! The first five traps of the first table spring at once, also during a
//! battle or a menu. In a battle the party changes through
//! [`BattleStatusRequest`]; elsewhere the memory changes, which the next
//! battle and the menus read.
//!
//! Most new traps wait in [`SaveState::waiting_traps`], so a save keeps
//! them, and [`release_waiting_traps`] springs them at their moment: the
//! status traps in a battle, as the original keeps no such status outside
//! battles; the Gil Tax and AP Drain traps on the field or the world map,
//! where no battle or menu holds a copy of the gil or the materia; the
//! battle traps through [`ForcedEncounter`] one after the other. Reverse
//! Controls does not wait; a second trap adds its time.
//!
//! Other plugins request traps through [`ExternalTraps`], also in games
//! without a randomizer session. These traps are not saved.
//!
//! The Sound Trap plays on [`SoundChannel::Extension`], so menu and script
//! sounds do not cut it off; the second sound of Ultima plays on the system
//! channel beside it. The Junon siren loops, so [`stop_trap_sounds`] stops
//! it after [`SIREN_DURATION`].

use crate::session::character_id;

use crate::session::RandomizerSession;
use crate::SAVE_SECTION;

use bevy::prelude::{
    Local, MessageReader, MessageWriter, Res, ResMut, Resource, State, SystemSet, Time,
};
use lifestream_app::game::encounter::{ForcedBattle, ForcedEncounter, ForcedEncounterStarted};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::player_input::MovementReversal;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::checks::BattleStatusRequest;
use lifestream_battle::view::BattleView;
use lifestream_formats::{CharacterId, StatusEffect};
use lifestream_media::audio::{PlaySound, SoundEffect, StopSound};
use lifestream_randomizer_logic::definition::{Character, Trap};
#[cfg(doc)]
use lifestream_randomizer_logic::save::SaveState;
use lifestream_state::{ActivePartySlot, ConditionChange, FF7Memory};
use lifestream_types::{SoundChannel, SoundPan};
use log::{error, info};
use rand::rngs::SmallRng;
use rand::RngExt;
use std::iter;
use std::num::NonZeroU16;
use std::time::Duration;

/// Sounds of the Sound Trap; each entry plays its sounds together, on the
/// channels of [`TRAP_CHANNELS`] in order.
const TRAP_SOUNDS: [&[u16]; 5] = [&[0x136, 0x137], &[0xa0], &[19], &[17], &[SIREN]];

/// Channels of the sounds of a [`TRAP_SOUNDS`] entry.
const TRAP_CHANNELS: [SoundChannel; 2] = [SoundChannel::Extension, SoundChannel::System];

/// Junon siren; its clip loops.
const SIREN: u16 = 60;

/// Playing time of the siren: three passes of its 1.02 second loop.
const SIREN_DURATION: Duration = Duration::from_millis(3060);

/// Field and world map time of a Reverse Controls trap.
const REVERSE_DURATION: Duration = Duration::from_secs(30);

/// Master Tonberry alone: the first of its three formations in the
/// Northern Cave, all with the same enemy slot.
const TONBERRY_FORMATION: u16 = 872;

/// Black stage of the debug formation 0; the Tonberry trap fights there.
const TONBERRY_STAGE: u16 = 0;

/// Share of the gil that the Gil Tax trap takes.
const GIL_TAX_PERCENT: u32 = 50;

/// Share of the current level's AP span that the AP Drain trap takes.
const AP_DRAIN_PERCENT: u32 = 25;

/// Remaining field and world map time of Reverse Controls; `None` while the
/// controls are normal.
#[derive(Resource, Debug, Default)]
pub struct ReverseControls(Option<Duration>);

impl ReverseControls {
    /// Returns the remaining field and world map time; zero while the controls are normal.
    pub fn remaining(&self) -> Duration {
        self.0.unwrap_or_default()
    }
}

/// Orders the systems that spring the traps of [`ExternalTraps`] in [`Update`](bevy::prelude::Update).
///
/// An owner that changes the list before this set never springs a trap that
/// it withdrew in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExternalTrapSystems;

/// Describes a trap that another plugin requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalTrap {
    /// Number that the owner gives the request; [`ExternalTraps::sprung`] returns it.
    pub id: u64,
    /// Trap to spring.
    pub trap: Trap,
}

/// Lists the traps that another plugin requests, such as the stream API.
///
/// The owner fills [`Self::waiting`] and takes the ids out of
/// [`Self::sprung`]. It can remove an entry at any time. These traps work in
/// every game, also without a randomizer session, and are never saved.
#[derive(Resource, Debug, Default)]
pub struct ExternalTraps {
    /// Traps that wait for their moment, in request order.
    pub waiting: Vec<ExternalTrap>,
    /// Ids of the traps that sprang, in order.
    pub sprung: Vec<u64>,
}

/// Remaining playing time of a sprung siren; `None` while no siren plays.
#[derive(Resource, Debug, Default)]
pub(crate) struct TrapSiren(Option<Duration>);

/// Returns the battle status of a status trap.
fn battle_status(trap: &Trap) -> Option<StatusEffect> {
    match trap {
        Trap::Frog => Some(StatusEffect::Frog),
        Trap::Mini => Some(StatusEffect::Small),
        Trap::Poison => Some(StatusEffect::Poison),
        Trap::Slow => Some(StatusEffect::Slow),
        Trap::Confusion => Some(StatusEffect::Confusion),
        _ => None,
    }
}

/// Returns the battle of a battle trap.
fn forced_battle(trap: &Trap) -> Option<ForcedBattle> {
    match trap {
        Trap::Encounter => Some(ForcedBattle::Table),
        Trap::Tonberry => Some(ForcedBattle::Inescapable {
            formation: TONBERRY_FORMATION,
            stage: TONBERRY_STAGE,
        }),
        _ => None,
    }
}

/// Returns whether a trap waits for a battle, the field or the world map.
fn waits_for_moment(trap: &Trap) -> bool {
    !matches!(trap, Trap::Sound | Trap::ReverseControls) && condition(trap).is_none()
}

/// Returns the condition change of an immediate trap, or `None` for the
/// Sound Trap and the traps that do not change the condition at once.
fn condition(trap: &Trap) -> Option<ConditionChange> {
    let tenth = NonZeroU16::new(10);
    Some(match trap {
        Trap::Sound
        | Trap::Frog
        | Trap::Mini
        | Trap::Poison
        | Trap::Slow
        | Trap::Confusion
        | Trap::GilTax
        | Trap::ApDrain
        | Trap::ReverseControls
        | Trap::Encounter
        | Trap::Tonberry => return None,
        Trap::Depression => ConditionChange {
            add_status: Some(StatusEffect::Sadness),
            ..ConditionChange::default()
        },
        Trap::Aggression => ConditionChange {
            add_status: Some(StatusEffect::Fury),
            ..ConditionChange::default()
        },
        Trap::Damage => ConditionChange {
            hp_divisor: tenth,
            ..ConditionChange::default()
        },
        Trap::LimitReset => ConditionChange {
            empty_limit_gauge: true,
            ..ConditionChange::default()
        },
    })
}

/// Springs a trap; `in_battle` sends the party change to the running battle.
///
/// Traps that wait for their moment go to `waiting`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spring(
    trap: &Trap,
    memory: &mut FF7Memory,
    in_battle: bool,
    rng: &mut SmallRng,
    sounds: &mut MessageWriter<PlaySound>,
    siren: &mut TrapSiren,
    battle: &mut MessageWriter<BattleStatusRequest>,
    (waiting, reverse): (&mut Vec<Trap>, &mut ReverseControls),
) {
    info!("Trap {trap:?} springs");
    if *trap == Trap::ReverseControls {
        reverse.0 = Some(reverse.0.unwrap_or_default() + REVERSE_DURATION);
        return;
    }
    if waits_for_moment(trap) {
        waiting.push(*trap);
        return;
    }
    let Some(change) = condition(trap) else {
        let index = rng.random_range(0..TRAP_SOUNDS.len());
        let entry = TRAP_SOUNDS.get(index).copied().unwrap_or_default();
        for (sound, channel) in entry.iter().zip(TRAP_CHANNELS) {
            sounds.write(PlaySound {
                sound_id: SoundEffect::Id(*sound),
                channel,
                pan: SoundPan::center(),
            });
        }
        // Another trap sound on the channel ends the siren, which then needs no stop.
        siren.0 = (entry == [SIREN]).then_some(SIREN_DURATION);
        return;
    };
    if in_battle {
        battle.write(BattleStatusRequest {
            add_status: change.add_status,
            hp_divisor: change.hp_divisor,
            empty_limit_gauge: change.empty_limit_gauge,
            ..BattleStatusRequest::default()
        });
    }
    // The Limit Reset Trap empties every character's gauge; the others hit
    // the party. In a battle the battle saves the party at its end, so only
    // the characters outside it change here.
    let party: Vec<CharacterId> = [
        ActivePartySlot::First,
        ActivePartySlot::Second,
        ActivePartySlot::Third,
    ]
    .iter()
    .filter_map(|slot| {
        memory
            .active_party_character(slot)
            .map(|record| record.character_id)
    })
    .collect();
    let targets: Vec<CharacterId> = if *trap == Trap::LimitReset {
        iter::once(Character::Cloud)
            .chain(Character::OTHERS)
            .chain(iter::once(Character::Sephiroth))
            .map(|character| character_id(&character))
            // Without his playable record, Sephiroth's record is the flashback guest's.
            .filter(|character| {
                *character != CharacterId::Sephiroth || memory.has_playable_sephiroth()
            })
            .filter(|character| !(in_battle && party.contains(character)))
            .collect()
    } else if in_battle {
        Vec::new()
    } else {
        party
    };
    for character in targets {
        memory.change_character_condition(&character, &change);
    }
}

/// Stops the siren of a Sound Trap once its playing time ends.
///
/// Runs every update; the time counts in every scene.
pub(crate) fn stop_trap_sounds(
    time: Res<Time>,
    mut siren: ResMut<TrapSiren>,
    mut stops: MessageWriter<StopSound>,
) {
    let Some(remaining) = siren.0 else {
        return;
    };
    match remaining.checked_sub(time.delta()) {
        Some(left) if !left.is_zero() => siren.0 = Some(left),
        _ => {
            siren.0 = None;
            stops.write(StopSound {
                channel: SoundChannel::Extension,
            });
        }
    }
}

/// Springs the requested traps of other plugins that need no moment.
///
/// They spring in the field, on the world map, in menus and minigames, and
/// while a combat runs. The result screen of a battle holds a copy of the
/// party, so they wait there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spring_external_traps(
    stack: Res<State<SceneStack>>,
    view: BattleView,
    memory: Option<ResMut<GameMemory>>,
    mut external: ResMut<ExternalTraps>,
    mut random: ResMut<GameRandom>,
    mut sounds: MessageWriter<PlaySound>,
    mut siren: ResMut<TrapSiren>,
    mut battle: MessageWriter<BattleStatusRequest>,
    mut reverse: ResMut<ReverseControls>,
) {
    if external.waiting.is_empty() {
        return;
    }
    let Some(mut memory) = memory else {
        return;
    };
    let in_battle = match stack.get().active {
        Scene::Field | Scene::World | Scene::Menu | Scene::Minigame(_) => false,
        Scene::Battle if view.in_combat() => true,
        _ => return,
    };
    let external = &mut *external;
    let sprung = &mut external.sprung;
    external.waiting.retain(|entry| {
        if waits_for_moment(&entry.trap) {
            return true;
        }
        spring(
            &entry.trap,
            &mut memory.memory,
            in_battle,
            &mut random.rng,
            &mut sounds,
            &mut siren,
            &mut battle,
            // These traps never go to the waiting list.
            (&mut Vec::new(), &mut reverse),
        );
        sprung.push(entry.id);
        false
    });
}

/// Releases a waiting trap when its moment came; returns whether it acted.
///
/// Battle traps never act here; the field and the world map start them.
fn release(
    trap: &Trap,
    scene: &Scene,
    in_combat: bool,
    memory: &mut GameMemory,
    catalog: Option<&ItemCatalog>,
    battle: &mut MessageWriter<BattleStatusRequest>,
) -> bool {
    if let Some(status) = battle_status(trap) {
        if in_combat {
            info!("Trap {trap:?} acts in the battle");
            battle.write(BattleStatusRequest {
                add_status: Some(status),
                ..BattleStatusRequest::default()
            });
        }
        return in_combat;
    }
    if !matches!(scene, Scene::Field | Scene::World) {
        return false;
    }
    let memory = &mut memory.memory;
    match trap {
        Trap::GilTax => {
            let tax = u32::try_from(u64::from(memory.gil()) * u64::from(GIL_TAX_PERCENT) / 100)
                .unwrap_or(0);
            memory.remove_gil(tax);
            info!("Trap {trap:?} takes {tax} gil");
            true
        }
        Trap::ApDrain => match catalog {
            Some(catalog) => {
                memory.drain_materia_ap(&catalog.0, AP_DRAIN_PERCENT);
                info!("Trap {trap:?} drains the materia");
                true
            }
            None => false,
        },
        _ => false,
    }
}

/// Springs the waiting traps whose moment came and requests the next battle
/// trap.
///
/// Runs every update for the traps of the session and of [`ExternalTraps`].
/// A battle trap leaves its list only when the field or the world map
/// reports its battle with [`ForcedEncounterStarted`]; until then
/// [`ForcedEncounter`] requests the first one, the traps of the session
/// first. Only the session is saved.
#[allow(clippy::too_many_arguments)]
pub(crate) fn release_waiting_traps(
    stack: Res<State<SceneStack>>,
    view: BattleView,
    mut session: Option<ResMut<RandomizerSession>>,
    mut external: ResMut<ExternalTraps>,
    memory: Option<ResMut<GameMemory>>,
    catalog: Option<Res<ItemCatalog>>,
    (mut forced, mut started): (
        ResMut<ForcedEncounter>,
        MessageReader<ForcedEncounterStarted>,
    ),
    mut battle: MessageWriter<BattleStatusRequest>,
) {
    let has_traps = !external.waiting.is_empty()
        || session
            .as_ref()
            .is_some_and(|session| !session.state.waiting_traps.is_empty());
    let (true, Some(mut memory)) = (has_traps, memory) else {
        if forced.pending.is_some() {
            forced.pending = None;
        }
        started.clear();
        return;
    };
    let ExternalTraps {
        waiting: requested,
        sprung,
    } = &mut *external;
    let mut none = Vec::new();
    let saved = match &mut session {
        Some(session) => &mut session.state.waiting_traps,
        None => &mut none,
    };
    let before = saved.len();
    for report in started.read() {
        let starts = |trap: &Trap| forced_battle(trap) == Some(report.battle);
        if let Some(position) = saved.iter().position(starts) {
            let trap = saved.remove(position);
            info!("Trap {trap:?} starts its battle");
        } else if let Some(position) = requested.iter().position(|entry| starts(&entry.trap)) {
            let entry = requested.remove(position);
            info!("Trap {:?} starts its battle", entry.trap);
            sprung.push(entry.id);
        }
    }
    let scene = &stack.get().active;
    let in_combat = *scene == Scene::Battle && view.in_combat();
    let catalog = catalog.as_deref();
    saved.retain(|trap| !release(trap, scene, in_combat, &mut memory, catalog, &mut battle));
    requested.retain(|entry| {
        let acted = release(
            &entry.trap,
            scene,
            in_combat,
            &mut memory,
            catalog,
            &mut battle,
        );
        if acted {
            sprung.push(entry.id);
        }
        !acted
    });
    forced.pending = saved
        .iter()
        .chain(requested.iter().map(|entry| &entry.trap))
        .find_map(forced_battle);
    if saved.len() == before {
        return;
    }
    if let Some(session) = &session {
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Counts down Reverse Controls and publishes it to [`MovementReversal`].
///
/// Runs every update. The time counts only while the field or the world map
/// is the active scene, so battles and menus do not use it up. A load or a
/// new game ends it.
pub(crate) fn run_reverse_controls(
    stack: Res<State<SceneStack>>,
    time: Res<Time>,
    memory: Option<Res<GameMemory>>,
    mut replacements: Local<u32>,
    mut reverse: ResMut<ReverseControls>,
    mut reversal: ResMut<MovementReversal>,
) {
    let current = memory.map_or(0, |memory| memory.replacements);
    if *replacements != current {
        *replacements = current;
        reverse.0 = None;
    }
    if let Some(remaining) = reverse.0 {
        if matches!(stack.get().active, Scene::Field | Scene::World) {
            reverse.0 = remaining
                .checked_sub(time.delta())
                .filter(|left| !left.is_zero());
            if reverse.0.is_none() {
                info!("Reverse Controls end");
            }
        }
    }
    let active = reverse.0.is_some();
    if reversal.active != active {
        reversal.active = active;
    }
}
