//! BGM playback state and operations.
//!
//! Every music track keeps its playback position after it stops. Play requests
//! (driver commands `0x10` and `0x14`) restart the requested track; crossfades
//! (commands `0x18` and `0x19`) continue it from the kept position. World
//! music therefore continues after a battle, and the field track continues
//! after a field battle.

use std::{collections::HashMap, time::Duration};

use anyhow::{Context as ContextExt, Result};
use bevy::{
    audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume},
    prelude::*,
};
use log::{debug, warn};

use crate::vfs::VFS;

use super::{clip::BgmClip, track_cache::AudioTrackCache, AudioPlaybackState};

/// Marker for entities that own active BGM playback.
#[derive(Component, Debug)]
pub(crate) struct BgmPlaybackMarker;

/// Shared BGM playback state.
#[derive(Resource, Debug)]
pub struct BgmState {
    current: Option<ActivePlayback>,
    transitions: Vec<VolumeTransition>,
    /// Battle track that field battles start with; `0` keeps the current music.
    battle_track: u16,
    /// Track that the battle return plays.
    post_battle: PostBattleMusic,
    /// Last track that a field music request or the post-battle store selected.
    ///
    /// Field loads keep it, so it can come from an earlier field. It starts as
    /// `0`, which stops music.
    last_field_track: u16,
    /// Sample frame where a crossfade to each stopped track resumes.
    ///
    /// Stopping or replacing a track stores its position; a play request for
    /// the track removes it, so the track restarts.
    resume_frames: HashMap<u16, u64>,
    /// Script music volume in sound-driver units `0..=0x7f`; stops and fades to 0 keep it.
    pub(super) volume: u16,
    volume_modifier: u8,
}

impl Default for BgmState {
    fn default() -> Self {
        Self {
            current: None,
            transitions: Vec::new(),
            battle_track: 0,
            post_battle: PostBattleMusic::LastFieldTrack,
            last_field_track: 0,
            resume_frames: HashMap::new(),
            volume: 127,
            volume_modifier: 127,
        }
    }
}

/// Post-battle music selection of the current field.
#[derive(Debug)]
enum PostBattleMusic {
    /// No field request stored a track since the field load; the battle return
    /// plays [`BgmState::last_field_track`].
    LastFieldTrack,
    /// Music id in the `music.idx` table; `0` stops music.
    Track(u16),
}

/// Music entity that plays the current track.
#[derive(Debug)]
struct ActivePlayback {
    /// Entity that owns the audio player.
    entity: Entity,
    /// Music id in the `music.idx` table.
    track: u16,
    /// Whether playback is paused.
    paused: bool,
    /// Clip timing used to store the resume position.
    timing: ClipTiming,
}

/// Clip timing of a playback, in sample frames of the clip.
#[derive(Debug, Clone, Copy)]
struct ClipTiming {
    /// Sample rate in Hertz.
    sample_rate: u32,
    /// Frame where the playback started.
    start_frame: u64,
    /// Frame after the last looped frame, or the frame count if the container reports it.
    end_frame: Option<u64>,
    /// Frame where the clip loops back after its end; absent clips end.
    loop_start_frame: Option<u64>,
}

impl ClipTiming {
    /// Reads the timing of a clip that starts at its start frame.
    fn of(clip: &BgmClip) -> Self {
        Self {
            sample_rate: clip.sample_rate,
            start_frame: clip.start_frame,
            end_frame: clip.loop_end_frame.or_else(|| {
                clip.total_duration
                    .map(|duration| (duration.as_secs_f64() * f64::from(clip.sample_rate)) as u64)
            }),
            loop_start_frame: clip.loop_start_frame,
        }
    }

    /// Returns the clip frame reached after playing for `played`.
    ///
    /// Frames past the end wrap into the loop region `loop_start..end`.
    fn frame_after(&self, played: Duration) -> u64 {
        let frame = self.start_frame + (played.as_secs_f64() * f64::from(self.sample_rate)) as u64;
        match (self.end_frame, self.loop_start_frame) {
            (Some(end), Some(loop_start)) if frame >= end && end > loop_start => {
                loop_start + (frame - end) % (end - loop_start)
            }
            _ => frame,
        }
    }
}

