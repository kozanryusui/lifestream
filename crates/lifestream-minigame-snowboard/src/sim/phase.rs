//! Runs the phases of a snowboard run.
//!
//! | Phase | Behavior |
//! | --- | --- |
//! | [`Phase::Reset`] | Gold Saucer: resets the course and the sound, starts the music |
//! | [`Phase::FadeIn`] | Fades an opaque gray from black to white |
//! | [`Phase::Intro`] | Fades the white out, swings the camera; Start skips |
//! | [`Phase::Race`] | Runs the race until the goal step |
//! | [`Phase::Coast`] | Story: rides to the exit with the exit camera |
//! | [`Phase::StoryFinish`] | Story: jumps off the exit and fades to white |
//! | [`Phase::StoryBlackout`] | Story: fades the white to black and ends |
//! | [`Phase::GoalSlide`] | Gold Saucer: stops the rider |
//! | [`Phase::GoalWait`] | Gold Saucer: orbits the camera, then scores |
//! | [`Phase::PracticeResult`] | Gold Saucer: shows the score panel |
//! | [`Phase::CourseResult`] | Gold Saucer: shows the time records |
//! | [`Phase::ResultMenu`] | Gold Saucer: try again or exit |
//! | [`Phase::RetryFade`] | Gold Saucer: fades to white and saves the ghost |
//! | [`Phase::RetryReset`] | Gold Saucer: restarts the course |
//! | [`Phase::QuitFade`] | Gold Saucer: fades to black and ends |

use super::{hud::Fade, input, math::Mat3q, sound::Sound, SnowboardSim};
use crate::{
    data,
    tables::{RiderState, DEEP_SNOW, GOAL},
};

use rand::rngs::SmallRng;

/// Names a phase of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Resets the Gold Saucer course.
    Reset,
    /// Fades from black to white.
    FadeIn,
    /// Intro camera.
    Intro,
    /// Runs the race until the goal step.
    Race,
    /// Story exit ride.
    Coast,
    /// Story exit jump and white fade.
    StoryFinish,
    /// Story fade to black.
    StoryBlackout,
    /// Gold Saucer goal stop.
    GoalSlide,
    /// Gold Saucer camera orbit before the results.
    GoalWait,
    /// Gold Saucer score panel.
    PracticeResult,
    /// Gold Saucer time records.
    CourseResult,
    /// Gold Saucer result menu.
    ResultMenu,
    /// Gold Saucer retry fade.
    RetryFade,
    /// Gold Saucer course restart.
    RetryReset,
    /// Gold Saucer quit fade.
    QuitFade,
}

/// Music track of the Gold Saucer run.
const GOLD_MUSIC: u16 = 0x2c;
/// Music track of the Gold Saucer results.
const RESULT_MUSIC: u16 = 0x2e;
/// Music track of the story run.
const STORY_MUSIC: u16 = 0x41;
/// Factor that extends the course draw distance beyond the original.
const DRAW_DISTANCE_FACTOR: i16 = 4;

impl SnowboardSim {
    /// Starts the run: the story run places the rider and starts its sound,
    /// the Gold Saucer run resets the course.
    pub(crate) fn start(&mut self) {
        if self.run.story {
            self.sounds.extend([
                Sound::EffectsPan(0x40),
                Sound::EffectsVolume(0x7f),
                Sound::EffectsTempo(0),
                Sound::Music(STORY_MUSIC),
                Sound::MusicVolume(0x7f),
            ]);
            self.begin_course(0, 0, RiderState::Start);
            self.slope = 0;
            self.segment_heading = 0;
            self.counter = 0;
            self.phase = Phase::FadeIn;
        } else {
            self.phase = Phase::Reset;
        }
    }

