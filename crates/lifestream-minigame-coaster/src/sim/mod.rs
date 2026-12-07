//! Runs the Speed Square ride at 60 ticks per second without the engine.
//!
//! Each tick reads the held buttons, moves the camera along the track,
//! updates the visible world triangles and rail segments, spawns and updates
//! the actors and builds the HUD state. The view reads the draw state of the
//! last tick: the visible lists before the removals, the drawn actors, the
//! popup, the sight, the beams and the fade.
//!
//! # Tick order
//!
//! 1. Input: pause toggle, cursor, fire and beam power.
//! 2. Camera: track point at the track position with offset `-100`, then the
//!    track position advances by the speed; the camera pitch changes the speed.
//! 3. Visibility: the new steps add their triangles and rail segments.
//! 4. Draw state: visible lists and the score popup.
//! 5. Visibility: the new steps remove their triangles and rail segments.
//! 6. Actors: record spawns, the sight and beams, then every actor.
//! 7. Sound volumes of the rail rumble and the beam.

pub(crate) mod actors;
pub(crate) mod input;
pub(crate) mod math;
pub(crate) mod sound;
pub(crate) mod track;
mod visibility;

use actors::{play_effect, ActorWorld, Actors, Popup};
use input::{CoasterInput, DOWN, LEFT, OK, RIGHT, START, UP};
use lifestream_fixed::{Angle, Trig};
use sound::SoundCue;
use track::{track_point, View};
use visibility::Visible;

use lifestream_formats::minigame::coaster::CoasterData;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Music of the ride.
const MUSIC: u16 = 0x37;
/// Rail rumble loop on channel 3.
const RUMBLE_SOUND: u16 = 0x177;
/// Beam loop on channel 4.
const BEAM_SOUND: u16 = 0x22b;
const PAUSE_SOUND: i32 = 0x3b;
/// Start speed in 1/65536 track points per tick.
const START_SPEED: i32 = 10000;
/// Speed from which the rail rumble plays.
const RUMBLE_SPEED: i32 = 0x4000;
/// Highest speed that a downhill pitch reaches.
const DOWNHILL_LIMIT: i32 = 120000;
/// Lowest speed that an uphill pitch reaches.
const UPHILL_LIMIT: i32 = 43000;
/// Track offset of the camera from the rail midpoint.
const CAMERA_OFFSET: i32 = -100;
/// Full beam power.
const FULL_POWER: i32 = 0x80;
/// Lowest beam power while firing.
const MIN_POWER: i32 = 8;
/// Cursor movement per tick in 320 by 240 pixels.
const CURSOR_STEP: i32 = 10;
/// Cursor limits in 320 by 240 pixels.
const CURSOR_LIMIT: (i32, i32) = (320, 240);
/// Volume of the rail rumble at speed.
const RUMBLE_VOLUME: i32 = 0x7f;
/// Track points before the track end where the ride ends.
const END_MARGIN: i32 = 16;
/// Popup turn per tick.
const POPUP_TURN: [i16; 3] = [5, 0x28, 0];
/// Ticks of the popup before it blinks.
const POPUP_BLINK: i32 = 0x32;
/// Model that hides the popup.
const POPUP_HIDDEN_MODEL: i32 = 0x5b;

/// Returns 15-bit random values like the ride's random source.
pub(crate) trait RideRandom {
    /// Returns a random value in `0..0x8000`.
    fn next(&mut self) -> i32;
}

impl RideRandom for SmallRng {
    fn next(&mut self) -> i32 {
        self.random_range(0..0x8000)
    }
}

/// Holds the popup of a tick.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PopupDraw {
    /// Model of the killed actor.
    pub model: i32,
    /// Rotation X, Y and Z.
    pub rotation: [i16; 3],
    /// Points of the kill.
    pub points: i32,
}

/// Holds the beams of a tick.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BeamDraw {
    /// Muzzle points in 640 by 480 pixels.
    pub muzzles: [(i32, i32); 2],
    /// Beam power `8..=0x80`.
    pub power: i32,
    /// Beam texture `0..=2`.
    pub texture: u8,
}