/// Music track that a fade-out stops when it completes.
#[derive(Debug)]
struct FadingTrack {
    /// Music id in the `music.idx` table.
    track: u16,
    /// Clip timing used to store the resume position.
    timing: ClipTiming,
}

/// Volume fade of a music entity.
#[derive(Debug)]
struct VolumeTransition {
    /// Entity that owns the audio player.
    entity: Entity,
    /// Linear volume at the fade start.
    start: f32,
    /// Linear volume at the fade end.
    target: f32,
    /// Time since the fade start.
    elapsed: Duration,
    /// Fade length.
    duration: Duration,
    /// Track that stops and stores its resume position when the fade completes.
    stop: Option<FadingTrack>,
}

impl BgmState {
    /// Returns the effective linear Bevy volume after applying the FF7 modifier.
    pub(crate) fn effective_volume(&self) -> f32 {
        ff7_music_volume_to_linear(self.volume, self.volume_modifier)
    }

    /// Stores the FF7 music volume modifier.
    pub(crate) fn set_volume_modifier(&mut self, value: u8) {
        self.volume_modifier = value;
    }

    /// Stores the battle music track id; `0` keeps the current music.
    pub(crate) fn set_battle_track(&mut self, track: u16) {
        self.battle_track = track;
    }

    /// Stores the post-battle track and the last field track.
    pub(crate) fn set_post_battle_track(&mut self, track: u16) {
        self.post_battle = PostBattleMusic::Track(track);
        self.last_field_track = track;
    }

    /// Stores track `0` as the post-battle track, so the battle return stops
    /// music. The last field track stays unchanged.
    pub(crate) fn mute_post_battle_track(&mut self) {
        self.post_battle = PostBattleMusic::Track(0);
    }

    /// Returns the battle track to play when a field battle starts.
    ///
    /// The stored track stays for later battles of the field. Without one the
    /// battle keeps the current music, so fields without `BMUSC` (`md1stin`,
    /// `md1_1`, `md1_2`, `kuro_8`, `nrthmk`, `trnad_51`) keep their field
    /// music in battle.
    pub(crate) fn battle_track(&self) -> Option<u16> {
        (self.battle_track != 0).then_some(self.battle_track)
    }

    /// Resets the battle and post-battle tracks for a field load.
    ///
    /// Every field load sets both, so a field without `BMUSC` keeps its music
    /// in battle, and a field without a music request returns from battle to
    /// [`BgmState::last_field_track`].
    pub(crate) fn clear_battle_tracks(&mut self) {
        self.battle_track = 0;
        self.post_battle = PostBattleMusic::LastFieldTrack;
    }

    /// Returns the track that the battle return plays; `0` stops music.
    ///
    /// The selection stays for later battles of the field.
    pub(crate) fn post_battle_track(&self) -> u16 {
        match &self.post_battle {
            PostBattleMusic::LastFieldTrack => self.last_field_track,
            PostBattleMusic::Track(track) => *track,
        }
    }
}