    /// Runs the current phase for a tick.
    pub(crate) fn run_phase(&mut self, rng: &mut SmallRng) {
        match self.phase {
            Phase::Reset => self.reset_phase(),
            Phase::FadeIn => {
                self.hud.fades.push(Fade::Opaque(gray(self.counter)));
                self.counter += 4;
                if self.counter > 0xff {
                    self.counter = 0;
                    self.phase = Phase::Intro;
                }
            }
            Phase::Intro => self.intro(rng),
            Phase::Race => self.race(rng),
            Phase::Coast => self.coast(rng),
            Phase::StoryFinish => self.story_finish(rng),
            Phase::StoryBlackout => {
                self.story_fade -= 4;
                self.hud.fades.push(Fade::Opaque(gray(self.story_fade)));
                if self.story_fade < 1 {
                    self.finished = true;
                }
            }
            Phase::GoalSlide => self.goal_slide(rng),
            Phase::GoalWait => self.goal_wait(rng),
            Phase::PracticeResult => self.practice_result(rng),
            Phase::CourseResult => self.course_result(rng),
            Phase::ResultMenu => self.result_menu(rng),
            Phase::RetryFade => self.retry_fade(rng),
            Phase::RetryReset => {
                self.sounds.push(Sound::Music(GOLD_MUSIC));
                self.begin_course(0, 0, RiderState::Start);
                self.hud.fades.push(Fade::Opaque(0x00ff_ffff));
                self.phase = Phase::Intro;
            }
            Phase::QuitFade => self.quit_fade(rng),
        }
    }

    /// Clears the pad bits so the rider coasts.
    fn clear_pad(&mut self) {
        self.held_bits = 0;
        self.pressed_bits = 0;
    }

    /// Resets the Gold Saucer course, the sound channels and the music.
    fn reset_phase(&mut self) {
        self.sounds.extend([
            Sound::MusicVolume(0x7f),
            Sound::StopChannels,
            Sound::EffectsVolume(0x7f),
            Sound::EffectsTempo(0),
        ]);
        self.begin_course(0, 0, RiderState::Start);
        self.sounds.push(Sound::MusicVolume(0));
        self.sounds.push(Sound::Music(GOLD_MUSIC));
        self.hud.fades.push(Fade::Opaque(0));
        self.phase = Phase::FadeIn;
    }

    /// Runs the rider handlers and adds the rider to the draw list;
    /// `handlers` runs the state handler, `shadow` adds the board shadow.
    fn rider_step(&mut self, handlers: bool, shadow: bool, rng: &mut SmallRng) {
        if handlers {
            self.rider_tick(rng);
        }
        if self.frame_draw.scene {
            self.draw_rider();
            if shadow {
                self.draw_shadow();
            }
        }
    }

    /// Returns the number of course pieces drawn ahead of the current step.
    ///
    /// The course data gives the step's draw count minus one. Lifestream
    /// draws four times as many pieces as the original to extend the view
    /// distance.
    fn draw_count(&self) -> i16 {
        self.run
            .step(self.track.course, self.track.step)
            .map_or(1, |step| i16::from(step.draw) + 1)
            * DRAW_DISTANCE_FACTOR
    }

    /// Intro: fades the white out and swings the camera to its race place.
    fn intro(&mut self, rng: &mut SmallRng) {
        if self.pressed_bits & input::START != 0 {
            self.script.fire(0);
            self.counter = 0xff;
            if !self.run.story {
                self.sounds.push(Sound::MusicVolume(0x7f));
            }
        }
        self.counter += 1;
        let counter = self.counter;
        if counter < 0x80 {
            self.hud.fades.push(Fade::White(0x100 - counter * 2));
            if !self.run.story {
                self.sounds.push(Sound::MusicVolume(counter as u16));
            }
        }
        if counter < 0x100 {
            let scaled = |range: i32| ((counter * range) as u32 >> 8) as i16;
            self.camera.script[0] = scaled(0x60) - 0x20;
            self.camera.script[1] = 0x1000 - scaled(0x800);
            self.camera.script[2] = 0;
            self.camera.script[4] = 0;
            self.camera.script[5] = scaled(0x40) + 0x40;
            self.camera.script[6] = scaled(0xe0) + 0x60;
        } else {
            self.camera.script = data::INTRO_CAMERA_END;
        }
        self.save_place();
        self.track_rider();
        self.update_origin();
        self.fixed_camera();
        self.walk_course(1, 2, rng);
        self.rider_step(true, true, rng);
        if self.body.state != RiderState::Start && self.counter > 0xff {
            self.phase = Phase::Race;
            if self.run.story {
                self.clock = true;
            } else {
                self.counter = 0;
            }
        }
    }

