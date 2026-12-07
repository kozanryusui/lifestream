//! Plays the early game music in towns and areas with a late game song and
//! on the world map.
//!
//! At the randomizer game moment the field scripts select the late game
//! songs. The field data transform of the patches ([`crate::patches`])
//! replaces each AKAO entry of a late song in the fields of a [`SongSwap`]
//! with an entry of the early song, so the field scripts select the early
//! song at every moment. Lifestream plays a field song by its id only, so a
//! field needs no entry of the early song of its own.
//!
//! | Fields | Late song | Early song |
//! | --- | --- | --- |
//! | Kalm | 9 `kurai` (from game moment 1000) | 19 `mati` |
//! | Gongaga jungle (`gonjun1`, `gonjun2`, `gnmkf`) | 71 `kita` (from 1000) | 13 `ta` |
//! | Lower Junon (`ujunon1`, `ujunon2`, `jumin`) | 71 `kita` (from 1008) | 19 `mati` |
//! | Rocket Town | 63 `junon` (from 1000) | 36 `rocket` |
//!
//! [`sync_world_music`] keeps the early main theme on the surface world map
//! while the game memory holds a randomizer game.

use crate::SAVE_SECTION;

use bevy::prelude::{DetectChangesMut, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_formats::fld::{Akao, AkaoEntry};
use lifestream_formats::FLD;
use lifestream_worldmap::WorldEarlyMainTheme;

/// Replaces a late game song with an early one in a group of fields.
struct SongSwap {
    /// Field names.
    fields: &'static [&'static str],
    /// Song id in `music.idx` that the field scripts select late in the game.
    late: u16,
    /// Song id in `music.idx` that plays instead.
    early: u16,
}

/// Lists the song swaps of the randomizer.
const SWAPS: [SongSwap; 4] = [
    SongSwap {
        fields: &[
            "elm", "elm_i", "elm_wa", "elmpb", "elmtow", "elminn_1", "elminn_2", "elmin1_1",
            "elmin1_2", "elmin2_1", "elmin2_2", "elmin3_1", "elmin3_2", "elmin4_1", "elmin4_2",
        ],
        late: 9,
        early: 19,
    },
    SongSwap {
        fields: &["gonjun1", "gonjun2", "gnmkf"],
        late: 71,
        early: 13,
    },
    SongSwap {
        fields: &["ujunon1", "ujunon2", "jumin"],
        late: 71,
        early: 19,
    },
    SongSwap {
        fields: &[
            "rckt", "rckt2", "rkt_w", "rkt_i", "rktinn1", "rktinn2", "rktmin1", "rktmin2",
            "rktsid", "rcktbas1", "rcktbas2",
        ],
        late: 63,
        early: 36,
    },
];

/// Replaces the late songs of a field with their early songs.
pub(crate) fn apply(name: &str, field: &mut FLD) {
    for swap in SWAPS.iter().filter(|swap| swap.fields.contains(&name)) {
        for entry in &mut field.akao_entries {
            if entry.music_track() == Some(swap.late) {
                // The header stores the song one-based in its low byte; the
                // music player reads only the song.
                *entry = AkaoEntry::Akao(Akao {
                    id: swap.early + 1,
                    length: 0,
                    reverb_type: 0,
                    created_year: 0,
                    created_month: 0,
                    created_day: 0,
                    created_hour: 0,
                    created_minute: 0,
                    created_second: 0,
                });
            }
        }
    }
}

/// Turns the early main theme of the surface world map on while the game
/// memory holds a randomizer game, and off without one.
///
/// Runs every frame in `Last` before the world map accepts an arrival, which
/// reads the setting. It reads the memory and not the session: a save that
/// loads onto the world map installs its memory and its arrival in the same
/// frame, before the session follows the memory.
pub(crate) fn sync_world_music(
    memory: Option<Res<GameMemory>>,
    theme: Option<ResMut<WorldEarlyMainTheme>>,
) {
    if let Some(mut theme) = theme {
        theme.set_if_neq(WorldEarlyMainTheme {
            enabled: memory.is_some_and(|memory| memory.memory.has_save_section(SAVE_SECTION)),
        });
    }
}