/// Applies one volume transition step to all active BGM fades.
///
/// A script fade of the current track that ends at volume 0 stops the track
/// and keeps the music volume at 0, as the MIDI driver of the original does
/// at the end of such a fade. A later volume command then meets no track, so
/// the faded song does not come back.
pub fn apply_bgm_volume_transitions(
    time: Res<Time>,
    mut commands: Commands,
    mut bgm_state: ResMut<BgmState>,
    mut sinks: Query<&mut AudioSink>,
    mut settings: Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) {
    let delta = time.delta();
    let mut completed = Vec::<usize>::new();
    let mut silenced = None;
    let bgm_state = &mut *bgm_state;

    for (index, transition) in bgm_state.transitions.iter_mut().enumerate() {
        transition.elapsed = transition.elapsed.saturating_add(delta);
        let factor =
            (transition.elapsed.as_secs_f32() / transition.duration.as_secs_f32()).min(1.0);
        let volume = transition.start + (transition.target - transition.start) * factor;

        // Newly spawned players do not always have an AudioSink yet, so update
        // either the live sink or the pending PlaybackSettings depending on
        // which stage of Bevy audio setup the entity is currently in.
        if let Ok(mut sink) = sinks.get_mut(transition.entity) {
            sink.set_volume(Volume::Linear(volume.max(0.0)));
        } else if let Ok(mut playback_settings) = settings.get_mut(transition.entity) {
            playback_settings.volume = Volume::Linear(volume.max(0.0));
        }

        if transition.elapsed >= transition.duration {
            if let Some(stopped) = &transition.stop {
                debug!(
                    "BGM transition: fade complete, despawning entity {:?} of track {}",
                    transition.entity, stopped.track
                );
                let played = sinks
                    .get(transition.entity)
                    .map(|sink| sink.position())
                    .unwrap_or_default();
                bgm_state
                    .resume_frames
                    .insert(stopped.track, stopped.timing.frame_after(played));
                commands.entity(transition.entity).despawn();
            } else {
                debug!(
                    "BGM transition: fade complete for entity {:?}, final volume={}",
                    transition.entity, volume
                );
                if transition.target <= 0.0 {
                    silenced = Some(transition.entity);
                }
            }
            completed.push(index);
        }
    }

    for index in completed.into_iter().rev() {
        bgm_state.transitions.remove(index);
    }
    if silenced.is_some() && bgm_state.current.as_ref().map(|active| active.entity) == silenced {
        stop_current_music(&mut commands, bgm_state, &mut sinks);
    }
}

/// Clears finished one-shot BGM entities and reports whether music is still playing.
pub fn cleanup_finished_bgm(
    mut commands: Commands,
    mut bgm_state: ResMut<BgmState>,
    mut playback_state: ResMut<AudioPlaybackState>,
    sinks: Query<&AudioSink>,
) {
    let Some(active) = &bgm_state.current else {
        if playback_state.music_playing {
            debug!("BGM cleanup: no active playback, setting music_playing=false");
        }
        playback_state.music_playing = false;
        return;
    };

    let Ok(sink) = sinks.get(active.entity) else {
        // Sink not yet created by Bevy audio system.
        playback_state.music_playing = !active.paused;
        return;
    };

    if sink.empty() {
        debug!(
            "BGM cleanup: sink.empty()=true for track {} entity {:?}, despawning",
            active.track, active.entity
        );
        commands.entity(active.entity).despawn();
        bgm_state.current = None;
        playback_state.music_playing = false;
        return;
    }

    playback_state.music_playing = !active.paused;
}

fn ff7_music_volume_to_linear(volume: u16, modifier: u8) -> f32 {
    let volume = (f32::from(volume.min(127))) / 127.0;
    let modifier = (f32::from(modifier.min(127))) / 127.0;
    volume * modifier
}

/// Starts a track from its beginning after clip preparation succeeds, preserving playback on failure.
///
/// A request for the playing track keeps its playback. The replaced track keeps
/// its position for a later crossfade.
pub(crate) fn play_music(
    commands: &mut Commands,
    vfs: &VFS,
    clips: &mut Assets<BgmClip>,
    track_cache: &mut AudioTrackCache,
    bgm_state: &mut BgmState,
    playback_state: &mut AudioPlaybackState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
    track: u16,
) -> Result<()> {
    debug!(
        "Handling PlayMusic: track={}, effective_volume={}",
        track,
        bgm_state.effective_volume()
    );

    if let Some(active) = &mut bgm_state.current {
        // FF7 scripts can request the same track repeatedly. If that track is
        // already playing, keep the current playback state and position.
        if active.track == track && !active.paused {
            return Ok(());
        }

        if active.track == track && active.paused {
            set_music_playing(commands, true, bgm_state, playback_state, sinks, settings)?;
            return Ok(());
        }
    }
    let handle = resolve_clip_handle(vfs, clips, track_cache, track)?;
    let timing = clips
        .get(&handle)
        .map(ClipTiming::of)
        .context("resolved BGM clip is absent")?;
    stop_current_music(commands, bgm_state, sinks);
    // A play request restarts the track from its beginning.
    bgm_state.resume_frames.remove(&track);

    let entity = spawn_music_entity(commands, handle, bgm_state.effective_volume());

    bgm_state.current = Some(ActivePlayback {
        entity,
        track,
        paused: false,
        timing,
    });
    debug!("Spawned BGM entity {:?} for track {}", entity, track);
    playback_state.music_playing = true;

    Ok(())
}