    /// Race: physics, course walk, rider, ghost and the goal check.
    fn race(&mut self, rng: &mut SmallRng) {
        self.save_place();
        self.running = !self.paused;
        if self.running {
            self.physics();
        }
        let count = self.draw_count();
        self.walk_course(1, count, rng);
        if self.running {
            self.follow_tilt();
        }
        self.rider_step(self.running, true, rng);
        if self.running && !(self.time_attack && self.checked_surface) {
            self.draw_spray(true);
        }
        if !self.run.story && self.time_attack {
            self.record_ghost();
            self.draw_ghost();
        }
        let goal = self
            .run
            .step(self.track.course, self.track.step)
            .is_some_and(|step| step.flags & GOAL != 0);
        if goal {
            if self.run.story {
                self.exit_origin();
                self.phase = Phase::Coast;
            } else {
                self.clock = false;
                self.counter = 0;
                let best = self.records.best_time(self.course_id);
                self.new_record = self.time_attack && best != 0 && self.time_ms < best;
                self.hud.record_saved = true;
                self.phase = Phase::GoalSlide;
                self.sounds.extend([
                    Sound::Volume {
                        channel: 1,
                        volume: 0,
                    },
                    Sound::StopMusic,
                    Sound::Music(RESULT_MUSIC),
                ]);
            }
        }
        if self.phase == Phase::Race {
            self.pause_input();
        }
    }

    /// Moves the course origin to the exit camera point of the story exit
    /// step.
    fn exit_origin(&mut self) {
        let course = self.track.course;
        let exit = usize::try_from(course)
            .ok()
            .and_then(|course| data::STORY_EXIT_STEPS.get(course))
            .copied()
            .unwrap_or(0);
        let Some(placement) = self.run.step(course, exit) else {
            return;
        };
        let Some(segment) = self.run.segment(course, exit) else {
            return;
        };
        let pick = data::EXIT_VERTICES
            .get(((self.track.triangle >> 1) % 6).max(0) as usize)
            .copied()
            .unwrap_or(0);
        let v = super::course::vertex(segment, pick);
        let rotation = Mat3q::rotation_y(self.segment_heading);
        let offset = rotation.apply([i32::from(v[0]), i32::from(v[1]), i32::from(v[2]) - 0x80]);
        self.origin = [
            offset[0] + placement.origin[0],
            offset[1] + placement.origin[1],
            offset[2] + placement.origin[2],
        ];
    }

    /// Story exit ride: physics without the segment frame, the exit camera
    /// and the deep snow music.
    fn coast_step(&mut self, physics: bool, draw: bool, rng: &mut SmallRng) {
        self.save_place();
        self.running = true;
        if physics {
            if let Some(normal) = self.ground_normal() {
                self.body.normal = normal;
            }
            self.horizontal_motion();
        }
        if !self.track.ended {
            self.track_rider();
            self.track.global = self.run.global(self.track.course, self.track.step);
        }
        self.exit_camera();
        if self.track.ended {
            self.body.ground = 2_147_483_648.0;
        } else if let Some(height) = self.ground_height() {
            let origin_y = self
                .run
                .step(self.track.course, self.track.step)
                .map_or(0, |step| step.origin[1]);
            self.body.ground = (origin_y + height) as f32 * 4096.0;
        }
        if physics {
            self.vertical_motion();
        }
        self.tilt_targets();
        if draw {
            let exit = self.exit_step();
            self.walk_course(7 - (exit - self.track.global), 8, rng);
        }
        self.follow_tilt();
        self.rider_step(self.running, false, rng);
        self.deep_snow_volume();
    }

    /// Returns the exit step of the current story course.
    fn exit_step(&self) -> i16 {
        usize::try_from(self.track.course)
            .ok()
            .and_then(|course| data::STORY_EXIT_STEPS.get(course))
            .copied()
            .unwrap_or(0)
    }

    /// Points the camera from the exit point at the rider.
    fn exit_camera(&mut self) {
        let [x, y, z] = self.render_position();
        let distance = (z * z + x * x).sqrt();
        self.camera.target = [0.0; 3];
        self.camera.angles = [y.atan2(distance), -x.atan2(z), 0.0];
        self.camera.eye = [0.0, 96.0, 0.0];
        self.camera.lift = 0.0;
    }

    /// Sets the music volume of deep snow steps.
    fn deep_snow_volume(&mut self) {
        let deep = self
            .run
            .step(self.track.course, self.track.step)
            .is_some_and(|step| step.flags & DEEP_SNOW != 0);
        if deep != self.deep_snow_music {
            self.deep_snow_music = deep;
            self.sounds.push(if deep {
                Sound::MusicVolumeTransition {
                    ticks: 0x1e,
                    volume: 1,
                }
            } else {
                Sound::MusicVolumeTransition {
                    ticks: 8,
                    volume: 0x7f,
                }
            });
        }
    }

