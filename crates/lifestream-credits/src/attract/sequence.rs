//! Owns the startup attract loop, its 60 Hz clock and cancellation fade.
//!
//! Movies follow their audio clock. Card motion and fades advance in whole
//! animation ticks; the view samples their interpolated state every frame.
//! A new game-button press moves the loop to [`Phase::Skipping`] until the
//! screen is black.

use super::{assets::AttractAssets, motion::Card, view};
use crate::movie::{CreditsMovie, CreditsMovieEntity};
use lifestream_app::{
    interpolation::Interpolated,
    player_input::PlayerInput,
    scene::{Scene, SceneRequest},
    vfs::VFS,
};
use lifestream_media::{
    audio::{AudioCommandMessage, MovieAudioClock},
    movie::MovieMaterial,
};
use lifestream_ui::color::UiColorMaterial;

use bevy::{ecs::system::SystemParam, prelude::*};
use log::{info, warn};
use std::{mem, time::Duration};

/// Animation ticks per second for card motion and fades.
pub(super) const RATE: f64 = 60.0;
/// Music id of `pre` in the PC music table.
const TITLE_MUSIC: u16 = 0x5f;
/// Music fade duration from raw `0x3c` sound-driver ticks at 60 Hz.
const MUSIC_FADE: Duration = Duration::from_secs(1);

/// Running part of the startup attract loop.
///
/// The movie phases own their movie until it ends. A press moves the movie
/// into [`Phase::Skipping`], which keeps drawing the interrupted part.
pub(super) enum Phase {
    /// The publisher logo plays on the first pass.
    Publisher(
        /// Publisher logo movie.
        CreditsMovie,
    ),
    /// The Square logo plays at the start of each pass.
    Square(
        /// Square logo movie.
        CreditsMovie,
    ),
    /// Music starts while the screen holds black for three seconds.
    Opening,
    /// Opening credits animate over the background.
    Cards(
        /// Card owned by this phase until its motion and fade complete.
        Card,
    ),
    /// The explosion movie plays under the title logo.
    Explosion(
        /// Explosion movie.
        CreditsMovie,
    ),
    /// The title logo holds for three seconds.
    Logo,
    /// Copyright reveals and the final display holds for sixteen seconds.
    Copyright,
    /// The final display fades to black before the next pass.
    LoopFade,
    /// Input cancelled the loop; the full-view fade closes over `from`.
    Skipping {
        /// Part that the view keeps drawing.
        from: Shown,
        /// Movie of the interrupted part, which plays on until it ends.
        movie: Option<CreditsMovie>,
    },
    /// A title transition has been requested.
    Done,
}

/// Holds the interrupted part of the loop that the view draws while skipping.
pub(super) enum Shown {
    /// The view draws no artwork over the movie or the black screen.
    Blank,
    /// The frozen credit card over the background.
    Cards(
        /// Card frozen at the press.
        Card,
    ),
    /// The title logo over the explosion movie.
    Explosion,
    /// The title logo.
    Logo,
    /// The title logo and the revealing copyright.
    Copyright,
    /// The title logo and the copyright under the loop fade.
    LoopFade,
}

/// Names the part of the loop that the view draws.
pub(super) enum Drawn<'a> {
    /// No artwork.
    Blank,
    /// A credit card over the background.
    Cards(
        /// Card to draw.
        &'a Card,
    ),
    /// The title logo over the explosion movie.
    Explosion,
    /// The title logo.
    Logo,
    /// The title logo and the revealing copyright.
    Copyright,
    /// The title logo and the copyright under the loop fade.
    LoopFade,
}

