//! Simulates the submarine minigame without the engine.
//!
//! [`SubmarineSim`] owns the run: the map cells and mines, the player
//! submarine and its camera, the enemy submarines, the torpedoes, the sonar
//! pulse, the timer, the result and the HUD sprite records. The scene calls
//! [`SubmarineSim::tick`] 30 times per second with the pad state; the view
//! reads the state after the tick and drains [`SubmarineSim::sounds`].
//!
//! # Tick order
//!
//! | Step | Runs while |
//! | --- | --- |
//! | Pulse start, pause and pause menu input | Always |
//! | Player input and camera presets | Not paused |
//! | Camera transition | Not paused and a transition runs |
//! | Player motion and collision | Neither paused nor ended |
//! | Terrain easing and mine timers | Not paused |
//! | Sonar pulse growth | Always |
//! | Enemy steering, motion, lock-on | Steering always, the rest neither paused nor ended |
//! | Torpedoes | Neither paused nor ended |
//! | Shake | Not paused |
//! | Sound mix and HUD | Not paused; warnings until the end |
//! | Timer and result | Not paused |
//!
//! # Coordinate space
//!
//! Positions use Q12 world units (world units times 4096) with Y pointing
//! down. Angles use `0x1000` units per turn.

pub(crate) mod camera;
pub(crate) mod enemy;
pub(crate) mod hud;
pub(crate) mod input;
pub(crate) mod map;
pub(crate) mod math;
pub(crate) mod player;
pub(crate) mod sound;
pub(crate) mod torpedo;

use self::{
    camera::Camera,
    enemy::{Enemy, ENEMY_COUNT},
    hud::Hud,
    map::Map,
    player::Player,
    sound::{Sound, ENGINE_SOUND, PING_SOUND, TORPEDO_SOUND},
    torpedo::{Torpedo, TORPEDO_COUNT},
};
use crate::data;
use lifestream_fixed::{Angle, Trig};

use lifestream_vfs::Language;
use rand::rngs::SmallRng;
use std::array;

/// Units the timer advances per second: the original adds 60 per wall-clock second.
const UNITS_PER_SECOND: i32 = 60;
const TICKS_PER_SECOND: u32 = 30;
/// End delay of the story mission in timer units.
const STORY_END_DELAY: i32 = 900;
/// End delay of the Gold Saucer missions in timer units.
const GOLD_END_DELAY: i32 = 1200;
const STORY_MUSIC: u16 = 0x46;
/// Chase music of every mission.
const CHASE_MUSIC: u16 = 0x58;

/// Names the result of a mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The mission runs.
    Running,
    /// The target sank: success.
    Success,
    /// The hull broke.
    Sunk,
    /// The time ran out.
    TimeUp,
    /// The player quit through the pause menu.
    Quit,
}

impl Outcome {
    /// Reports whether the mission ended with a result: success, sunk or time up.
    ///
    /// A quit ends the scene at once and is not a mission result.
    pub(crate) fn ended(&self) -> bool {
        matches!(self, Self::Success | Self::Sunk | Self::TimeUp)
    }
}

/// Names the pause state of the run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Pause {
    /// The run moves.
    #[default]
    Off,
    /// The run is paused without the menu.
    Paused,
    /// The pause menu is open.
    Menu {
        /// Whether the cursor rests on "quit".
        quit: bool,
    },
}

