//! Runs the step events: first-call spawns and per-call checks.
//!
//! | Check | Behavior |
//! | --- | --- |
//! | Course start | Starts the Gold Saucer clock and names the course when the rider enters the step |
//! | Jump crash | Crashes a rider on the lip triangles `0x18..=0x2f` that falls `0x100..0x1c8` units |
//! | Drop | Crashes a rider on the step that falls more than `0x240` units |
//! | Table drop | Crashes a rider that falls more than the drop height of its triangle pair |

use super::super::{sound::Sound, SnowboardSim};
use crate::{
    data,
    tables::{Condition, RiderState, StepCheck, StepEvent},
};
use lifestream_fixed::Q12;

/// Fall height above which a drop crashes the rider, in world units.
const DROP_LIMIT: i32 = 0x240;

impl SnowboardSim {
    /// Returns the step event of a global step.
    fn step_event_of(&self, global: i16) -> Option<&'static StepEvent> {
        let (events, index): (&'static [StepEvent], &'static [u8]) = if self.run.story {
            (&data::STORY_EVENTS, &data::STORY_EVENT_INDEX)
        } else {
            (&data::GOLD_EVENTS, &data::GOLD_EVENT_INDEX)
        };
        let event = *index.get(usize::try_from(global).ok()?)?;
        events.get(usize::from(event))
    }

    /// Runs the step event of a global step: spawns on the first call, then
    /// the check.
    pub(crate) fn run_step_event(&mut self, global: i16, first: bool) {
        let Some(event) = self.step_event_of(global) else {
            return;
        };
        if first {
            self.spawn_step(global);
        }
        self.step_check(global, &event.check);
    }

    /// Runs the spawns of a global step's event whose condition holds.
    pub(crate) fn spawn_step(&mut self, global: i16) {
        let Some(event) = self.step_event_of(global) else {
            return;
        };
        for spawn in event.spawns {
            if self.condition_holds(&spawn.condition) {
                self.spawn_object(global, spawn);
            }
        }
    }

    /// Returns whether a spawn condition holds.
    fn condition_holds(&self, condition: &Condition) -> bool {
        match condition {
            Condition::Always => true,
            Condition::BestScoreAbove(course, score) => self
                .records
                .best_scores
                .get(*course)
                .is_some_and(|best| best > score),
            Condition::Locked(course) => self.track.locked.get(*course).copied().unwrap_or(false),
            Condition::FastRecord(course, limit) => {
                let best = self
                    .records
                    .top_times
                    .get(*course)
                    .map_or(0, |times| times[0]);
                self.time_attack && best != 0 && best < *limit
            }
            Condition::TotalScoreAbove(score) => self.scores[3] > *score,
        }
    }

    /// Returns the fall height of the rider above the ground in world units:
    /// each value truncates before the difference.
    fn drop_height(&self) -> i32 {
        Q12((self.body.ground as i32).wrapping_sub(self.body.position[1] as i32)).floor()
    }

    /// Crashes a rider that drops too far: fall state with a downward speed
    /// of at least `0x40000`.
    fn drop_crash(&mut self) {
        self.body.enter(RiderState::Fall);
        let speed = (self.body.velocity[1] as i32).abs().max(0x40000);
        self.body.velocity[1] = speed as f32;
        self.sounds.extend(Sound::effect(2, 0x10c, 0));
    }

    /// Runs the check of a step event.
    fn step_check(&mut self, global: i16, check: &StepCheck) {
        let here = self.track.global == global;
        let state = self.body.state;
        match check {
            StepCheck::None => {}
            StepCheck::CourseStart(course) => {
                if !self.clock && here {
                    self.course_id = *course;
                    self.clock = true;
                }
            }
            StepCheck::JumpCrash | StepCheck::StoryJumpCrash => {
                let triangle = self.track.triangle;
                if !here
                    || triangle <= 0x17
                    || triangle >= 0x30
                    || matches!(state, RiderState::Crash | RiderState::CrashBack)
                {
                    return;
                }
                let (height, minimum) = if *check == StepCheck::JumpCrash {
                    (self.drop_height(), 0xff)
                } else {
                    let difference = f64::from(self.body.ground) - f64::from(self.body.position[1]);
                    ((difference / 4096.0) as i32, 0x4f)
                };
                if height > minimum {
                    if height < 0x1c0 {
                        self.body.enter(RiderState::CrashBack);
                        self.sounds.extend(Sound::effect(2, 0xf0, 0));
                    } else if height < 0x1c8 {
                        self.body.enter(RiderState::Crash);
                        self.sounds.extend(Sound::effect(2, 0xf0, 0));
                    }
                }
            }
            StepCheck::GoldDrop => {
                if here && state != RiderState::Fall && self.drop_height() > DROP_LIMIT {
                    self.drop_crash();
                }
            }
            StepCheck::StoryDrop => {
                let height = Q12((self.body.ground - self.body.position[1]) as i32).floor();
                if here && state != RiderState::Fall && height > DROP_LIMIT {
                    self.drop_crash();
                }
            }
            StepCheck::TableDrop(first) => {
                let pair = (self.track.triangle.wrapping_sub(*first)) >> 1;
                if !here || pair < 0 || state == RiderState::Fall {
                    return;
                }
                let height = Q12((self.body.ground - self.body.position[1]) as i32).floor();
                let limit = data::DROP_HEIGHTS
                    .get(pair as usize)
                    .copied()
                    .map_or(i32::MAX, i32::from);
                if limit < height {
                    self.drop_crash();
                }
            }
        }
    }
}