    /// Story exit ride until the course ends.
    fn coast(&mut self, rng: &mut SmallRng) {
        self.clear_pad();
        self.coast_step(true, true, rng);
        if self.track.global == self.exit_step() {
            let riding = matches!(
                self.body.state,
                RiderState::Ride | RiderState::CarveLeft | RiderState::CarveRight
            );
            if self.track.triangle > 0x3b && riding {
                self.body.enter(RiderState::Jump);
            }
            if self.track.ended {
                self.story_fade = 0;
                self.counter = 0;
                self.phase = Phase::StoryFinish;
            }
        }
    }

    /// Story exit jump and white fade.
    fn story_finish(&mut self, rng: &mut SmallRng) {
        self.body.velocity[1] -= 3072.0;
        if !self.body.state.is_jump() {
            self.clear_pad();
        } else {
            self.held_bits |= input::CROSS;
            self.pressed_bits = 0;
        }
        self.coast_step(true, true, rng);
        self.counter += 1;
        if self.counter > 0x3c {
            self.story_fade += 2;
            self.hud.fades.push(Fade::White(self.story_fade));
            if self.story_fade > 0xfb {
                self.phase = Phase::StoryBlackout;
            }
        }
    }

    /// Runs the physics, the course walk and the rider of the menus and
    /// fades: [`Self::physics`] while running, the race camera.
    fn menu_step(&mut self, rng: &mut SmallRng) {
        self.save_place();
        if self.running {
            self.physics();
        }
        let count = self.draw_count();
        self.walk_course(1, count, rng);
        if self.running {
            self.follow_tilt();
        }
        self.rider_step(self.running, true, rng);
        if !self.run.story && self.time_attack {
            self.record_ghost();
            self.draw_ghost();
        }
    }

    /// Runs the physics, the orbit camera, the course walk and the rider of
    /// the results.
    fn result_step(&mut self, rng: &mut SmallRng) {
        if self.running {
            self.physics();
        }
        self.orbit_camera();
        let count = self.draw_count();
        self.walk_course(1, count, rng);
        if self.running {
            self.follow_tilt();
        }
        self.rider_step(self.running, true, rng);
        if !self.run.story && self.time_attack {
            self.draw_ghost();
        }
    }

    /// Gold Saucer goal: turns riding states into the finish turn and waits
    /// for the rider to stop.
    fn goal_slide(&mut self, rng: &mut SmallRng) {
        match self.body.state {
            RiderState::Ride
            | RiderState::Crouch
            | RiderState::CarveLeft
            | RiderState::CarveRight
            | RiderState::Brake => self.body.enter(RiderState::FinishTurn),
            RiderState::GetUpFirst
            | RiderState::GetUpSecond
            | RiderState::GetUpThird
            | RiderState::GetUpSlow => self.body.enter(RiderState::Still),
            _ => {}
        }
        if self.new_record {
            self.hud.banner = Some(super::hud::Banner::NewRecord);
        }
        self.clear_pad();
        self.menu_step(rng);
        self.counter += 1;
        if self.body.state == RiderState::Still {
            self.camera.orbit = 0;
            self.score();
            self.phase = Phase::GoalWait;
        }
    }

    /// Gold Saucer orbit before the results.
    fn goal_wait(&mut self, rng: &mut SmallRng) {
        if self.new_record {
            self.hud.banner = Some(super::hud::Banner::NewRecord);
        }
        self.clear_pad();
        self.result_step(rng);
        let waited = self.counter > 0xf0;
        self.counter += 1;
        if waited {
            self.counter = 0;
            if self.time_attack {
                self.hud.rank = self.insert_time();
                self.phase = Phase::CourseResult;
            } else {
                self.store_practice();
                self.phase = Phase::PracticeResult;
            }
        }
    }

    /// Gold Saucer score panel.
    fn practice_result(&mut self, rng: &mut SmallRng) {
        self.clear_pad();
        self.result_step(rng);
        self.hud.panel = Some(super::hud::Panel::Score(self.counter));
        let shown = self.counter > 0x4f;
        self.counter += 1;
        if shown {
            // Result poses from the best to the worst score.
            let total = self.scores[3];
            self.body.enter(match total {
                total if total >= 100 => RiderState::ResultBest,
                total if total >= 0x46 => RiderState::ResultGood,
                total if total >= 0x32 => RiderState::Still,
                total if total >= 0x1e => RiderState::ResultPoor,
                _ => RiderState::ResultWorst,
            });
            self.hud.cursor = 0;
            self.hud.stamp = self.stamp();
            self.phase = Phase::ResultMenu;
        }
    }