impl Phase {
    /// Returns the part of the loop that the view draws.
    pub(super) fn drawn(&self) -> Drawn<'_> {
        match self {
            Self::Publisher(_) | Self::Square(_) | Self::Opening | Self::Done => Drawn::Blank,
            Self::Cards(card) => Drawn::Cards(card),
            Self::Explosion(_) => Drawn::Explosion,
            Self::Logo => Drawn::Logo,
            Self::Copyright => Drawn::Copyright,
            Self::LoopFade => Drawn::LoopFade,
            Self::Skipping { from, .. } => match from {
                Shown::Blank => Drawn::Blank,
                Shown::Cards(card) => Drawn::Cards(card),
                Shown::Explosion => Drawn::Explosion,
                Shown::Logo => Drawn::Logo,
                Shown::Copyright => Drawn::Copyright,
                Shown::LoopFade => Drawn::LoopFade,
            },
        }
    }

    /// Returns the movie of the phase.
    fn movie_mut(&mut self) -> Option<&mut CreditsMovie> {
        match self {
            Self::Publisher(movie) | Self::Square(movie) | Self::Explosion(movie) => Some(movie),
            Self::Skipping { movie, .. } => movie.as_mut(),
            _ => None,
        }
    }
}

/// State authoritative while the attract scene owns the window.
///
/// [`enter`] creates it, [`advance`] writes it, and [`super::view::present`]
/// samples its positions and colours until [`exit`] removes it.
#[derive(Resource)]
pub(super) struct AttractRun {
    /// Current part of the loop, produced by the sequence and read by the view.
    pub phase: Phase,
    /// Full-view black alpha in raw `0..=255` channel units.
    pub fade: Interpolated<f32>,
    /// Copyright-region black alpha in raw `0..=255` channel units.
    pub copyright_fade: Interpolated<f32>,
    /// Logo alpha in raw `0..=255` channel units, synchronized to movie frames.
    pub logo_alpha: Interpolated<f32>,
    /// Seconds left after the latest animation tick, sampled by the view with [`RATE`].
    pub pending: f64,
    /// Animation ticks since entry to the phase.
    ticks: u32,
}

impl AttractRun {
    /// Selects a phase and resets its hold clock.
    fn change(&mut self, phase: Phase) {
        self.phase = phase;
        self.ticks = 0;
    }
}

/// Media access for the attract scene's lifecycle and update systems.
#[derive(SystemParam)]
pub(super) struct Media<'w> {
    /// Game archive access owned by the application.
    vfs: Res<'w, VFS>,
    /// Current movie audio position.
    clock: Res<'w, MovieAudioClock>,
    /// Textures owned by the active attract scene.
    images: ResMut<'w, Assets<Image>>,
    /// Movie materials owned by the active player.
    materials: ResMut<'w, Assets<MovieMaterial>>,
    /// Quad meshes used by the scene's view and player.
    meshes: ResMut<'w, Assets<Mesh>>,
    /// Transient music and movie audio requests consumed by the audio backend.
    audio: MessageWriter<'w, AudioCommandMessage>,
}

impl Media<'_> {
    /// Opens a movie and returns its player, or logs the load failure.
    fn start(&mut self, name: &'static str, commands: &mut Commands) -> Option<CreditsMovie> {
        match CreditsMovie::start(
            name,
            Scene::Attract,
            &self.vfs,
            commands,
            &mut self.images,
            &mut self.materials,
            &mut self.meshes,
            &mut self.audio,
        ) {
            Ok(movie) => Some(movie),
            Err(error) => {
                warn!("Attract movie {name} does not start: {error:#}");
                None
            }
        }
    }
}

/// Loads artwork and starts the publisher movie on entry to the attract scene.
pub(super) fn enter(
    mut commands: Commands,
    mut media: Media,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let assets = match AttractAssets::load(&media.vfs, &mut media.images) {
        Ok(assets) => assets,
        Err(error) => {
            warn!("Attract artwork does not load: {error:#}");
            scenes.write(SceneRequest::Goto(Scene::Title));
            return;
        }
    };
    let Some(movie) = media.start("eidoslogo.avi", &mut commands) else {
        scenes.write(SceneRequest::Goto(Scene::Title));
        return;
    };
    view::spawn(
        &mut commands,
        &assets,
        &media.images,
        &mut media.meshes,
        &mut materials,
    );
    commands.insert_resource(assets);
    commands.insert_resource(AttractRun {
        phase: Phase::Publisher(movie),
        fade: Interpolated::new(0.0),
        copyright_fade: Interpolated::new(0.0),
        logo_alpha: Interpolated::new(0.0),
        pending: 0.0,
        ticks: 0,
    });
    info!("Starting the title attract sequence");
}

