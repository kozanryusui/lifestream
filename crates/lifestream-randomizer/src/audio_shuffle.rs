//! Shuffles the music and the sounds of a randomizer game.
//!
//! With `music_shuffle` on, every music track plays another track; with
//! `sound_shuffle` on, every sound plays another sound. A track or sound
//! changes only with one of the same group, so that scripts which wait for
//! the end of a song or stop a looping sound behave as before:
//!
//! | Audio | Groups |
//! | --- | --- |
//! | Music | Short one-shot tracks ([`SHORT_TRACKS`]), long one-shot tracks ([`LONG_TRACKS`]), repeating tracks |
//! | Sounds | The [`SoundKind`] values: repeating, streamed and short sounds |
//!
//! Scenes such as a night at an inn wait for a short song, so long songs never
//! replace it. The two songs of the ending ([`ENDING_TRACKS`]) keep their place,
//! as they last about 7 and 8 minutes.
//!
//! The draws use the game seed with their own salts and read nothing else of
//! the game, so the item placement and the logic stay the same. The same
//! game always gives the same shuffle, also after a load.
//!
//! The engine applies the shuffle through [`AudioTrackCache::substitutes`]
//! and [`SoundEffectCache::substitutes`]; all other systems keep the
//! requested IDs.

use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use std::collections::HashMap;

use bevy::prelude::{Local, Res, ResMut};
use lifestream_media::audio::{AudioTrackCache, SoundEffectCache, SoundKind};
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::rule::OptionValue;
use log::info;

/// Highest music ID of `music.idx`; the IDs start at 1.
const TRACK_COUNT: u16 = 98;

/// Music IDs of the tracks that play once and last up to 24 seconds.
///
/// The music files of all one-shot tracks have no loop start. These are 5
/// `fanfare`, 22 `walz`, 57 `yado` (the inn), 92 `riku`, 93 `si` and 94 `mogu`.
const SHORT_TRACKS: [u16; 6] = [5, 22, 57, 92, 93, 94];

/// Music IDs of the tracks that play once and last between 40 seconds and
/// 2.5 minutes: 14 `tb`, 48 `cannon`, 89 `ro` and 90 `jyro`.
const LONG_TRACKS: [u16; 4] = [14, 48, 89, 90];

/// Music IDs of the ending, which play once: 96 `fin` and 98 `roll`.
const ENDING_TRACKS: [u16; 2] = [96, 98];

/// Salt of the music draws.
const MUSIC_SALT: u64 = 0x4d55_5349_4300_0000;

/// Salt of the sound draws.
const SOUND_SALT: u64 = 0x534f_554e_4400_0000;

/// Game seed and the states of `music_shuffle` and `sound_shuffle`.
type ShuffleKey = (u64, bool, bool);

/// Writes the music and sound substitutes of the running randomizer game.
///
/// Runs every frame in `Last` after the session follows the game memory, so
/// the substitutes are ready before the next field, battle or world map
/// plays its music. It writes the substitutes again only when the game seed
/// or an option changes, and clears them without a randomizer game. It waits
/// with the sounds until the sound atlas is loaded.
pub(crate) fn sync_audio_shuffle(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut tracks: ResMut<AudioTrackCache>,
    mut sounds: ResMut<SoundEffectCache>,
    mut applied: Local<Option<ShuffleKey>>,
) {
    let key = session.map(|session| {
        let on =
            |key: &str| session.state.option(&definition.0, key) == Some(OptionValue::Integer(1));
        (
            session.state.game_seed(),
            on("music_shuffle"),
            on("sound_shuffle"),
        )
    });
    let (seed, music, sound) = key.unwrap_or_default();
    if key == *applied || (sound && !sounds.is_loaded()) {
        return;
    }
    *applied = key;

    tracks.substitutes = if music {
        let repeating = (1..=TRACK_COUNT)
            .filter(|track| {
                !SHORT_TRACKS.contains(track)
                    && !LONG_TRACKS.contains(track)
                    && !ENDING_TRACKS.contains(track)
            })
            .collect();
        shuffle_groups(
            &[SHORT_TRACKS.to_vec(), LONG_TRACKS.to_vec(), repeating],
            seed ^ MUSIC_SALT,
        )
    } else {
        HashMap::new()
    };
    sounds.substitutes = if sound {
        let kinds = sounds.sound_kinds();
        let groups: Vec<Vec<u16>> = [SoundKind::Repeating, SoundKind::Streamed, SoundKind::Short]
            .into_iter()
            .map(|group| {
                kinds
                    .iter()
                    .filter(|(_, kind)| *kind == group)
                    .map(|(id, _)| *id)
                    .collect()
            })
            .collect();
        shuffle_groups(&groups, seed ^ SOUND_SALT)
    } else {
        HashMap::new()
    };
    info!(
        "Audio shuffle: {} music and {} sound substitutes",
        tracks.substitutes.len(),
        sounds.substitutes.len()
    );
}

/// Returns a replacement per ID: a random order of the IDs of its group.
///
/// The groups are drawn in the given order, so the same seed gives the same
/// replacements.
fn shuffle_groups(groups: &[Vec<u16>], seed: u64) -> HashMap<u16, u16> {
    let mut rng = SeedRng::new(seed);
    let mut substitutes = HashMap::new();
    for group in groups {
        let mut replacements = group.clone();
        rng.shuffle(&mut replacements);
        substitutes.extend(group.iter().copied().zip(replacements));
    }
    substitutes
}
