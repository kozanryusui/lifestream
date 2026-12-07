//! Phases, clock and scroll state of the credits.
//!
//! [`CreditsRun`] owns the phase. [`advance`] runs in [`Update`]: movies
//! advance with the frame time, the other phases run whole updates at their
//! original rate. Each update that changes the drawn state raises
//! [`CreditsRun::revision`], which [`crate::view::present`] watches.
//!
//! | Phase | Rate | Update |
//! | --- | --- | --- |
//! | Ending movie | movie | `ending2.avi` plays to its end |
//! | Scroll | 39 per second | offset falls by 2 hi-res pixels; a line leaves at its advance |
//! | Wipe | 10 per second | strip `i` loses `(80 - i) >> 1` alpha, rounded toward minus infinity |
//! | Fade | 60 per second | black overlay gains 10 alpha |
//! | Last movie | movie | `ending3.avi` plays to its end |

use crate::{
    assets::CreditsAssets,
    movie::{CreditsMovie, CreditsMovieEntity},
    view, CreditsEnd, CreditsFinished,
};
use lifestream_app::{
    scene::{Scene, SceneRequest},
    vfs::VFS,
};
use lifestream_media::{
    audio::{AudioCommandMessage, MovieAudioClock, StopSound},
    movie::MovieMaterial,
};

use bevy::{app::AppExit, prelude::*};
use lifestream_types::SoundChannel;
use log::{error, info, warn};
use std::time::Duration;

/// First movie, played before the lines.
const ENDING_MOVIE: &str = "ending2.avi";
/// Last movie, played after the caption.
const LAST_MOVIE: &str = "ending3.avi";
/// Music id of `roll` in `music.idx`.
const ROLL_MUSIC: u16 = 0x62;
/// Music volume set when the lines start, in sound-driver units.
const FULL_MUSIC_VOLUME: u16 = 0x7f;
/// Music fade at the end of the lines: `0x3c` sound-driver ticks at 60 Hz.
const MUSIC_FADE_OUT: Duration = Duration::from_secs(1);
/// Scroll updates per second.
const SCROLL_RATE: f64 = 39.0;
/// Wipe updates per second.
const WIPE_RATE: f64 = 10.0;
/// Fade updates per second; the original runs the fade unpaced at the display rate.
const FADE_RATE: f64 = 60.0;
/// Scroll per update in hi-res pixels.
const SCROLL_SPEED: i32 = 2;
/// Strips of the caption wipe.
pub(crate) const STRIP_COUNT: usize = 76;
/// Fade alpha gain per update; `ceil(256 / 10) = 26` updates to black.
const FADE_STEP: u16 = 10;
/// Fade alpha at which the screen is black and the last movie starts.
const FADE_END: u16 = 0x100;
/// Sound-effect channels that the ending movie silences.
const EFFECT_CHANNELS: [SoundChannel; 4] = [
    SoundChannel::Channel1,
    SoundChannel::Channel2,
    SoundChannel::Channel3,
    SoundChannel::Channel4,
];

/// Names the running part of the credits.
pub(crate) enum Phase {
    /// `ending2.avi` plays.
    EndingMovie(CreditsMovie),
    /// The lines scroll.
    Scroll(Scroll),
    /// The caption shows under the fading strips.
    Wipe(Wipe),
    /// The caption fades to black; the value is the overlay alpha `0..=255`.
    Fade(u16),
    /// `ending3.avi` plays.
    LastMovie(CreditsMovie),
    /// The credits ended and the end request is sent.
    Done,
}

/// Scroll position of the lines.
pub(crate) struct Scroll {
    /// Index of the first drawn line.
    pub line: usize,
    /// Offset of the first drawn line from the view top in hi-res pixels;
    /// zero or negative.
    pub offset: i32,
}

/// Strip alphas of the caption wipe.
pub(crate) struct Wipe {
    /// Alpha of strip `i`, left to right; zero or below hides the strip.
    pub strips: [i32; STRIP_COUNT],
}

/// State of the running credits scene.
#[derive(Resource)]
pub(crate) struct CreditsRun {
    /// Running part.
    pub phase: Phase,
    /// Seconds since the last paced update.
    pending: f64,
    /// Raised by each update that changes the drawn state.
    pub revision: u64,
}