/// Holds the ride state.
pub(crate) struct CoasterSim {
    /// Ride data.
    pub data: Arc<CoasterData>,
    /// Camera of the last tick.
    pub view: View,
    /// Track position of the camera in 1/65536 track points.
    track_position: u32,
    /// Ride speed in 1/65536 track points per tick.
    pub speed: i32,
    /// Steps passed; a step is four track points.
    pub step: i32,
    /// Visible lists.
    visible: Visible,
    /// Actor slots with the spawn template and the next spawn record.
    pub actors: Actors,
    /// Kill points of the ride; [`Self::result`] returns them to the field.
    pub score: i32,
    /// Beam power `8..=0x80`.
    pub power: i32,
    /// Cursor in 320 by 240 pixels.
    pub cursor: (i32, i32),
    /// Fire countdown: a shot fires when it is zero.
    fire_countdown: u8,
    /// Whether a shot fired this tick.
    fired: bool,
    /// Beam texture `0..=2`.
    beam_texture: u8,
    /// Whether the beam loop plays.
    beam_playing: bool,
    /// Beam power last sent to the beam loop; `0` when silent.
    beam_level: i32,
    /// Volume of channel 4.
    beam_volume: i32,
    /// Volume of channel 3.
    rumble_volume: i32,
    /// Whether the ride is paused.
    pub paused: bool,
    /// Ticks that Start is held.
    start_held: i32,
    /// Whether the ride draws.
    pub drawing: bool,
    /// Whether the end actor finished.
    quit: bool,
    /// Score popup.
    popup: Popup,
    /// Effect channel of the last sound effect.
    sound_channel: u8,
    /// Ticks since the ride started.
    clock: i32,
    /// World triangle ids drawn in the last tick.
    pub drawn_world: Vec<u16>,
    /// Rail segments drawn in the last tick.
    pub drawn_rails: Vec<u16>,
    /// Popup drawn in the last tick.
    pub popup_draw: Option<PopupDraw>,
    /// Beams drawn in the last tick.
    pub beam_draw: Option<BeamDraw>,
    /// Fade alpha drawn in the last tick.
    pub fade: Option<u8>,
    /// Sound requests; presentation drains them.
    pub sounds: Vec<SoundCue>,
}

impl CoasterSim {
    /// Builds the ride at the track start and requests the music and the
    /// rail rumble.
    pub(crate) fn new(data: Arc<CoasterData>) -> Self {
        let sounds = vec![
            SoundCue::Music(MUSIC),
            SoundCue::ChannelVolume {
                channel: 3,
                volume: 0,
            },
            SoundCue::Channel {
                channel: 3,
                id: RUMBLE_SOUND,
            },
        ];
        Self {
            data,
            view: View::default(),
            track_position: 0,
            speed: START_SPEED,
            step: 0,
            visible: Visible::new(),
            actors: Actors::new(),
            score: 0,
            power: FULL_POWER,
            cursor: (CURSOR_LIMIT.0 / 2, CURSOR_LIMIT.1 / 2),
            fire_countdown: 0,
            fired: false,
            beam_texture: 0,
            beam_playing: false,
            beam_level: 0,
            beam_volume: 0,
            rumble_volume: 0,
            paused: false,
            start_held: 0,
            drawing: false,
            quit: false,
            popup: Popup::default(),
            sound_channel: 0,
            clock: 0,
            drawn_world: Vec::new(),
            drawn_rails: Vec::new(),
            popup_draw: None,
            beam_draw: None,
            fade: None,
            sounds,
        }
    }

    /// Returns true when the ride ends: the camera reached the track end or
    /// the end actor finished.
    pub(crate) fn finished(&self) -> bool {
        let length = self.data.rails[0].len() as i32;
        length - END_MARGIN < self.step.wrapping_mul(4) || self.quit
    }

    /// Returns the score that the field receives.
    pub(crate) fn result(&self) -> u16 {
        self.score as u16
    }

    /// Requests the sounds of the ride end: the music stops and the effect
    /// channels go silent.
    pub(crate) fn end_sounds(&mut self) {
        self.sounds.push(SoundCue::StopMusic);
        self.sounds.push(SoundCue::EffectsVolume(0));
    }

    /// Runs a tick with the held buttons.
    pub(crate) fn tick(&mut self, input: &CoasterInput, rng: &mut SmallRng) {
        if self.finished() {
            return;
        }
        self.fade = None;
        self.beam_draw = None;
        self.popup_draw = None;
        self.input(input);
        if self.paused {
            self.drawn_world.clear();
            self.drawn_rails.clear();
            self.actors.drawn.clear();
            self.rumble_volume = 0;
            self.beam_volume = 0;
        } else {
            self.ride(rng);
        }
        self.sounds.push(SoundCue::ChannelVolume {
            channel: 3,
            volume: self.rumble_volume as u16,
        });
        self.sounds.push(SoundCue::ChannelVolume {
            channel: 4,
            volume: self.beam_volume as u16,
        });
        self.clock += 1;
    }

