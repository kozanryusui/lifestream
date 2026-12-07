//! Simulates the chocobo race without engine dependencies.
//!
//! [`ChocoboSim::tick`] runs a 30 Hz race frame (`FUN_0077c462`):
//!
//! | Phase | Content |
//! | --- | --- |
//! | [`Phase::Tickets`] | Ticket screen; Start fades out, pays the tickets and starts the race |
//! | [`Phase::Race`] | Camera, runners, rig, objects, HUD state, fades |
//! | [`Phase::Results`] | Result screen with the prize |
//! | [`Phase::Done`] | Results written; the scene returns to the field |
//!
//! The begin, start and ranking phases of the original run within the frame
//! that enters them. Without tickets (`direct` setup) the race starts at
//! once and ends without the result screen.
//!
//! # Coordinate space
//!
//! Positions use course units on Y-up axes; see [`crate::view`] for the
//! conversion to Bevy.

pub(crate) mod camera;
pub(crate) mod course;
pub(crate) mod input;
pub(crate) mod math;
pub(crate) mod objects;
pub(crate) mod runner;
pub(crate) mod sound;
pub(crate) mod tickets;

use crate::{
    data::{
        LONG_CAMERA_PRESETS, LONG_OBJECTS, LONG_SOUND_TRIGGERS, SHORT_CAMERA_PRESETS,
        SHORT_OBJECTS, SHORT_SOUND_TRIGGERS,
    },
    tables::{CameraPreset, SoundTrigger},
};
use camera::RaceCamera;
use course::Course;
use input::{ChocoboInput, ASSIST, R1, R2, START};
use objects::Objects;
use runner::{spawn_runners, update_runners, RaceEvents, RaceFrame, Runner, RUNNER_COUNT};
use sound::SoundCue;
use tickets::Tickets;

use lifestream_formats::minigame::chocobo::{ChocoboCourse, ChocoboCourseId};
use lifestream_localization::game::ChocoboText;
use lifestream_state::ChocoboRaceSetup;
use lifestream_vfs::Language;
use rand::{rngs::SmallRng, RngExt};

/// Waypoint of the long course where the final stretch starts.
const LONG_FINAL_WAYPOINT: i32 = 0x3de;
/// Waypoint of the short course where the final stretch starts.
const SHORT_FINAL_WAYPOINT: i32 = 800;

/// Race frame of the start signal.
const START_FRAME: i32 = 0x3c;
/// Dash frames at the start signal.
const START_DASH: i32 = 10;

/// Stopped-runner count after which the watched race fades out.
const END_STOPPED: i32 = 3000;

/// Fade level of a black screen.
pub(crate) const FADE_BLACK: i32 = 0x100;
/// Fade speed per frame.
const FADE_SPEED: i32 = 0x10;

/// Music of the ticket screen.
const MUSIC_TICKETS: u16 = 0x3d;
const MUSIC_RACE: u16 = 8;

/// Waypoint range of the short course that always draws the sky.
const SHORT_SKY_WAYPOINTS: std::ops::RangeInclusive<i32> = 0x36..=0x9a;

/// Provides the 15-bit random values of the race module.
pub(crate) trait RaceRandom {
    /// Returns a random value in `0..0x8000`.
    fn next(&mut self) -> u32;

    /// Returns a random value modulo `count`; `0` for an empty range.
    fn below(&mut self, count: usize) -> usize {
        if count == 0 {
            0
        } else {
            self.next() as usize % count
        }
    }

    /// Returns a random value modulo `count`; `0` for a range below `1`.
    fn below_i32(&mut self, count: i32) -> i32 {
        if count < 1 {
            0
        } else {
            (self.next() % count as u32) as i32
        }
    }
}

impl RaceRandom for SmallRng {
    fn next(&mut self) -> u32 {
        self.random_range(0..0x8000)
    }
}

/// Names the phase of the race module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Ticket screen before a watched race.
    Tickets,
    /// Race frames.
    Race,
    /// Result screen.
    Results,
    /// Results written; the scene returns to the field.
    Done,
}

/// Holds the screen fade.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fade {
    /// Black level `0..=256`; `0` is clear.
    pub level: i32,
    /// Level change per frame.
    pub speed: i32,
}