/// Holds the submarine run.
pub(crate) struct SubmarineSim {
    /// Mission index: `0` story, `1..=5` Gold Saucer.
    pub mission: usize,
    /// Map cells.
    pub map: Map,
    /// Player submarine.
    pub player: Player,
    /// Chase camera: angle offsets, distance behind the submarine and focal length.
    pub camera: Camera,
    /// Enemy slots.
    pub enemies: [Enemy; ENEMY_COUNT],
    /// Torpedo slots: `0..16` player, `16..32` enemy.
    pub torpedoes: [Torpedo; TORPEDO_COUNT],
    /// Number of active enemies at start.
    pub enemy_count: i32,
    /// Number of enemies that sank to the floor.
    pub sunk: i32,
    /// Number of enemies sinking.
    pub sinking: i32,
    /// Total hull of the active enemies at start.
    pub enemy_hull: i32,
    /// Number of player torpedoes that missed.
    pub misses: i32,
    /// Whether enemies fire.
    pub enemy_fire: bool,
    /// Whether a sonar pulse expands.
    pub pulse_active: bool,
    /// Sonar pulse radius in world units.
    pub pulse_radius: i32,
    /// Ticks since the pulse started.
    pub pulse_age: i32,
    /// Pulse age of the last drawn frame; mine echoes fade with it.
    pub echo_age: i32,
    /// Shake amplitude.
    pub shake: i32,
    /// Shake amplitude change per tick.
    pub shake_decay: i32,
    /// Horizontal and vertical shake phase in angle units.
    pub shake_phase: [i16; 2],
    /// Screen shake offset in pixels of the 640 by 480 frame.
    pub shake_offset: [i16; 2],
    /// Timer units elapsed.
    pub elapsed: i32,
    /// Timer units left.
    pub remaining: i32,
    /// Time limit in timer units.
    pub time_limit: i32,
    /// End delay left in timer units.
    pub end_delay: i32,
    /// Remaining time at a success, the score's time bonus.
    pub time_bonus: i32,
    /// Ticks within the current second of the timer.
    pub second_ticks: u32,
    /// Pause state of the run; Start and Select change it.
    pub pause: Pause,
    /// Mission result.
    pub outcome: Outcome,
    /// Whether the scene returns to the field.
    pub finished: bool,
    /// HUD sprite records and overlay state.
    pub hud: Hud,
    /// Whether the warning loop sound plays.
    pub warning_playing: bool,
    /// Last whole second the story music cue saw.
    pub music_second: i32,
    /// Far plane distance in world units; it shrinks during the end camera.
    pub far: f32,
    /// Held pad bits.
    pub held: u32,
    /// Pad bits pressed this tick.
    pub pressed: u32,
    /// Sound requests of the tick.
    pub sounds: Vec<Sound>,
}

impl SubmarineSim {
    /// Creates the run of a mission and runs the start of the original
    /// module: map, player, mines, torpedoes, sounds and the first HUD state.
    ///
    /// The mine positions draw from `rng`.
    pub(crate) fn new(mission: usize, language: &Language, rng: &mut SmallRng) -> Self {
        let mission = mission.min(data::MISSIONS.len() - 1);
        let story = mission == 0;
        let mut sim = Self {
            mission,
            map: Map::new(&data::MISSIONS[mission]),
            player: Player::default(),
            camera: Camera::default(),
            enemies: Default::default(),
            torpedoes: array::from_fn(|_| Torpedo::default()),
            enemy_count: 0,
            sunk: 0,
            sinking: 0,
            enemy_hull: 0,
            misses: 0,
            enemy_fire: true,
            pulse_active: false,
            pulse_radius: 0,
            pulse_age: 0,
            echo_age: 0,
            shake: 0,
            shake_decay: data::SHAKE_DECAY,
            shake_phase: [0; 2],
            shake_offset: [0; 2],
            elapsed: 0,
            remaining: 0,
            time_limit: data::HEADER.time_limit,
            end_delay: if story {
                STORY_END_DELAY
            } else {
                GOLD_END_DELAY
            },
            time_bonus: 0,
            second_ticks: 0,
            pause: Pause::Off,
            outcome: Outcome::Running,
            finished: false,
            hud: Hud::new(language),
            warning_playing: false,
            music_second: -1,
            far: 65536.0,
            held: 0,
            pressed: 0,
            sounds: Vec::new(),
        };
        sim.start_sounds(story);
        sim.load_enemies(&data::MISSIONS[mission]);
        sim.place_player(&data::HEADER.player);
        sim.hud.set_banner(story, sim.enemy_count);
        let mines = data::HEADER.mine_count.min(500);
        sim.scatter_mines(mines, rng);
        sim.clear_torpedoes();
        sim.map.list_mines(data::HEADER.mine_count);
        // The module runs one motion, camera and HUD step before the first
        // frame.
        sim.move_player();
        sim.update_view();
        sim.steer_enemies();
        sim.update_enemies();
        sim.update_hud();
        sim.enemy_fire = false;
        sim.remaining = sim.time_limit;
        sim
    }

    /// Queues the start sounds: channel volumes, the engine loops and the music.
    fn start_sounds(&mut self, story: bool) {
        self.sounds.extend([
            Sound::MusicVolume(1),
            Sound::Volume {
                channel: 1,
                volume: 0x7e,
            },
            Sound::Volume {
                channel: 2,
                volume: 1,
            },
            Sound::Volume {
                channel: 3,
                volume: 1,
            },
            Sound::Volume {
                channel: 4,
                volume: 0x7e,
            },
            Sound::Play {
                channel: 2,
                id: ENGINE_SOUND,
            },
            Sound::Play {
                channel: 3,
                id: TORPEDO_SOUND,
            },
        ]);
        if story {
            self.sounds.extend([
                Sound::MusicVolumeFrom {
                    ticks: 0x3fc,
                    start: 0x40,
                    volume: 1,
                },
                Sound::Music(STORY_MUSIC),
            ]);
        } else {
            self.sounds.push(Sound::Music(CHASE_MUSIC));
        }
    }