/// Schedules a crossfade only after the replacement clip is available.
///
/// The new track continues from the position where it stopped, or starts from
/// its beginning. The old track keeps its position when its fade-out completes.
pub(crate) fn crossfade_music(
    commands: &mut Commands,
    vfs: &VFS,
    clips: &mut Assets<BgmClip>,
    track_cache: &mut AudioTrackCache,
    bgm_state: &mut BgmState,
    playback_state: &mut AudioPlaybackState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
    track: u16,
    fade_out: Duration,
    fade_in: Duration,
) -> Result<()> {
    debug!(
        "BGM crossfade: track={}, fade_out={:?}, fade_in={:?}, current={:?}",
        track,
        fade_out,
        fade_in,
        bgm_state.current.as_ref().map(|a| (a.track, a.entity))
    );
    // A crossfade to the playing track keeps the playback position and
    // restores the full music volume `0x7f` over the fade-in time.
    let playing_same_track = bgm_state
        .current
        .as_ref()
        .is_some_and(|active| active.track == track && !active.paused);
    if playing_same_track {
        return transition_music_volume(commands, fade_in, None, 0x7f, bgm_state, sinks, settings);
    }
    let handle = resolve_clip_handle(vfs, clips, track_cache, track)?;
    // A crossfade continues the track from the position where it stopped.
    let resume_frame = bgm_state.resume_frames.remove(&track).unwrap_or(0);
    let (handle, timing) = {
        let clip = clips.get(&handle).context("resolved BGM clip is absent")?;
        if resume_frame == 0 {
            (handle, ClipTiming::of(clip))
        } else {
            let mut resumed = clip.clone();
            resumed.start_frame = resume_frame;
            let timing = ClipTiming::of(&resumed);
            debug!("BGM crossfade: track {track} resumes at frame {resume_frame}");
            (clips.add(resumed), timing)
        }
    };
    if let Some(active) = &bgm_state.current {
        if fade_out.is_zero() {
            // Zero fade-out: stop the old track immediately.
            debug!(
                "BGM crossfade: zero fade-out, stopping old track {} entity {:?} immediately",
                active.track, active.entity
            );
            stop_current_music(commands, bgm_state, sinks);
        } else {
            let start =
                current_music_volume(active.entity, sinks, settings, bgm_state.effective_volume());
            debug!(
                "BGM crossfade: fading out old track {} entity {:?} from {} over {:?}",
                active.track, active.entity, start, fade_out
            );
            bgm_state.transitions.push(VolumeTransition {
                entity: active.entity,
                start,
                target: 0.0,
                elapsed: Duration::ZERO,
                duration: fade_out,
                stop: Some(FadingTrack {
                    track: active.track,
                    timing: active.timing,
                }),
            });
        }
    }

    // When fade-in is zero, start the new track at full volume immediately
    // instead of adding a zero-duration transition (which would produce a
    // NaN progress factor from 0/0 and leave the track silent).
    let initial_volume = if fade_in.is_zero() {
        bgm_state.effective_volume()
    } else {
        0.0
    };

    let entity = spawn_music_entity(commands, handle, initial_volume);
    debug!(
        "BGM crossfade: spawned new track {} entity {:?} at initial_volume={}",
        track, entity, initial_volume
    );
    if !fade_in.is_zero() {
        debug!(
            "BGM crossfade: fading in new entity {:?} over {:?}",
            entity, fade_in
        );
        bgm_state.transitions.push(VolumeTransition {
            entity,
            start: 0.0,
            target: bgm_state.effective_volume(),
            elapsed: Duration::ZERO,
            duration: fade_in,
            stop: None,
        });
    }
    bgm_state.current = Some(ActivePlayback {
        entity,
        track,
        paused: false,
        timing,
    });
    playback_state.music_playing = true;

    Ok(())
}