/// Audio, image and mesh access of the sequence.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Media<'w> {
    /// Game data.
    vfs: Res<'w, VFS>,
    /// Movie audio position.
    clock: Res<'w, MovieAudioClock>,
    /// Image assets of the movie planes and fonts.
    images: ResMut<'w, Assets<Image>>,
    /// Movie materials.
    materials: ResMut<'w, Assets<MovieMaterial>>,
    /// Movie quad meshes.
    meshes: ResMut<'w, Assets<Mesh>>,
    /// Music and movie audio requests.
    audio: MessageWriter<'w, AudioCommandMessage>,
}

impl Media<'_> {
    /// Starts movie `name`, logging a failure.
    fn start(&mut self, name: &'static str, commands: &mut Commands) -> Option<CreditsMovie> {
        match CreditsMovie::start(
            name,
            Scene::Credits,
            &self.vfs,
            commands,
            &mut self.images,
            &mut self.materials,
            &mut self.meshes,
            &mut self.audio,
        ) {
            Ok(movie) => Some(movie),
            Err(error) => {
                warn!("Movie {name} does not start: {error:#}");
                None
            }
        }
    }
}

/// Loads the assets, silences the sound effects and starts the ending movie.
pub(crate) fn enter(mut commands: Commands, mut media: Media, mut stops: MessageWriter<StopSound>) {
    info!("Starting the ending credits");
    for channel in EFFECT_CHANNELS {
        stops.write(StopSound { channel });
    }
    let loaded = match CreditsAssets::load(&media.vfs, &mut media.images) {
        Ok(assets) => {
            commands.insert_resource(assets);
            true
        }
        Err(error) => {
            error!("Credits assets do not load: {error:#}");
            false
        }
    };
    view::spawn(&mut commands);
    // Without the movie the lines start at once, as the original does when
    // the movie does not open.
    let phase = match media.start(ENDING_MOVIE, &mut commands) {
        Some(movie) => Phase::EndingMovie(movie),
        None => after_ending_movie(loaded, &mut media, &mut commands),
    };
    commands.insert_resource(CreditsRun {
        phase,
        pending: 0.0,
        revision: 0,
    });
}

/// Advances the running phase and starts the next phase when it ends.
///
/// Paced phases run every update that is due, so the lines keep their
/// original speed at any frame rate.
pub(crate) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    run: Option<ResMut<CreditsRun>>,
    assets: Option<Res<CreditsAssets>>,
    end: Res<CreditsEnd>,
    mut media: Media,
    mut scenes: MessageWriter<SceneRequest>,
    mut exits: MessageWriter<AppExit>,
    mut finished: MessageWriter<CreditsFinished>,
    movie_entities: Query<Entity, With<CreditsMovieEntity>>,
) {
    let Some(mut run) = run else {
        return;
    };
    let run = &mut *run;
    run.pending += time.delta_secs_f64();
    let ending = matches!(run.phase, Phase::EndingMovie(_));
    let next = match &mut run.phase {
        Phase::EndingMovie(movie) | Phase::LastMovie(movie) => {
            let clock = *media.clock;
            if !movie.advance(
                time.delta(),
                &clock,
                &mut media.images,
                &mut media.materials,
            ) {
                return;
            }
            for entity in &movie_entities {
                commands.entity(entity).despawn();
            }
            media.audio.write(AudioCommandMessage::StopMovieAudio);
            if ending {
                after_ending_movie(assets.is_some(), &mut media, &mut commands)
            } else {
                Phase::Done
            }
        }
        Phase::Done => return,
        phase => {
            let Some(rate) = phase.rate() else {
                return;
            };
            let period = 1.0 / rate;
            let mut next = None;
            while next.is_none() && run.pending >= period {
                run.pending -= period;
                run.revision += 1;
                next = step(phase, assets.as_deref(), &mut media, &mut commands);
            }
            match next {
                Some(next) => next,
                None => return,
            }
        }
    };
    run.pending = 0.0;
    run.revision += 1;
    if matches!(next, Phase::Done) {
        finish(&end, &mut scenes, &mut exits, &mut finished);
    }
    run.phase = next;
}