    /// Gold Saucer time records.
    fn course_result(&mut self, rng: &mut SmallRng) {
        if self.new_record && self.counter == 0 {
            self.sounds.extend(Sound::effect(4, 0x1b9, 0x7f));
        }
        self.clear_pad();
        self.result_step(rng);
        self.hud.panel = Some(super::hud::Panel::Records(self.counter));
        self.counter += 1;
        if self.counter > 0x24 {
            let time_points = self.scores[1];
            self.body.enter(if self.new_record {
                RiderState::ResultGood
            } else if time_points >= 0x1e {
                RiderState::Still
            } else if time_points >= 0xf {
                RiderState::ResultPoor
            } else {
                RiderState::ResultWorst
            });
            self.sounds.push(Sound::VolumeTransition {
                channel: 4,
                ticks: 300,
                volume: 0,
            });
            self.hud.cursor = 0;
            self.hud.stamp = self.stamp();
            self.phase = Phase::ResultMenu;
        }
    }

    /// Returns the result stamp: the score class or the time class.
    fn stamp(&self) -> usize {
        if !self.time_attack {
            match self.scores[3] {
                score if score >= 100 => 0xb,
                score if score >= 0x46 => 10,
                score if score >= 0x1e => 9,
                _ => 8,
            }
        } else {
            let course = usize::try_from(self.course_id - 1).unwrap_or(0);
            let limits = data::STAMP_TIMES
                .get(course)
                .copied()
                .unwrap_or([u32::MAX; 8]);
            limits
                .iter()
                .position(|limit| self.time_ms < *limit)
                .unwrap_or(limits.len() - 1)
        }
    }

    /// Gold Saucer result menu: try again or exit.
    fn result_menu(&mut self, rng: &mut SmallRng) {
        if self.hud.cursor == 0 {
            if self.pressed_bits & input::DOWN != 0 {
                self.hud.cursor = 1;
            }
        } else if self.pressed_bits & input::UP != 0 {
            self.hud.cursor = 0;
        }
        let (held, pressed) = (self.held_bits, self.pressed_bits);
        self.clear_pad();
        self.result_step(rng);
        self.held_bits = held;
        self.pressed_bits = pressed;
        self.hud.menu = Some((5, self.hud.cursor));
        self.hud.show_stamp = true;
        self.hud.panel = Some(if self.time_attack {
            super::hud::Panel::Records(self.counter)
        } else {
            super::hud::Panel::Score(self.counter)
        });
        if self.pressed_bits & input::CONFIRM != 0 {
            self.counter = 0;
            self.phase = if self.hud.cursor == 0 {
                Phase::RetryFade
            } else {
                Phase::QuitFade
            };
        }
    }

    /// Gold Saucer retry fade; saves the ghost of a faster time attack.
    fn retry_fade(&mut self, rng: &mut SmallRng) {
        if self.counter == 0 {
            self.sounds.push(Sound::EffectsVolumeTransition {
                ticks: 0x1e,
                volume: 0,
            });
        }
        self.counter += 8;
        if self.counter < 0x100 {
            self.hud.fades.push(Fade::White(self.counter));
            self.clear_pad();
            self.running = false;
            self.menu_step(rng);
        } else if !self.run.story {
            if self.hud.record_saved && self.time_attack && self.ghost.recorded_frames() < 0x2220 {
                self.save_ghost();
            }
            self.hud.fades.push(Fade::Opaque(0x00ff_ffff));
            self.phase = Phase::RetryReset;
        }
    }

    /// Gold Saucer quit fade.
    fn quit_fade(&mut self, rng: &mut SmallRng) {
        if self.counter == 0 {
            self.sounds.push(Sound::EffectsVolumeTransition {
                ticks: 0x1e,
                volume: 0,
            });
        }
        self.counter += 8;
        if self.counter < 0x100 {
            self.hud.fades.push(Fade::Black(self.counter));
            self.clear_pad();
            self.running = false;
            self.menu_step(rng);
        } else {
            self.hud.fades.push(Fade::Opaque(0));
            self.finished = true;
        }
    }
}

/// Returns the opaque gray color of a fade level.
fn gray(level: i32) -> u32 {
    let level = (level & 0xff) as u32;
    level << 16 | level << 8 | level
}