pub fn set_music_playing(
    commands: &mut Commands,
    playing: bool,
    bgm_state: &mut BgmState,
    playback_state: &mut AudioPlaybackState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) -> Result<()> {
    let fallback_volume = bgm_state.effective_volume();
    debug!(
        "Handling SetMusicPlaybackState: playing={}, effective_volume={}",
        playing, fallback_volume
    );
    let Some(active) = &mut bgm_state.current else {
        playback_state.music_playing = false;
        return Ok(());
    };

    if let Ok(sink) = sinks.get_mut(active.entity) {
        if playing {
            sink.play();
        } else {
            sink.pause();
        }
    } else if let Ok(mut playback_settings) = settings.get_mut(active.entity) {
        // When no sink exists yet, keep the intended paused state on the
        // pending playback settings so the sink is created with the right state.
        playback_settings.paused = !playing;
    } else {
        commands
            .entity(active.entity)
            .insert(build_playback_settings(
                active,
                current_music_volume(active.entity, sinks, settings, fallback_volume),
            ));
    }

    active.paused = !playing;
    playback_state.music_playing = playing;

    Ok(())
}

pub(crate) fn set_music_volume(
    commands: &mut Commands,
    value: u16,
    bgm_state: &mut BgmState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) -> Result<()> {
    debug!(
        "Handling SetMusicVolume: value={}, effective_volume={}",
        value,
        ff7_music_volume_to_linear(value, bgm_state.volume_modifier)
    );
    bgm_state.volume = value;
    bgm_state.transitions.clear();
    apply_current_effective_volume(commands, bgm_state, sinks, settings);
    Ok(())
}

/// Fades the music volume from the current or `explicit_start` value to `target`.
///
/// A fade to volume 0 keeps the track playing silently, and the volume stays
/// 0 for later tracks. Field `itown1a`, entity 11, script 5, fades to 0,
/// stops the music, starts `date` and fades it in from 0, so `date` starts
/// silent.
pub(crate) fn transition_music_volume(
    commands: &mut Commands,
    duration: Duration,
    explicit_start: Option<u16>,
    target: u16,
    bgm_state: &mut BgmState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) -> Result<()> {
    debug!(
        "Handling TransitionMusicVolume: duration={:?}, explicit_start={:?}, target={}",
        duration, explicit_start, target
    );
    let Some(active) = &bgm_state.current else {
        bgm_state.volume = target;
        return Ok(());
    };

    let start = explicit_start
        .map(|value| ff7_music_volume_to_linear(value, bgm_state.volume_modifier))
        .unwrap_or_else(|| {
            current_music_volume(active.entity, sinks, settings, bgm_state.effective_volume())
        });

    if let Some(start_value) = explicit_start {
        bgm_state.volume = start_value;
        apply_current_effective_volume(commands, bgm_state, sinks, settings);
    }

    bgm_state.volume = target;
    bgm_state
        .transitions
        .retain(|transition| transition.entity != active.entity);
    bgm_state.transitions.push(VolumeTransition {
        entity: active.entity,
        start,
        target: bgm_state.effective_volume(),
        elapsed: Duration::ZERO,
        duration,
        stop: None,
    });

    Ok(())
}

/// Spawns a loaded clip with its initial volume.
fn spawn_music_entity(commands: &mut Commands, handle: Handle<BgmClip>, volume: f32) -> Entity {
    let playback_settings = PlaybackSettings::ONCE.with_volume(Volume::Linear(volume.max(0.0)));

    commands
        .spawn((BgmPlaybackMarker, AudioPlayer(handle), playback_settings))
        .id()
}