impl Fade {
    /// Applies the speed (`FUN_0077946a`).
    fn step(&mut self) {
        self.level += self.speed;
        if self.level < 0 {
            self.level = 0;
            self.speed = 0;
        } else if FADE_BLACK < self.level {
            self.level = FADE_BLACK;
        }
    }

    /// Returns true when a fade out reached black.
    fn done(&self) -> bool {
        0xff < self.level && 0 < self.speed
    }
}

/// Holds the race state.
pub(crate) struct ChocoboSim {
    /// Language that the race latches when it starts.
    pub language: Language,
    /// Names of the language that the race latches when it starts.
    pub text: &'static ChocoboText,
    /// Field setup of the race.
    pub setup: ChocoboRaceSetup,
    /// Course of the race.
    pub course_id: ChocoboCourseId,
    /// Waypoints of the course.
    pub course: Course,
    /// Runner states; runner 0 carries the player when the player rides.
    pub runners: [Runner; RUNNER_COUNT],
    /// Race camera whose mode selects the active preset.
    pub camera: RaceCamera,
    /// Animated course objects.
    pub objects: Objects,
    /// Ticket grid; present before watched races.
    pub tickets: Option<Tickets>,
    /// Phase of the module: tickets, race, results or done.
    pub phase: Phase,
    /// Race frame counter; the result screen uses it for blinking.
    pub frame: i32,
    /// Frames since the race phase began.
    start_frames: i32,
    /// Whether the start signal was given.
    pub started: bool,
    /// Stopped-runner count summed over frames.
    stopped: i32,
    /// Winner index.
    pub winner: usize,
    /// Whether the second runner finished; the photo finish sprites blink.
    pub second_finished: bool,
    /// Whether a runner dashes in the final stretch.
    pub final_dash: bool,
    /// Screen fade.
    pub fade: Fade,
    /// Latched buttons of the frame.
    input: ChocoboInput,
    /// Buttons of the last compared frame.
    previous: ChocoboInput,
    /// Whether the music fade of the race end started.
    music_fading: bool,
    /// Stamina pump state: `true` after R2, `false` after R1.
    pump: bool,
    /// Stamina pump presses since the last stamina gain.
    pump_count: i32,
    /// Whether the sky triangles draw this frame.
    pub sky: bool,
    /// Light color of the frame.
    pub light: Option<[u8; 3]>,
    /// Sound requests of the frame; presentation drains them.
    pub sounds: Vec<SoundCue>,
    /// Prize item that the result screen revealed.
    pub prize: Option<u8>,
    /// Player rank minus one, written to the field at the end.
    pub rank_result: u8,
    /// Frame-to-phase divisor of the runner animations.
    anim_divisor: i32,
    /// Camera presets of the course.
    presets: &'static [CameraPreset],
    /// Sound triggers of the course.
    sound_triggers: &'static [SoundTrigger],
    /// Projected depth of each runner in the last frame.
    pub depths: [i32; RUNNER_COUNT],
    /// Party gil, read at the start and written back after payment.
    pub gil: u32,
}

