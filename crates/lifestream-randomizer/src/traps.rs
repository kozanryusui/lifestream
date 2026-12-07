//! Springs trap items.
//!
//! | Trap | Effect |
//! | --- | --- |
//! | Sound | Plays the sound of Ultima (`0x136` with `0x137`), Trine (`0xa0`), the Leviathan summon (`19`), the Leviathan shout (`17`, about 6.9 s) or the Junon siren (`60`, which `junbin4` plays before "Emergency!") |
//! | Depression | Sadness on the party; Fury cancels it instead, as in battle |
//! | Aggression | Fury on the party; Sadness cancels it instead |
//! | Damage | The HP of the party to a tenth, at least 1 |
//! | Limit Reset | The limit gauge of every character to zero |
//!
//! Traps spring at once, also during a battle or a menu. In a battle the
//! party changes through [`BattleStatusRequest`]; elsewhere the memory
//! changes, which the next battle and the menus read.
//!
//! The Sound Trap plays on [`SoundChannel::Extension`], so menu and script
//! sounds do not cut it off; the second sound of Ultima plays on the system
//! channel beside it. The Junon siren loops, so [`stop_trap_sounds`] stops
//! it after [`SIREN_DURATION`].

use crate::session::character_id;

use bevy::prelude::{MessageWriter, Res, ResMut, Resource, Time};
use lifestream_battle::checks::BattleStatusRequest;
use lifestream_formats::{CharacterId, StatusEffect};
use lifestream_media::audio::{PlaySound, SoundEffect, StopSound};
use lifestream_randomizer_logic::definition::{Character, Trap};
use lifestream_state::{ActivePartySlot, ConditionChange, FF7Memory};
use lifestream_types::{SoundChannel, SoundPan};
use log::info;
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

/// Remaining playing time of a sprung siren; `None` while no siren plays.
#[derive(Resource, Debug, Default)]
pub(crate) struct TrapSiren(Option<Duration>);

/// Returns the condition change of a trap, or `None` for the Sound Trap.
fn condition(trap: &Trap) -> Option<ConditionChange> {
    let tenth = NonZeroU16::new(10);
    Some(match trap {
        Trap::Sound => return None,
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
pub(crate) fn spring(
    trap: &Trap,
    memory: &mut FF7Memory,
    in_battle: bool,
    rng: &mut SmallRng,
    sounds: &mut MessageWriter<PlaySound>,
    siren: &mut TrapSiren,
    battle: &mut MessageWriter<BattleStatusRequest>,
) {
    info!("Randomizer trap {trap:?} springs");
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