    /// Returns whether the mission is the story mission.
    pub(crate) fn story(&self) -> bool {
        self.mission == 0
    }

    /// Runs a tick with the held and newly pressed pad bits.
    pub(crate) fn tick(&mut self, held: u32, pressed: u32) {
        if self.finished {
            return;
        }
        self.held = held;
        self.pressed = pressed;
        if !self.outcome.ended() && self.pause == Pause::Off && !self.pulse_active {
            self.pulse_active = true;
            self.sounds.push(Sound::Play {
                channel: 1,
                id: PING_SOUND,
            });
            self.pulse_age = 0;
            self.hud.radar_sweep = 0x10;
        }
        self.pause_input();
        if self.finished {
            return;
        }
        if self.pause == Pause::Off {
            self.hud.overlay &= !7;
            self.control();
        }
        self.update_view();
        if self.pause == Pause::Off && !self.outcome.ended() {
            self.move_player();
        }
        if self.pause == Pause::Off {
            self.map.ease();
        }
        self.grow_pulse();
        self.steer_enemies();
        if self.pause == Pause::Off && !self.outcome.ended() {
            self.update_enemies();
        }
        self.select_target();
        if self.pause == Pause::Off && !self.outcome.ended() {
            self.update_torpedoes();
        }
        if self.pause == Pause::Off {
            self.update_shake();
            if !self.outcome.ended() {
                self.mix_torpedo_sound();
                self.mix_enemy_sound();
            }
            self.update_hud();
        }
        if !self.outcome.ended() {
            self.update_warnings();
        }
        self.music_cues();
        self.update_timer();
    }

    /// Handles start (pause), select (pause menu) and the menu cursor.
    fn pause_input(&mut self) {
        use input::{CIRCLE, LEFT, RIGHT, SELECT, START};
        if !self.outcome.ended() && self.pressed & START != 0 {
            // Start toggles the pause and closes the menu.
            self.pause = if self.pause == Pause::Off {
                Pause::Paused
            } else {
                Pause::Off
            };
            self.hud.overlay = 5;
            self.sounds.push(Sound::PauseAll(self.pause != Pause::Off));
        }
        if !self.story() && self.pause != Pause::Off && self.pressed & SELECT != 0 {
            let open = !matches!(self.pause, Pause::Menu { .. });
            self.pause = if open {
                Pause::Menu { quit: false }
            } else {
                Pause::Paused
            };
            self.hud.overlay = if open { 2 } else { 5 };
        }
        if let Pause::Menu { quit } = self.pause.clone() {
            if self.pressed & (LEFT | RIGHT | CIRCLE) != 0 {
                self.sounds.push(Sound::Cursor);
                if self.pressed & LEFT != 0 {
                    self.pause = Pause::Menu { quit: true };
                } else if self.pressed & RIGHT != 0 {
                    self.pause = Pause::Menu { quit: false };
                } else if !quit {
                    self.pause = Pause::Paused;
                    self.hud.overlay = 5;
                } else {
                    self.outcome = Outcome::Quit;
                    self.finished = true;
                }
            }
        }
    }

    /// Queues the story music cues and the warning-driven music volume.
    fn music_cues(&mut self) {
        let second = self.elapsed / UNITS_PER_SECOND;
        if self.story() && second != self.music_second {
            // The original repeats these commands every frame of the second;
            // the port sends them once when the second starts.
            if second == 0x10 {
                self.sounds.push(Sound::MusicVolumeTransition {
                    ticks: 0x1e,
                    volume: 1,
                });
            }
            if second == 0x11 {
                self.sounds.push(Sound::Music(CHASE_MUSIC));
            }
        }
        self.music_second = second;
        if second == 0x11 {
            self.enemy_fire = true;
        }
        if !self.outcome.ended() && second > 0x11 {
            self.sounds.push(Sound::MusicVolumeTransition {
                ticks: 8,
                volume: u16::from(self.hud.warning_volume),
            });
        }
    }

