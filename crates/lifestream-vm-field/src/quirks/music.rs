//! Field-specific music dispatch quirks live here.
//!
//! Some fields allow script music-selection state to update while suppressing
//! the sound-driver dispatch that would start playback. Opcode handlers call
//! this module at the point where they would emit a playback command, so state
//! writes and non-playback music commands remain visible to the VM.

/// Returns whether field music playback dispatch is suppressed for `field_name`.
///
/// Field `md1stin` has field id `0x74`. Its opening script selects music while
/// the movie is running, but the PC field runtime does not dispatch those
/// selections to the sound driver.
pub(crate) fn suppresses_music_dispatch(field_name: &str) -> bool {
    field_name.eq_ignore_ascii_case("md1stin")
}

/// Returns whether a field music play request skips a resolved track.
///
/// Field `tunnel_6` has field id `0x30A`. Music track `10` updates VM music
/// state but does not dispatch playback.
pub(crate) fn skips_resolved_music_track(field_name: &str, track_id: u16) -> bool {
    track_id == 10 && field_name.eq_ignore_ascii_case("tunnel_6")
}

/// Returns whether field init stops the field sound effects.
///
/// Field `junin2` has field id `0x185`. Its setup stops the sound effects
/// inherited from the previous field before entity init scripts can emit new
/// sound requests. Music keeps playing, so a same-track request from the init
/// scripts continues the song.
pub(crate) fn stops_sound_effects_on_init(field_name: &str) -> bool {
    field_name.eq_ignore_ascii_case("junin2")
}