impl ChocoboSim {
    /// Builds the race from the field setup (`chocobo_read_race_setup` and
    /// the course and runner setup).
    ///
    /// `object_frames` returns the animation frame count of a model instance.
    pub(crate) fn new(
        language: &Language,
        text: &'static ChocoboText,
        setup: ChocoboRaceSetup,
        course: &ChocoboCourse,
        gil: u32,
        later_discs: bool,
        object_frames: impl Fn(usize) -> i32,
        rng: &mut SmallRng,
    ) -> Self {
        let course_id = setup.course;
        let (final_waypoint, presets, objects, sound_triggers): (
            i32,
            &'static [CameraPreset],
            &'static [crate::tables::CourseObject],
            &'static [SoundTrigger],
        ) = match course_id {
            ChocoboCourseId::Long => (
                LONG_FINAL_WAYPOINT,
                &LONG_CAMERA_PRESETS,
                &LONG_OBJECTS,
                &LONG_SOUND_TRIGGERS,
            ),
            ChocoboCourseId::Short => (
                SHORT_FINAL_WAYPOINT,
                &SHORT_CAMERA_PRESETS,
                &SHORT_OBJECTS,
                &SHORT_SOUND_TRIGGERS,
            ),
        };
        let course = Course::new(course);
        let anim_divisor = setup.class.index() as i32 * 2 + 6;
        let runners = spawn_runners(text, &setup, &course, final_waypoint, anim_divisor, rng);
        let mut camera = RaceCamera::new();
        if let Some(first) = presets.first() {
            camera.seed_preset(first);
        }
        let mut sim = Self {
            language: *language,
            text,
            setup,
            course_id,
            course,
            runners,
            camera,
            objects: Objects::new(objects, object_frames),
            tickets: None,
            phase: Phase::Race,
            frame: 0,
            start_frames: 0,
            started: false,
            stopped: 0,
            winner: 0,
            second_finished: false,
            final_dash: false,
            fade: Fade {
                level: FADE_BLACK - 1,
                speed: -FADE_SPEED,
            },
            input: ChocoboInput::default(),
            previous: ChocoboInput::default(),
            music_fading: false,
            pump: false,
            pump_count: 0,
            sky: false,
            light: None,
            sounds: Vec::new(),
            prize: None,
            rank_result: 0,
            anim_divisor,
            presets,
            sound_triggers,
            depths: [0; RUNNER_COUNT],
            gil,
        };
        if sim.setup.direct {
            sim.begin_race();
        } else {
            sim.sounds.push(SoundCue::Music(MUSIC_TICKETS));
            sim.tickets = Some(Tickets::new(&sim.setup.class, later_discs, rng));
            sim.phase = Phase::Tickets;
        }
        sim
    }