    /// Reads the cursor, fire and pause buttons.
    fn input(&mut self, input: &CoasterInput) {
        if !self.paused {
            let (mut x, mut y) = self.cursor;
            if input.held(DOWN) {
                y += CURSOR_STEP;
            }
            if input.held(UP) {
                y -= CURSOR_STEP;
            }
            if input.held(LEFT) {
                x -= CURSOR_STEP;
            }
            if input.held(RIGHT) {
                x += CURSOR_STEP;
            }
            self.fired = false;
            if input.held(OK) {
                self.beam_sound(self.power);
                self.beam_playing = true;
                if MIN_POWER < self.power {
                    self.power -= 1;
                }
                if self.fire_countdown == 0 {
                    self.fire_countdown = 1;
                    self.fired = true;
                    self.beam_texture = (self.beam_texture + 1) % 3;
                } else {
                    self.fire_countdown -= 1;
                }
            } else {
                if self.beam_playing {
                    self.beam_sound(0);
                    self.beam_playing = false;
                }
                if self.power < FULL_POWER {
                    self.power += 1;
                }
            }
            self.cursor = (x.clamp(0, CURSOR_LIMIT.0), y.clamp(0, CURSOR_LIMIT.1));
        }
        if input.held(START) {
            self.start_held += 1;
        } else {
            self.start_held = 0;
        }
        if self.start_held == 1 {
            self.paused = !self.paused;
            play_effect(&mut self.sounds, &mut self.sound_channel, PAUSE_SOUND);
        }
    }

    /// Starts, tunes or stops the beam loop on channel 4.
    ///
    /// The power sets the tempo offset (as a signed byte) and the volume.
    fn beam_sound(&mut self, power: i32) {
        if self.beam_level == 0 && 0 < power {
            self.sounds.push(SoundCue::Channel {
                channel: 4,
                id: BEAM_SOUND,
            });
        }
        if power < 1 {
            self.sounds.push(SoundCue::Channel { channel: 4, id: 0 });
            self.beam_level = 0;
        } else {
            self.beam_volume = power;
            self.sounds.push(SoundCue::ChannelTempo {
                channel: 4,
                tempo: power as i8,
            });
            self.beam_level = power;
        }
    }

    /// Runs the camera, the visibility, the popup and the actors of an
    /// unpaused tick.
    fn ride(&mut self, rng: &mut SmallRng) {
        let data = Arc::clone(&self.data);
        let point = track_point(&data, self.track_position, CAMERA_OFFSET);
        self.track_position = self.track_position.wrapping_add(self.speed as u32);
        self.view = View::new(&point);
        let mut pitch = point.rotation[0];
        if pitch < 0 {
            pitch += 0x1000;
        }
        let slope = Trig::F64Trunc.sin(Angle(pitch)).0 / 15;
        if 0 < slope && UPHILL_LIMIT < self.speed {
            self.speed -= slope;
        }
        if slope < 0 && self.speed < DOWNHILL_LIMIT {
            self.speed -= slope;
        }

        self.step += self.visible.add(&data, self.speed);
        self.drawn_world.clone_from(&self.visible.world);
        self.drawn_rails.clone_from(&self.visible.rails);
        self.update_popup();
        self.visible.remove(&data);

        if self.fired {
            self.beam_draw = Some(BeamDraw {
                muzzles: self.actors.muzzles,
                power: self.power,
                texture: self.beam_texture,
            });
        }
        let mut world = ActorWorld {
            data: &data,
            view: &self.view,
            track_position: self.track_position,
            step: self.step,
            speed: &mut self.speed,
            score: &mut self.score,
            power: self.power,
            fired: self.fired,
            cursor: self.cursor,
            popup: &mut self.popup,
            fade: &mut self.fade,
            drawing: &mut self.drawing,
            quit: &mut self.quit,
            clock: self.clock,
            sounds: &mut self.sounds,
            sound_channel: &mut self.sound_channel,
            rng,
        };
        self.actors.update(&mut world);
        self.rumble_volume = if RUMBLE_SPEED <= self.speed {
            RUMBLE_VOLUME
        } else {
            0
        };
    }

    /// Turns the score popup, records its draw and counts it down.
    fn update_popup(&mut self) {
        let popup = &mut self.popup;
        if popup.model == 0 || popup.model == POPUP_HIDDEN_MODEL {
            return;
        }
        for (angle, turn) in popup.rotation.iter_mut().zip(POPUP_TURN) {
            *angle = angle.wrapping_add(turn);
        }
        if popup.visible {
            self.popup_draw = Some(PopupDraw {
                model: popup.model,
                rotation: popup.rotation,
                points: popup.points,
            });
        }
        popup.timer -= 1;
        if popup.timer < POPUP_BLINK {
            popup.visible = !popup.visible;
        }
        if popup.timer == 0 {
            popup.model = 0;
        }
    }
}