/// Resolves and validates the clip of the track that
/// [`AudioTrackCache::substitutes`] names for a track, without changing active
/// playback.
fn resolve_clip_handle(
    vfs: &VFS,
    clips: &mut Assets<BgmClip>,
    track_cache: &mut AudioTrackCache,
    track: u16,
) -> Result<Handle<BgmClip>> {
    let requested = track;
    let track = track_cache
        .substitutes
        .get(&track)
        .copied()
        .unwrap_or(track);
    if track != requested {
        debug!("BGM track {requested} plays track {track}");
    }
    if let Some(handle) = track_cache.clip_handle(track) {
        debug!("Using cached decoded BGM clip for track {}", track);
        return Ok(handle.clone());
    }

    let resolved_path = track_cache.resolve_track_path(vfs, track)?;
    debug!("Resolved BGM track {} to {}", track, resolved_path.path);
    let clip = BgmClip::from_encoded_bytes(
        vfs.get(&resolved_path.path)?.into(),
        resolved_path.source_format,
    )?;
    debug!(
        "Loaded BGM clip for track {}: format={:?}, sample_rate={}, channels={}, encoded_bytes={}, duration={:?}, loop_start={:?}",
        track,
        clip.source_format,
        clip.sample_rate,
        clip.channel_count,
        clip.encoded_byte_len(),
        clip.total_duration,
        clip.loop_start_frame
    );
    if clip.encoded_byte_len() == 0 {
        warn!("Loaded BGM clip for track {} has zero encoded bytes", track);
    }

    let handle = clips.add(clip);
    track_cache.cache_clip_handle(track, handle.clone());
    Ok(handle)
}

pub(crate) fn stop_current_music(
    commands: &mut Commands,
    bgm_state: &mut BgmState,
    sinks: &mut Query<&mut AudioSink>,
) {
    if let Some(active) = bgm_state.current.take() {
        debug!(
            "BGM stop_current_music: stopping track {} on entity {:?}",
            active.track, active.entity
        );
        let played = sinks
            .get(active.entity)
            .map(|sink| sink.position())
            .unwrap_or_default();
        bgm_state
            .resume_frames
            .insert(active.track, active.timing.frame_after(played));
        if let Ok(sink) = sinks.get_mut(active.entity) {
            sink.stop();
        }
        commands.entity(active.entity).despawn();
    } else {
        debug!("BGM stop_current_music: no active track to stop");
    }
}

fn current_music_volume(
    entity: Entity,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
    fallback: f32,
) -> f32 {
    if let Ok(sink) = sinks.get_mut(entity) {
        return sink.volume().to_linear();
    }

    if let Ok(playback_settings) = settings.get_mut(entity) {
        return playback_settings.volume.to_linear();
    }

    fallback
}

pub(crate) fn apply_current_effective_volume(
    commands: &mut Commands,
    bgm_state: &BgmState,
    sinks: &mut Query<&mut AudioSink>,
    settings: &mut Query<&mut PlaybackSettings, With<BgmPlaybackMarker>>,
) {
    let Some(active) = &bgm_state.current else {
        return;
    };

    let volume = Volume::Linear(bgm_state.effective_volume());
    if let Ok(mut sink) = sinks.get_mut(active.entity) {
        sink.set_volume(volume);
        return;
    }

    if let Ok(mut playback_settings) = settings.get_mut(active.entity) {
        playback_settings.volume = volume;
        return;
    }

    // Reinserting playback settings keeps volume changes sticky even when the
    // entity exists but Bevy has not attached its sink component yet.
    commands
        .entity(active.entity)
        .insert(build_playback_settings(active, volume.to_linear()));
}

fn build_playback_settings(active: &ActivePlayback, volume: f32) -> PlaybackSettings {
    let mut playback_settings = PlaybackSettings::ONCE.with_volume(Volume::Linear(volume.max(0.0)));

    if active.paused {
        playback_settings = playback_settings.paused();
    }

    playback_settings
}
