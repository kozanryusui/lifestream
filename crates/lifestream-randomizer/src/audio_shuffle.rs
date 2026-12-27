//! Shuffles the music and the sounds of a randomizer game.
//!
//! With `music_shuffle` on, every repeating music track plays another
//! repeating track. The tracks that play once ([`ONE_SHOT_TRACKS`]) keep their
//! place, because scenes such as a night at an inn take their timing from them.
//! The Prelude keeps its place too, because it is the music of the title
//! screen. The title screen and its menus play no shuffled music or sounds.
//!
//! With `sound_shuffle` on, every sound plays another sound of the same
//! [`SoundKind`]: repeating, streamed or short. Scripts which stop a looping
//! sound then behave as before.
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

use bevy::prelude::{Local, Res, ResMut, State};
use lifestream_app::scene::TitleScene;
use lifestream_media::audio::{AudioTrackCache, SoundEffectCache, SoundKind};
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::rule::OptionValue;
use log::info;

/// Highest music ID of `music.idx`; the IDs start at 1.
const TRACK_COUNT: u16 = 98;

/// Music IDs of the tracks that play once; their music files have no loop.
///
/// These are 5 `fanfare`, 14 `tb`, 15 `sato`, 22 `walz`, 48 `cannon`, 57 `yado`
/// (the inn), 89 `ro`, 90 `jyro`, 92 `riku`, 93 `si`, 94 `mogu`, 96 `fin` and
/// 98 `roll` (the ending).
const ONE_SHOT_TRACKS: [u16; 13] = [5, 14, 15, 22, 48, 57, 89, 90, 92, 93, 94, 96, 98];

/// Music ID of the Prelude `pre`, which the title screen plays.
const TITLE_TRACK: u16 = 95;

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
/// or an option changes, and clears them on the title screen and without a
/// randomizer game. It waits
/// with the sounds until the sound atlas is loaded.
pub(crate) fn sync_audio_shuffle(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    title: Option<Res<State<TitleScene>>>,
    mut tracks: ResMut<AudioTrackCache>,
    mut sounds: ResMut<SoundEffectCache>,
    mut applied: Local<Option<ShuffleKey>>,
) {
    // The session of the last game stays until another one starts.
    let key = session.filter(|_| title.is_none()).map(|session| {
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
            .filter(|track| *track != TITLE_TRACK && !ONE_SHOT_TRACKS.contains(track))
            .collect();
        shuffle_groups(&[repeating], seed ^ MUSIC_SALT)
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
