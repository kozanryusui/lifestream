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
//! The Sound Trap plays on [`SoundChannel::Extension`], so menu and script
//! sounds do not cut it off; the second sound of Ultima plays on the system
//! channel beside it. The Junon siren loops, so [`stop_trap_sounds`] stops
//! it after [`SIREN_DURATION`].

use crate::session::character_id;

use crate::session::RandomizerSession;
use crate::SAVE_SECTION;

use bevy::prelude::{MessageReader, MessageWriter, Res, ResMut, Resource, State, Time};
use lifestream_app::game::encounter::{ForcedBattle, ForcedEncounter, ForcedEncounterStarted};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::MovementReversal;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::checks::BattleStatusRequest;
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
pub(crate) struct ReverseControls(Option<Duration>);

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
    info!("Randomizer trap {trap:?} springs");
    if *trap == Trap::ReverseControls {
        reverse.0 = Some(reverse.0.unwrap_or_default() + REVERSE_DURATION);
        return;
    }
    if *trap != Trap::Sound && condition(trap).is_none() {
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
/// Runs every update while a randomizer session exists; the time counts in
/// every scene.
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

/// Springs the waiting traps whose moment came and requests the next battle
/// trap.
///
/// Runs every update. A battle trap leaves the list only when the field or
/// the world map reports its battle with [`ForcedEncounterStarted`]; until
/// then [`ForcedEncounter`] requests the first one. Without a session the
/// request clears.
pub(crate) fn release_waiting_traps(
    stack: Res<State<SceneStack>>,
    session: Option<ResMut<RandomizerSession>>,
    memory: Option<ResMut<GameMemory>>,
    catalog: Option<Res<ItemCatalog>>,
    (mut forced, mut started): (
        ResMut<ForcedEncounter>,
        MessageReader<ForcedEncounterStarted>,
    ),
    mut battle: MessageWriter<BattleStatusRequest>,
) {
    let (Some(mut session), Some(mut memory)) = (session, memory) else {
        forced.pending = None;
        started.clear();
        return;
    };
    let waiting = &mut session.state.waiting_traps;
    let before = waiting.len();
    for report in started.read() {
        if let Some(position) = waiting
            .iter()
            .position(|trap| forced_battle(trap) == Some(report.battle))
        {
            let trap = waiting.remove(position);
            info!("Randomizer trap {trap:?} starts its battle");
        }
    }
    let scene = &stack.get().active;
    if *scene == Scene::Battle {
        waiting.retain(|trap| {
            let Some(status) = battle_status(trap) else {
                return true;
            };
            info!("Randomizer trap {trap:?} acts in the battle");
            battle.write(BattleStatusRequest {
                add_status: Some(status),
                ..BattleStatusRequest::default()
            });
            false
        });
    }
    if matches!(scene, Scene::Field | Scene::World) {
        let memory = &mut memory.memory;
        waiting.retain(|trap| match trap {
            Trap::GilTax => {
                let tax = u32::try_from(u64::from(memory.gil()) * u64::from(GIL_TAX_PERCENT) / 100)
                    .unwrap_or(0);
                memory.remove_gil(tax);
                info!("Randomizer trap {trap:?} takes {tax} gil");
                false
            }
            Trap::ApDrain => match &catalog {
                Some(catalog) => {
                    memory.drain_materia_ap(&catalog.0, AP_DRAIN_PERCENT);
                    info!("Randomizer trap {trap:?} drains the materia");
                    false
                }
                None => true,
            },
            _ => true,
        });
    }
    forced.pending = waiting.iter().find_map(forced_battle);
    if waiting.len() != before {
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Counts down Reverse Controls and publishes it to [`MovementReversal`].
///
/// Runs every update. The time counts only while the field or the world map
/// is the active scene, so battles and menus do not use it up. Without a
/// session the controls are normal.
pub(crate) fn run_reverse_controls(
    stack: Res<State<SceneStack>>,
    time: Res<Time>,
    session: Option<Res<RandomizerSession>>,
    mut reverse: ResMut<ReverseControls>,
    mut reversal: ResMut<MovementReversal>,
) {
    if session.is_none() {
        reverse.0 = None;
    }
    if let Some(remaining) = reverse.0 {
        if matches!(stack.get().active, Scene::Field | Scene::World) {
            reverse.0 = remaining
                .checked_sub(time.delta())
                .filter(|left| !left.is_zero());
            if reverse.0.is_none() {
                info!("Randomizer Reverse Controls end");
            }
        }
    }
    let active = reverse.0.is_some();
    if reversal.active != active {
        reversal.active = active;
    }
}