    /// Advances the timer and decides the result.
    fn update_timer(&mut self) {
        let mut step = 0;
        if self.pause == Pause::Off {
            self.second_ticks += 1;
            if self.second_ticks >= TICKS_PER_SECOND {
                self.second_ticks = 0;
                step = UNITS_PER_SECOND;
            }
        }
        self.elapsed += step;
        self.remaining = self.time_limit - self.elapsed;
        if !self.outcome.ended() {
            let lead_sunk = !self.enemies[0].afloat();
            let all_sunk = self.enemy_count <= self.sunk + self.sinking;
            let mut outcome = Outcome::Running;
            if self.player.hull < 1 {
                outcome = Outcome::Sunk;
            }
            if self.time_limit < self.elapsed {
                outcome = Outcome::TimeUp;
            }
            if (self.story() && lead_sunk) || all_sunk {
                outcome = Outcome::Success;
            }
            match outcome {
                Outcome::Success => {
                    self.hud.overlay = 8;
                    self.time_bonus = self.remaining;
                }
                Outcome::Sunk => {
                    self.shake += data::SHAKE_KICK * 2;
                    self.shake_decay = -0x10;
                    self.hud.overlay = 0x110;
                }
                Outcome::TimeUp => self.hud.overlay = 0x120,
                Outcome::Running | Outcome::Quit => {}
            }
            if outcome != Outcome::Running {
                self.outcome = outcome;
                self.end_camera();
                self.enemy_fire = false;
                self.sounds.extend([
                    Sound::EffectsVolumeTransition {
                        ticks: 300,
                        volume: 0,
                    },
                    Sound::MusicVolumeTransition {
                        ticks: 300,
                        volume: 0,
                    },
                ]);
            }
            return;
        }
        self.end_delay -= step;
        if self.end_delay < 1 {
            self.finished = true;
        }
        if self.story() {
            if self.outcome == Outcome::TimeUp && self.end_delay < 0x1c3 {
                self.hud.overlay = 0x10;
            }
        } else {
            if self.end_delay < 0x259 {
                self.hud.set_tally(self.sunk + self.sinking);
                self.hud.overlay = (self.hud.overlay & !0x38) | 0x40;
            }
            if self.end_delay < 0x1c3 {
                let score = self.score();
                self.hud.set_score(score);
                self.hud.overlay = (self.hud.overlay & !0x38) | 0x80;
            }
        }
    }

    /// Returns the Gold Saucer score: enemy hull destroyed, player hull,
    /// time bonus and `100` per missed torpedo off, clamped to `0..=99999`.
    fn score(&self) -> i32 {
        let left: i32 = self
            .enemies
            .iter()
            .filter(|enemy| enemy.afloat())
            .map(|enemy| enemy.hull)
            .sum();
        (self.enemy_hull - left + self.player.hull + self.time_bonus - self.misses * 100)
            .clamp(0, 99999)
    }

    /// Returns whether the mission ended in success.
    pub(crate) fn success(&self) -> bool {
        self.outcome == Outcome::Success
    }

    /// Advances the screen shake.
    fn update_shake(&mut self) {
        self.shake_phase[0] = (self.shake_phase[0].wrapping_add(data::SHAKE_SPEED_X)) & 0xfff;
        self.shake_phase[1] = (self.shake_phase[1].wrapping_add(data::SHAKE_SPEED_Y)) & 0xfff;
        let offset = |phase: i16, amplitude: i32| {
            let value = amplitude.wrapping_mul(Trig::DegreesF64Trunc.sin(Angle::from(phase)).0);
            // The original rounds with a `0xfff` bias before the 20-bit shift.
            ((value + if value < 0 { 0xfff } else { 0 }) >> 20) as i16
        };
        self.shake_offset = [
            offset(self.shake_phase[0], self.shake),
            offset(self.shake_phase[1], self.shake),
        ];
        self.shake = (self.shake + self.shake_decay).max(0);
    }

    /// Adds a shake of `kicks` times the shake kick.
    pub(crate) fn kick(&mut self, kicks: i32) {
        self.shake += data::SHAKE_KICK * kicks;
    }

    /// Grows the sonar pulse and ages its echoes.
    fn grow_pulse(&mut self) {
        if self.pulse_active {
            let mut radius = self.pulse_radius + self.camera.preset_values.pulse_speed;
            if self.camera.preset_values.lock_range + self.camera.preset_values.pulse_width < radius
            {
                radius = 1;
                self.pulse_active = false;
            }
            self.pulse_radius = radius;
        }
        self.echo_age = self.pulse_age;
        self.pulse_age += 1;
    }
}