/// Reports the end of the credits and requests what follows them.
pub(crate) fn finish(
    end: &CreditsEnd,
    scenes: &mut MessageWriter<SceneRequest>,
    exits: &mut MessageWriter<AppExit>,
    finished: &mut MessageWriter<CreditsFinished>,
) {
    info!("Ending credits finished");
    finished.write(CreditsFinished);
    match end {
        CreditsEnd::Title => {
            scenes.write(SceneRequest::Goto(Scene::Title));
        }
        CreditsEnd::Quit => {
            exits.write(AppExit::Success);
        }
    }
}

impl Phase {
    /// Returns the updates per second of a paced phase.
    fn rate(&self) -> Option<f64> {
        match self {
            Self::Scroll(_) => Some(SCROLL_RATE),
            Self::Wipe(_) => Some(WIPE_RATE),
            Self::Fade(_) => Some(FADE_RATE),
            Self::EndingMovie(_) | Self::LastMovie(_) | Self::Done => None,
        }
    }
}

/// Runs one update of a paced phase; returns the next phase when it ends.
fn step(
    phase: &mut Phase,
    assets: Option<&CreditsAssets>,
    media: &mut Media,
    commands: &mut Commands,
) -> Option<Phase> {
    match phase {
        Phase::Scroll(scroll) => {
            scroll.offset -= SCROLL_SPEED;
            let advance = assets
                .and_then(|assets| assets.lines.get(scroll.line))
                .map_or(0, |line| i32::from(line.advance));
            if scroll.offset > -advance {
                return None;
            }
            scroll.offset = 0;
            scroll.line += 1;
            if scroll.line < assets.map_or(0, |assets| assets.layout.scrolled_lines) {
                return None;
            }
            media
                .audio
                .write(AudioCommandMessage::TransitionMusicVolume {
                    duration: MUSIC_FADE_OUT,
                    target: 0,
                });
            Some(Phase::Wipe(Wipe {
                strips: [255; STRIP_COUNT],
            }))
        }
        Phase::Wipe(wipe) => {
            if wipe.strips.iter().all(|alpha| *alpha <= 0) {
                return Some(Phase::Fade(0));
            }
            for (index, alpha) in (0i32..).zip(wipe.strips.iter_mut()) {
                if *alpha > 0 {
                    // Arithmetic shift of a negative value rounds toward minus infinity.
                    *alpha += -(80 - index) >> 1;
                }
            }
            None
        }
        Phase::Fade(alpha) => {
            *alpha += FADE_STEP;
            if *alpha < FADE_END {
                return None;
            }
            Some(start_last_movie(media, commands))
        }
        Phase::EndingMovie(_) | Phase::LastMovie(_) | Phase::Done => None,
    }
}

/// Starts the lines with the music `roll`, or the last movie without the credits assets.
fn after_ending_movie(loaded: bool, media: &mut Media, commands: &mut Commands) -> Phase {
    if !loaded {
        return start_last_movie(media, commands);
    }
    media.audio.write(AudioCommandMessage::SetMusicVolume {
        value: FULL_MUSIC_VOLUME,
    });
    media
        .audio
        .write(AudioCommandMessage::PlayMusic { track: ROLL_MUSIC });
    Phase::Scroll(Scroll { line: 0, offset: 0 })
}

/// Starts the last movie, or ends the credits when it does not start.
fn start_last_movie(media: &mut Media, commands: &mut Commands) -> Phase {
    match media.start(LAST_MOVIE, commands) {
        Some(movie) => Phase::LastMovie(movie),
        None => Phase::Done,
    }
}

/// Removes the credits entities and resources and stops the movie audio.
pub(crate) fn exit(
    mut commands: Commands,
    entities: Query<Entity, Or<(With<CreditsMovieEntity>, With<view::CreditsViewEntity>)>>,
    mut audio: MessageWriter<AudioCommandMessage>,
) {
    for entity in &entities {
        commands.entity(entity).try_despawn();
    }
    commands.remove_resource::<CreditsRun>();
    commands.remove_resource::<CreditsAssets>();
    audio.write(AudioCommandMessage::StopMovieAudio);
}