    /// Returns true after the results are final and the scene can return.
    pub(crate) fn finished(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Runs a race frame with the latched buttons.
    pub(crate) fn tick(&mut self, input: ChocoboInput, rng: &mut SmallRng) {
        self.sky = false;
        self.light = None;
        self.objects.drawn.clear();
        match self.phase {
            Phase::Tickets => self.ticket_frame(input),
            Phase::Race => self.race_frame(input, rng),
            Phase::Results => self.result_frame(input),
            Phase::Done => {}
        }
    }

    /// Starts the race phase (state 2).
    fn begin_race(&mut self) {
        for runner in &mut self.runners {
            runner.anim = runner::anim::STAND;
        }
        self.camera.followed = 0;
        self.fade = Fade {
            level: 0xff,
            speed: -FADE_SPEED,
        };
        let player_rides = self.setup.player_rides;
        for runner in &mut self.runners {
            if !player_rides || runner.bird != 0 {
                runner.stamina <<= 1;
                runner.stamina_max <<= 1;
            }
        }
        self.sounds.push(SoundCue::Music(MUSIC_RACE));
        self.frame = 0;
        self.phase = Phase::Race;
        self.music_fading = false;
    }

    /// Runs a ticket screen frame (state 1).
    fn ticket_frame(&mut self, input: ChocoboInput) {
        let player_rides = self.setup.player_rides;
        let class = self.setup.class;
        let Some(tickets) = self.tickets.as_mut() else {
            self.begin_race();
            return;
        };
        tickets.animate(player_rides, true);
        if self.fade.done() {
            self.fade.speed = 0;
            let price = tickets.price(&class);
            self.gil = self.gil.wrapping_sub(price);
            self.begin_race();
            return;
        }
        self.frame += 1;
        tickets.blink_frame += 1;
        if input != self.previous {
            if input.any(START) {
                self.fade.speed = FADE_SPEED;
            }
            tickets.blink_frame = 0;
        }
        if tickets.input(&input, &self.previous, player_rides, &class, self.gil) {
            self.sounds.push(SoundCue::Effects {
                pan: 0x40,
                ids: vec![1],
            });
        }
        self.previous = input;
        self.fade.step();
    }

    /// Runs a race frame (state 3) and the ranking when it ends (state 4).
    fn race_frame(&mut self, input: ChocoboInput, rng: &mut SmallRng) {
        let player_rides = self.setup.player_rides;
        if END_STOPPED < self.stopped {
            self.fade.speed = FADE_SPEED;
            if !self.music_fading {
                self.sounds.push(SoundCue::MusicVolumeTransition {
                    ticks: 0x3c,
                    volume: 0,
                });
                self.music_fading = true;
            }
        }
        self.camera.prepare(
            &self.runners,
            &self.course,
            self.stopped,
            self.winner,
            player_rides,
        );
        self.camera.update(&self.runners, &self.course, self.frame);
        let followed = self.runners[self.camera.followed.min(RUNNER_COUNT - 1)].waypoint;
        if self.course_id == ChocoboCourseId::Short && SHORT_SKY_WAYPOINTS.contains(&followed) {
            let index = self.course.wrap(followed) as usize;
            // The race overwrites the flag byte, which also drops the light.
            if let Some(waypoint) = self.course.waypoints.get_mut(index) {
                waypoint.sky = true;
                waypoint.light = None;
            }
        }
        if let Some(waypoint) = self.course.waypoint(followed) {
            self.sky = waypoint.sky;
            if let Some(light) = waypoint.light {
                self.light = Some(light);
            }
        }
        let mut frame = RaceFrame {
            course: &mut self.course,
            input: &self.input,
            player_rides,
            rival: self.setup.rival,
            started: self.started,
            start_frames: self.start_frames,
            last_place: 0,
            anim_divisor: self.anim_divisor,
            depths: self.depths,
            events: RaceEvents::default(),
        };
        update_runners(&mut self.runners, &mut frame, rng);
        let events = frame.events;
        self.apply_events(events);
        if let Some(waypoint) =
            self.camera
                .advance_rig(&self.runners, &self.course, player_rides, self.started)
        {
            self.rig_triggers(waypoint, player_rides);
        }
        self.draw_objects();
        for (index, runner) in self.runners.iter().enumerate() {
            self.depths[index] = self.camera.depth(runner.position);
        }
        self.start_frames += 1;
        if self.start_frames == START_FRAME {
            self.started = true;
            for runner in &mut self.runners {
                runner.dash_timer = START_DASH;
            }
        }
        // The previous frame's buttons stay as the comparison base, and the
        // Start check below still reads them before the new buttons latch.
        let previous = self.input;
        self.previous = previous;
        if previous.any(START) && self.second_finished {
            self.fade.speed = FADE_SPEED;
            self.sounds.push(SoundCue::MusicVolumeTransition {
                ticks: 0x3c,
                volume: 0,
            });
        }
        self.input = input;
        if previous != self.input && player_rides && self.input.any(ASSIST) {
            self.runners[0].automatic = !self.runners[0].automatic;
        }
        if !self.pump {
            if self.input.any(R2) {
                self.pump = true;
                self.pump_count += 1;
            }
        } else if self.input.any(R1) {
            self.pump = !self.pump;
            self.pump_count += 1;
        }
        if player_rides && 10 < self.pump_count {
            let runner = &mut self.runners[0];
            runner.stamina += runner.stamina_max / 0x96;
            if runner.stamina_max < runner.stamina {
                runner.stamina = runner.stamina_max;
            }
            self.pump_count = 0;
        }
        if self.fade.done() {
            self.fade.speed = 0;
            self.rank_unfinished();
            return;
        }
        self.runners[0].bump_cooldown -= 1;
        self.frame += 1;
        self.fade.step();
    }

    /// Applies the camera presets, object triggers and finish effects of the runners.
    fn apply_events(&mut self, events: RaceEvents) {
        self.stopped += events.stopped;
        for (preset, runner) in events.camera_presets {
            self.camera
                .apply_preset(preset, runner, self.setup.player_rides, self.presets);
        }
        for trigger in events.object_triggers {
            self.objects.trigger(&trigger);
        }
        if events.final_dash {
            self.final_dash = true;
        }
        if let Some(winner) = events.winner {
            self.winner = winner;
        }
        if events.second_finished {
            self.second_finished = true;
        }
        self.sounds.extend(events.sounds);
    }

    /// Fires the object and sound triggers of a waypoint that the rig passed.
    fn rig_triggers(&mut self, waypoint: i32, player_rides: bool) {
        let Some(record) = self.course.waypoint(waypoint) else {
            return;
        };
        let object = record.object_trigger;
        let sound = record.sound;
        if let Some(object) = object {
            self.objects.trigger(&object);
        }
        if player_rides {
            let trigger = sound.and_then(|index| self.sound_triggers.get(index));
            if let Some(trigger) = trigger {
                if let Some(cue) = SoundCue::from_command(trigger.command, &trigger.arguments) {
                    self.sounds.push(cue);
                }
            }
        }
    }

    /// Advances the objects of the waypoints in the drawn window (`FUN_0077ccff`).
    fn draw_objects(&mut self) {
        let count = self.course.len().max(1);
        let start = (self.camera.window.0 + count) % count;
        let end = (self.camera.window.1 + count) % count;
        let ranges = if end < start {
            vec![0..end, start..count]
        } else {
            vec![start..end]
        };
        for range in ranges {
            for index in range {
                let object = self
                    .course
                    .waypoints
                    .get(index as usize)
                    .and_then(|waypoint| waypoint.object);
                if let Some(object) = object {
                    self.objects.draw(object);
                }
            }
        }
    }

    /// Ranks the runners that did not finish by course position and opens
    /// the result screen or ends the race (state 4).
    fn rank_unfinished(&mut self) {
        let mut rank = self
            .runners
            .iter()
            .map(|runner| runner.rank)
            .fold(0, i32::max);
        let mut indices: Vec<usize> = Vec::new();
        let mut waypoints: Vec<i32> = Vec::new();
        for (index, runner) in self.runners.iter().enumerate() {
            if runner.rank == 0 {
                indices.push(index);
                waypoints.push(runner.waypoint);
            }
        }
        // The original swaps any pair where the later element is ahead.
        let count = indices.len();
        for first in 0..count {
            for second in 0..count.saturating_sub(1) {
                if waypoints[second] < waypoints[first] {
                    waypoints.swap(second, first);
                    indices.swap(second, first);
                }
            }
        }
        for index in indices {
            rank += 1;
            self.runners[index].rank = rank;
        }
        if self.setup.direct {
            self.finish();
        } else {
            if let Some(tickets) = self.tickets.as_mut() {
                tickets.open_results(&self.runners);
            }
            self.sounds.push(SoundCue::MusicVolumeTransition {
                ticks: 0x1e,
                volume: 0x1e,
            });
            self.sounds.push(SoundCue::Effects {
                pan: 0x40,
                ids: vec![0, 0, 0, 0],
            });
            self.sounds.push(SoundCue::Music(0));
            self.fade = Fade {
                level: 0xff,
                speed: -FADE_SPEED,
            };
            self.phase = Phase::Results;
        }
    }

    /// Runs a result screen frame (state 5).
    fn result_frame(&mut self, input: ChocoboInput) {
        let player_bird = self.runners[0].bird;
        let winner = self.winner;
        let player_rides = self.setup.player_rides;
        let Some(tickets) = self.tickets.as_mut() else {
            self.finish();
            return;
        };
        let frame = tickets.result_frame;
        if let Some(prize) =
            tickets.result_frame(winner, player_bird, player_rides, &mut self.sounds)
        {
            self.prize = Some(prize);
        }
        if frame == 0x73 {
            self.rank_result = (self.runners[0].rank - 1) as u8;
        }
        self.frame += 1;
        self.input = input;
        let changed = self.input != self.previous;
        if changed && self.input.any(0x8f0) && 0x9f < tickets.result_frame {
            self.fade.speed = FADE_SPEED;
        }
        if 0xff < self.fade.level && 0 < self.fade.speed {
            self.fade.speed = 0;
            self.sounds.push(SoundCue::MusicVolumeTransition {
                ticks: 0x1e,
                volume: 0x1e,
            });
            self.finish();
            return;
        }
        self.fade.step();
    }

    /// Writes the player rank and ends the race (state 6).
    fn finish(&mut self) {
        self.rank_result = (self.runners[0].rank - 1) as u8;
        self.phase = Phase::Done;
    }
}