/// Advances media and animation in [`Update`], then leaves interpolated values for presentation.
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    run: Option<ResMut<AttractRun>>,
    assets: Option<Res<AttractAssets>>,
    mut media: Media,
    movie_entities: Query<Entity, With<CreditsMovieEntity>>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let (Some(mut run), Some(assets)) = (run, assets) else {
        return;
    };
    let run = &mut *run;
    if matches!(run.phase, Phase::Done) {
        return;
    }
    if input.any_pressed() && !matches!(run.phase, Phase::Skipping { .. }) {
        let (from, movie) = match mem::replace(&mut run.phase, Phase::Done) {
            Phase::Publisher(movie) | Phase::Square(movie) => (Shown::Blank, Some(movie)),
            Phase::Explosion(movie) => (Shown::Explosion, Some(movie)),
            Phase::Cards(mut card) => {
                // Cancellation freezes the card while its full-view overlay closes.
                for sprite in &mut card.sprites {
                    sprite.foreground.snap(sprite.foreground.current);
                    sprite.shadow.snap(sprite.shadow.current);
                }
                card.intensity.snap(card.intensity.current);
                card.shadow_alpha.snap(card.shadow_alpha.current);
                (Shown::Cards(card), None)
            }
            Phase::Logo => (Shown::Logo, None),
            Phase::Copyright => (Shown::Copyright, None),
            Phase::LoopFade => (Shown::LoopFade, None),
            Phase::Opening | Phase::Skipping { .. } | Phase::Done => (Shown::Blank, None),
        };
        // The phase changes without its hold clock, as the skip fade keeps counting.
        run.phase = Phase::Skipping { from, movie };
        // Continue from any existing black overlay, so a press never flashes the view.
        media
            .audio
            .write(AudioCommandMessage::TransitionMusicVolume {
                duration: MUSIC_FADE,
                target: 0,
            });
        info!("Title attract sequence interrupted");
    }
    let clock = *media.clock;
    let movie_finished = run.phase.movie_mut().is_some_and(|movie| {
        movie.advance(
            time.delta(),
            &clock,
            &mut media.images,
            &mut media.materials,
        )
    });
    if movie_finished {
        if let Phase::Skipping { movie, .. } = &mut run.phase {
            // The fade covers the view, so the movie entities stay until scene exit.
            *movie = None;
            media.audio.write(AudioCommandMessage::StopMovieAudio);
        } else {
            if run.phase.movie_mut().is_some_and(|movie| movie.failed) {
                run.change(Phase::Done);
                scenes.write(SceneRequest::Goto(Scene::Title));
                return;
            }
            for entity in &movie_entities {
                commands.entity(entity).try_despawn();
            }
            media.audio.write(AudioCommandMessage::StopMovieAudio);
            match mem::replace(&mut run.phase, Phase::Done) {
                // The Steam release with Japanese has no Square logo movie.
                Phase::Publisher(_) => match media.start("sqlogo.avi", &mut commands) {
                    Some(movie) => run.change(Phase::Square(movie)),
                    None => {
                        play_title_music(&mut media);
                        run.fade.snap(255.0);
                        run.change(Phase::Opening);
                    }
                },
                Phase::Square(_) => {
                    play_title_music(&mut media);
                    run.fade.snap(255.0);
                    run.change(Phase::Opening);
                }
                Phase::Explosion(_) => {
                    run.logo_alpha.snap(255.0);
                    run.change(Phase::Logo);
                }
                other => run.phase = other,
            }
            run.pending = 0.0;
            return;
        }
    }
    run.pending += time.delta_secs_f64();
    while run.pending >= 1.0 / RATE {
        run.pending -= 1.0 / RATE;
        run.fade.advance();
        run.copyright_fade.advance();
        run.logo_alpha.advance();
        run.ticks = run.ticks.saturating_add(1);
        if matches!(run.phase, Phase::Skipping { .. }) {
            run.fade.current = (run.fade.current + 4.0).min(255.0);
            if run.fade.previous >= 255.0 {
                media.audio.write(AudioCommandMessage::StopMusic);
                run.change(Phase::Done);
                scenes.write(SceneRequest::Goto(Scene::Title));
                break;
            }
            continue;
        }
        let next = match &mut run.phase {
            Phase::Opening if run.ticks >= 180 => Card::new(0).map(Phase::Cards),
            Phase::Cards(card) => {
                let done = card.step(&assets.sprites);
                if done {
                    match card.index.checked_add(1).and_then(Card::new) {
                        Some(next) => {
                            info!("Attract credit card {}", next.index + 1);
                            Some(Phase::Cards(next))
                        }
                        None => match media.start("explode.avi", &mut commands) {
                            Some(movie) => {
                                run.logo_alpha.snap(0.0);
                                Some(Phase::Explosion(movie))
                            }
                            None => {
                                run.logo_alpha.snap(0.0);
                                Some(Phase::Done)
                            }
                        },
                    }
                } else {
                    None
                }
            }
            Phase::Logo if run.ticks >= 180 => {
                run.copyright_fade.snap(255.0);
                Some(Phase::Copyright)
            }
            Phase::Copyright if run.ticks >= 960 => {
                run.fade.snap(0.0);
                media
                    .audio
                    .write(AudioCommandMessage::TransitionMusicVolume {
                        duration: MUSIC_FADE,
                        target: 0,
                    });
                Some(Phase::LoopFade)
            }
            Phase::LoopFade if run.fade.previous >= 255.0 => {
                media.audio.write(AudioCommandMessage::StopMusic);
                let movie = media.start("sqlogo.avi", &mut commands);
                info!("Title attract sequence repeats");
                match movie {
                    Some(movie) => {
                        run.fade.snap(0.0);
                        Some(Phase::Square(movie))
                    }
                    None => {
                        play_title_music(&mut media);
                        run.fade.snap(255.0);
                        Some(Phase::Opening)
                    }
                }
            }
            _ => None,
        };
        if let Some(next) = next {
            let done = matches!(next, Phase::Done);
            if done {
                scenes.write(SceneRequest::Goto(Scene::Title));
            }
            run.change(next);
            // An explosion movie that does not start ends the loop at once.
            if done {
                break;
            }
        }
        match &run.phase {
            Phase::Cards(_) => run.fade.current = (run.fade.current - 10.0).max(0.0),
            Phase::Explosion(movie) => {
                // The title reveal stores the low byte of raw movie-frame alpha.
                run.logo_alpha.current = ((movie.fractional_frame * 8.5) as u32 & 0xff) as f32;
            }
            Phase::Copyright => {
                run.copyright_fade.current = (run.copyright_fade.current - 4.0).max(0.0)
            }
            Phase::LoopFade => run.fade.current = (run.fade.current + 10.0).min(255.0),
            _ => {}
        }
    }
}

/// Removes scene-owned entities and resources and stops movie audio on exit.
pub(super) fn exit(
    mut commands: Commands,
    entities: Query<Entity, Or<(With<view::AttractEntity>, With<CreditsMovieEntity>)>>,
    mut audio: MessageWriter<AudioCommandMessage>,
) {
    for entity in &entities {
        commands.entity(entity).try_despawn();
    }
    commands.remove_resource::<AttractRun>();
    commands.remove_resource::<AttractAssets>();
    audio.write(AudioCommandMessage::StopMovieAudio);
}

/// Starts the title music at full volume for the opening.
fn play_title_music(media: &mut Media) {
    media
        .audio
        .write(AudioCommandMessage::SetMusicVolume { value: 0x7f });
    media
        .audio
        .write(AudioCommandMessage::PlayMusic { track: TITLE_MUSIC });
}
