//! Simulates the six chocobo runners.
//!
//! Each runner follows the course from waypoint to waypoint at a lane
//! between the edges. Its strategy, stamina and dash timer set the speed;
//! the player steers runner 0 when riding in manual mode. Runners closer
//! than `150` units push each other apart.
//!
//! The speed and lane logic runs on the frames where a runner passes its
//! next waypoint; the movement runs every frame.

use super::{
    course::Course,
    input::{ChocoboInput, CANCEL, LEFT, OK, RIGHT, SWITCH},
    math::{advance, div, heading, heading_between, shr},
    sound::SoundCue,
    RaceRandom,
};
use crate::data::{ANIMATION_LENGTHS, CLASS_STATS, RIVAL_NAME};
use lifestream_fixed::{vector, Angle, Trig};

use bevy::math::IVec3;
use lifestream_formats::minigame::chocobo::ObjectTrigger;
use lifestream_localization::game::ChocoboText;
use lifestream_state::ChocoboRaceSetup;
use rand::rngs::SmallRng;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64Trunc;

/// Number of runners.
pub(crate) const RUNNER_COUNT: usize = 6;

/// Distance below which runners push each other apart.
const BUMP_DISTANCE: i32 = 0x96;

/// Lowest speed after a bump.
const BUMP_MIN_SPEED: i32 = 100;

/// Lowest lane of the runners.
const LANE_MIN: i32 = 0x30;
/// Highest lane of the runners.
const LANE_MAX: i32 = 0xd8;

/// Waypoints before the course end where runners finish.
const FINISH_MARGIN: i32 = 10;

/// Frames behind the next waypoint before a runner skips two waypoints.
const STUCK_FRAMES: i32 = 15;

/// Stamina below which a runner slows down and shows the tired animation.
const TIRED_STAMINA: i32 = 6;

/// Speed of a runner before the start.
const IDLE_SPEED: i32 = 10;

/// Start waypoint of every runner.
const START_WAYPOINT: i32 = 10;

/// Random value below which a passing waypoint runs the strategy: `5000`
/// of `0x8000`.
const STRATEGY_CHANCE: u32 = 5000;

/// Frames between bump sounds of runner 0.
const BUMP_SOUND_FRAMES: i32 = 0x1e;

/// Names the animations of runners and jockeys.
pub(crate) mod anim {
    /// Animation id `0`, played while the dash timer is zero.
    pub(crate) const RUN: i32 = 0;
    /// Animation id `1`, played while the dash timer runs.
    pub(crate) const DASH: i32 = 1;
    /// Winner pose.
    pub(crate) const WIN: i32 = 2;
    /// Standing; also the finish pose of the middle ranks.
    pub(crate) const STAND: i32 = 3;
    /// Last-place finish pose.
    pub(crate) const LOSE: i32 = 4;
    /// Tired run.
    pub(crate) const TIRED: i32 = 5;
}

/// Selects how an automatic runner sets its speed at a passed waypoint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RunnerStrategy {
    /// Raw `0`: the leader keeps its pace; the others close up to it.
    #[default]
    PaceLeader,
    /// Raw `1`: the last runner dashes; the others hold `9/10..=5/4` of the run speed.
    LastPlaceDash,
    /// Raw `2`: sprints while the stamina is above one third and dashes in the
    /// final sprint; it skips the final-stretch dash and slows less as the leader.
    Sprinter,
    /// Raw `3`: as [`RunnerStrategy::PaceLeader`]; past the final waypoint it drifts
    /// back to its start lane. The rival uses it.
    HoldLane,
}

impl RunnerStrategy {
    /// Lists the strategies in raw order for the random pick.
    const ALL: [Self; 4] = [
        Self::PaceLeader,
        Self::LastPlaceDash,
        Self::Sprinter,
        Self::HoldLane,
    ];

    /// Picks a strategy at random.
    fn random(rng: &mut SmallRng) -> Self {
        Self::ALL
            .get(rng.below(Self::ALL.len()))
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the strategy index, which selects the jockey tint.
    pub(crate) fn index(&self) -> usize {
        match self {
            Self::PaceLeader => 0,
            Self::LastPlaceDash => 1,
            Self::Sprinter => 2,
            Self::HoldLane => 3,
        }
    }
}

/// Holds the state of a runner.
#[derive(Debug, Clone, Default)]
pub(crate) struct Runner {
    /// Last passed waypoint.
    pub waypoint: i32,
    /// Waypoint that the runner heads to after [`Self::waypoint`].
    pub next_waypoint: i32,
    /// Speed in 1/64 course units per frame along the heading.
    pub speed: i32,
    /// Speed strategy; it also selects the jockey tint of the other runners.
    pub strategy: RunnerStrategy,
    /// Smoothed course height.
    ground: i32,
    /// Position in course units.
    pub position: IVec3,
    /// Fractional X movement in 1/4096 course units.
    sub_x: i32,
    /// Fractional Z movement in 1/4096 course units.
    sub_z: i32,
    /// Lane point at the next waypoint.
    target: IVec3,
    /// Heading in `0x1000` units per turn; movement is `(sin, -cos)` in X and Z.
    pub heading: i32,
    /// Heading toward the lane point after the next waypoint.
    heading_target: i32,
    /// Start position; a finished runner takes it as its target.
    start: IVec3,
    /// Remaining dash frames.
    pub dash_timer: i32,
    /// Smoothed lane of an automatic runner.
    lane_smoothed: i32,
    /// Special behavior byte: `2` dashes when the chocobo ignores the rider
    /// and after the finish; `1` slows down behind the first two.
    pub special: i32,
    /// Speed that the cruise speed approaches.
    target_speed: i32,
    /// Base value of the lane correction limit; `0` in every race.
    steer_base: i32,
    /// Intelligence class `0..=3` (best first) that selects the lane table.
    intelligence_class: usize,
    /// Speed before the slope, tiredness and position modifiers.
    cruise_speed: i32,
    /// Cruise speed in 1/64 course units per frame; the race starts at half of it.
    pub run_speed: i32,
    /// Cruise speed of a dash in 1/64 course units per frame.
    pub dash_speed: i32,
    /// Speed change in percent that the strategy or the player sets.
    speed_delta: i32,
    /// Percent of the gap to the target speed closed per change.
    acceleration: i32,
    /// True while the chocobo runs on its own; the player steers runner 0 when false.
    pub automatic: bool,
    /// Chance in 64 that a speed change or a steering input applies.
    cooperation: i32,
    /// Intelligence that selects the intelligence class and the lane correction limit.
    pub intelligence: i32,
    /// Lane correction limit per waypoint.
    steer_step: i32,
    /// Remaining stamina; dashes and speeds above the run speed drain it.
    pub stamina: i32,
    /// Stamina at the start of the race.
    pub stamina_max: i32,
    /// Finish rank `1..=6`; `0` before the finish.
    pub rank: i32,
    /// Animation phase in 1/256 frames.
    pub anim_phase: i32,
    /// Animation phase step per frame.
    anim_speed: i32,
    /// Animation that the phase belongs to.
    anim_current: i32,
    /// Lane `0..=255` from the right edge to the left edge.
    pub lane: i32,
    /// True after the runner crossed the finish.
    pub finished: bool,
    /// Requested animation; see [`anim`].
    pub anim: i32,
    /// Position order, `0` for the leader.
    pub order: i32,
    /// Frames behind the next waypoint.
    stuck: i32,
    /// Running type that the waypoint terrain mask compares.
    running_type: i32,
    /// Name in field text encoding, `0xFF` terminated.
    pub name: [u8; 10],
    /// Jockey model instance.
    pub jockey: usize,
    /// Chocobo model instance.
    pub bird: usize,
    /// Start lane that [`RunnerStrategy::HoldLane`] and the final stretch drift back to.
    home_lane: i32,
    /// Waypoint where the final stretch starts.
    final_waypoint: i32,
    /// Whether the runner dashes in the final stretch; set for every runner.
    final_sprint: bool,
    /// Whether the start dash uses speed `0x157c`; no race sets it.
    long_start_dash: bool,
    /// Whether the cruise speed jumps to the run speed; no race sets it.
    instant_speed: bool,
    /// Frames until the next bump sound; only runner 0 counts it down.
    pub bump_cooldown: i32,
}

impl Runner {
    /// Returns the fractional X and Z movement and the smoothed height that
    /// the camera rig copies with the runner record.
    pub(crate) fn motion(&self) -> (i32, i32, i32) {
        (self.sub_x, self.sub_z, self.ground)
    }
}

/// Holds the race values that runner updates read and write.
pub(crate) struct RaceFrame<'a> {
    /// Course waypoints.
    pub course: &'a mut Course,
    /// Latched buttons.
    pub input: &'a ChocoboInput,
    /// Whether the player rides runner 0.
    pub player_rides: bool,
    /// Whether runner 1 is the rival.
    pub rival: bool,
    /// Whether the start signal was given.
    pub started: bool,
    /// Race frames since the start countdown began.
    pub start_frames: i32,
    /// Runner in the last position.
    pub last_place: usize,
    /// Divisor from speed to animation phase step: `class * 2 + 6`.
    pub anim_divisor: i32,
    /// Projected depth of each runner in the last drawn frame.
    pub depths: [i32; RUNNER_COUNT],
    /// Effects of the frame.
    pub events: RaceEvents,
}

/// Collects the effects of runner updates on the rest of the race.
#[derive(Debug, Default)]
pub(crate) struct RaceEvents {
    /// Stopped runners counted this frame.
    pub stopped: i32,
    /// Camera presets that runners reached: preset index and runner.
    pub camera_presets: Vec<(usize, usize)>,
    /// Object triggers that runners reached.
    pub object_triggers: Vec<ObjectTrigger>,
    /// Whether a runner dashes in the final stretch.
    pub final_dash: bool,
    /// Winner index when the first runner finished this frame.
    pub winner: Option<usize>,
    /// Whether the second runner finished this frame.
    pub second_finished: bool,
    /// Sounds of the frame.
    pub sounds: Vec<SoundCue>,
}

/// Returns the animation length in frames of an animation id.
fn animation_length(id: i32) -> i32 {
    usize::try_from(id)
        .ok()
        .and_then(|id| ANIMATION_LENGTHS.get(id))
        .map(|length| i32::from(*length))
        .unwrap_or(0)
}

/// Builds the runners of a race (`chocobo_init_runner_stats`).
///
/// Runner 0 uses the player stats when the player rides; the others draw
/// their stats from the class ranges. A rival copies runner 0 and gets
/// stronger.
pub(crate) fn spawn_runners(
    text: &ChocoboText,
    setup: &ChocoboRaceSetup,
    course: &Course,
    final_waypoint: i32,
    anim_divisor: i32,
    rng: &mut SmallRng,
) -> [Runner; RUNNER_COUNT] {
    let mut runners: [Runner; RUNNER_COUNT] = Default::default();
    // Lanes start evenly spread and are shuffled with 40 random swaps.
    for (index, runner) in runners.iter_mut().enumerate() {
        runner.lane = (index as i32 * 0xe0) / 6 + 0x10;
    }
    for _ in 0..0x28 {
        let a = rng.below(RUNNER_COUNT);
        let b = rng.below(RUNNER_COUNT);
        let lane = runners[a].lane;
        runners[a].lane = runners[b].lane;
        runners[b].lane = lane;
    }
    let class = setup.class.index();
    let stats = &CLASS_STATS[class];
    for (index, runner) in runners.iter_mut().enumerate() {
        if setup.player_rides && index == 0 {
            let player = &setup.player;
            runner.dash_speed = i32::from(player.dash_speed as i16);
            runner.run_speed = i32::from(player.run_speed as i16);
            runner.acceleration = i32::from(player.acceleration);
            runner.cooperation = i32::from(player.cooperation);
            runner.strategy = RunnerStrategy::random(rng);
            runner.stamina = i32::from(player.stamina);
            runner.automatic = true;
            runner.special = i32::from(player.record_byte);
            runner.running_type = match player.color {
                1 => 1,
                2 => 2,
                3 | 4 => 0,
                _ => 3,
            };
            runner.intelligence = i32::from(player.intelligence);
            runner.stamina_max = runner.stamina;
        } else {
            runner.dash_speed =
                i32::from(stats.dash_base) + rng.below_i32(i32::from(stats.dash_range));
            runner.run_speed =
                i32::from(stats.run_base) + rng.below_i32(i32::from(stats.run_range));
            runner.acceleration = 0x32;
            runner.cooperation = 100;
            runner.strategy = RunnerStrategy::random(rng);
            runner.stamina_max = i32::from(stats.dash_base) + rng.below_i32(300);
            runner.stamina = runner.stamina_max;
            runner.automatic = true;
            runner.special = if rng.next() & 7 != 0 { 0 } else { 2 };
            runner.running_type = 3;
            runner.intelligence = if rng.next() & 1 != 0 { 100 } else { 50 };
        }
        let intelligence = runner.intelligence;
        let (intelligence_class, steer_step) = if intelligence < 0x28 {
            (3, (0x28 - intelligence) / 10)
        } else if intelligence < 0x3c {
            (2, (0x3c - intelligence) / 5)
        } else if intelligence < 0x50 {
            (1, (0x50 - intelligence) / 5)
        } else {
            (0, (0x6e - intelligence) / 5)
        };
        runner.intelligence_class = intelligence_class;
        runner.steer_step = steer_step;
        runner.final_waypoint = final_waypoint;
        runner.order = index as i32;
        runner.speed = runner.run_speed / 2;
        runner.target_speed = runner.run_speed;
        runner.waypoint = START_WAYPOINT;
        runner.next_waypoint = START_WAYPOINT + 1;
        runner.final_sprint = true;
        runner.home_lane = runner.lane;
        runner.position = course.point(runner.waypoint, runner.lane);
        runner.start = runner.position;
        runner.target = course.point(runner.next_waypoint, runner.lane);
        runner.anim_speed = div(runner.speed, anim_divisor);
        runner.heading_target = heading_between(runner.position, runner.target);
        runner.heading = runner.heading_target;
        runner.bird = index;
        runner.jockey = match index {
            0 if setup.player_rides => 6 + setup.jockey.index(),
            other => 10 + other,
        };
    }
    if setup.rival {
        // The rival copies runner 0 and runs 1/4 longer and 1/10 faster.
        let copy = runners[0].clone();
        runners[1] = Runner {
            start: copy.position,
            stamina_max: copy.stamina_max + shr(copy.stamina_max, 2),
            stamina: copy.stamina + shr(copy.stamina, 2),
            run_speed: copy.run_speed + copy.run_speed / 10,
            dash_speed: copy.dash_speed + copy.dash_speed / 10,
            acceleration: 100,
            intelligence: 100,
            strategy: RunnerStrategy::HoldLane,
            running_type: 0,
            jockey: 9,
            bird: 1,
            ..copy
        };
    }
    // Names: the names of the language shuffled with 200 random swaps.
    let mut order: Vec<usize> = (0..text.runner_names.len()).collect();
    for _ in 0..200 {
        let a = rng.below(order.len());
        let b = rng.below(order.len());
        order.swap(a, b);
    }
    for (index, runner) in runners.iter_mut().enumerate() {
        if setup.rival && index == 1 {
            runner.name[..RIVAL_NAME.len()].copy_from_slice(&RIVAL_NAME);
            continue;
        }
        let name = order
            .get(index)
            .and_then(|slot| text.runner_names.get(*slot))
            .copied()
            .unwrap_or_default();
        // The longest name holds nine letters, so the terminator always fits.
        let length = name.len().min(runner.name.len() - 1);
        runner.name[..length].copy_from_slice(&name[..length]);
        runner.name[length] = 0xff;
    }
    if setup.player_rides {
        let player = &setup.player.name;
        runners[0].name[..6].copy_from_slice(&player[..6]);
        runners[0].name[6] = 0xff;
        runners[0].bump_cooldown = BUMP_SOUND_FRAMES;
    } else {
        runners[0].bump_cooldown = BUMP_SOUND_FRAMES;
    }
    runners
}

/// Sorts the runners by waypoint and updates them (`FUN_00773668`).
pub(crate) fn update_runners(
    runners: &mut [Runner; RUNNER_COUNT],
    frame: &mut RaceFrame,
    rng: &mut SmallRng,
) {
    let mut sorted: [usize; RUNNER_COUNT] = [0, 1, 2, 3, 4, 5];
    let mut waypoints = runners.clone().map(|runner| runner.waypoint);
    for first in 0..RUNNER_COUNT {
        for second in first..RUNNER_COUNT {
            if waypoints[first] < waypoints[second] {
                waypoints.swap(first, second);
                sorted.swap(first, second);
            }
        }
    }
    for (order, index) in sorted.iter().enumerate() {
        runners[*index].order = order as i32;
    }
    frame.last_place = sorted[RUNNER_COUNT - 1];
    for index in 0..RUNNER_COUNT {
        update_runner(runners, index, frame, rng);
    }
}

/// Updates runner `index` for a race frame (`FUN_007737b4`).
fn update_runner(
    runners: &mut [Runner; RUNNER_COUNT],
    index: usize,
    frame: &mut RaceFrame,
    rng: &mut SmallRng,
) {
    let leader = runners
        .iter()
        .position(|runner| runner.order == 0)
        .unwrap_or(RUNNER_COUNT);
    let neighbors = runners.clone().map(|runner| (runner.waypoint, runner.lane));
    let mut finished_now = false;
    {
        let runner = &mut runners[index];
        if !frame.started {
            runner.anim = anim::STAND;
            runner.anim_speed = 0x100;
            runner.speed = IDLE_SPEED;
        } else if runner.speed == 0 {
            frame.events.stopped += 1;
            runner.anim = if frame.rival && runner.bird == 1 {
                match runner.rank {
                    1 => anim::WIN,
                    2 => anim::STAND,
                    _ => anim::LOSE,
                }
            } else {
                match runner.rank {
                    1 => anim::WIN,
                    6 => anim::LOSE,
                    _ => anim::STAND,
                }
            };
            runner.anim_speed = 0x100;
        } else {
            finished_now = steer(runner, index, leader, &neighbors, frame, rng);
            runner.anim_speed = div(runner.speed, frame.anim_divisor);
        }
        runner.anim_phase = (runner.anim_phase + runner.anim_speed) as i16 as i32;
        if animation_length(runner.anim) <= runner.anim_phase >> 8 {
            if runner.anim_current == runner.anim {
                runner.anim_phase &= 0xff;
            } else {
                runner.anim_current = runner.anim;
                runner.anim_phase = 0;
            }
        }
    }
    if finished_now {
        finish(runners, index, frame);
    }
    for other in 0..RUNNER_COUNT {
        if other != index {
            bump(runners, index, other, frame, rng);
        }
    }
}

/// Assigns the next rank to runner `index` and plays the finish music.
fn finish(runners: &mut [Runner; RUNNER_COUNT], index: usize, frame: &mut RaceFrame) {
    let rank = runners
        .iter()
        .map(|runner| runner.rank + 1)
        .fold(1, i32::max);
    runners[index].rank = rank;
    if rank == 1 {
        frame.events.winner = Some(index);
        if !frame.player_rides {
            frame.events.sounds.push(SoundCue::Music(0x3b));
        }
    }
    if rank == 2 {
        frame.events.second_finished = true;
    }
    if frame.player_rides && index == 0 {
        let music = if rank == 1 { 0x3b } else { 0x3c };
        frame.events.sounds.push(SoundCue::Music(music));
    }
}

/// Pushes runners `index` and `other` apart when they are close.
fn bump(
    runners: &mut [Runner; RUNNER_COUNT],
    index: usize,
    other: usize,
    frame: &mut RaceFrame,
    rng: &mut SmallRng,
) {
    let mover = &runners[index];
    let partner = &runners[other];
    let dx = mover.position.x - partner.position.x;
    let dz = mover.position.z - partner.position.z;
    let distance = vector::isqrt(i64::from(dx * dx + dz * dz));
    let special = mover.special;
    if distance < BUMP_DISTANCE {
        if runners[other].finished {
            // A finished runner takes over the speed of the runner that bumps it.
            runners[other].speed = runners[index].speed;
            runners[index].speed = IDLE_SPEED;
        }
        let mover_speed = runners[index].speed;
        let partner_speed = runners[other].speed;
        if partner_speed != 0 && mover_speed != 0 {
            let direction = vector::normalize_f32(IVec3::new(dx, 0, dz));
            let mover_push = div(0x80000, partner_speed);
            let partner_push = div(0x80000, mover_speed);
            let angle = heading(direction.x, direction.z);
            let mover = &mut runners[index];
            if mover.bird == 0 && mover.bump_cooldown < 0 {
                mover.bump_cooldown = BUMP_SOUND_FRAMES;
                let depth = frame.depths.get(index).copied().unwrap_or(0);
                frame.events.sounds.push(SoundCue::ChannelVolume {
                    channel: 4,
                    volume: (0x7f - (depth >> 5)) as u16,
                });
                frame.events.sounds.push(SoundCue::Channel {
                    channel: 4,
                    pan: (mover.lane / 2) as u16,
                    id: (rng.next() & 1) as u16 + 0x114,
                });
            }
            if mover_push != 0 {
                mover.position.x += div(TRIG.sin(Angle(angle)).0, mover_push);
                mover.position.z += div((-TRIG.cos(Angle(angle))).0, mover_push);
                mover.speed -= shr(mover.speed, 3);
                if mover.speed < BUMP_MIN_SPEED {
                    mover.speed = BUMP_MIN_SPEED;
                }
            }
            if partner_push != 0 {
                let partner = &mut runners[other];
                partner.position.x -= div(TRIG.sin(Angle(angle)).0, partner_push);
                partner.position.z -= div((-TRIG.cos(Angle(angle))).0, partner_push);
            }
        }
    }
    if special == 2 && distance < 0xaa {
        // The original draws a random value here and discards it.
        rng.next();
    }
}

/// Moves a running runner and, when it passes a waypoint, updates its
/// speed and lane (`FUN_00773dd8`). Returns true when the runner finishes.
fn steer(
    runner: &mut Runner,
    index: usize,
    leader: usize,
    neighbors: &[(i32, i32); RUNNER_COUNT],
    frame: &mut RaceFrame,
    rng: &mut SmallRng,
) -> bool {
    if runner.finished {
        // After the finish the runner slows by rank and its own speed.
        runner.speed -= (runner.rank + 1) * 0x50 + shr(runner.speed, 6);
        if runner.speed < 100 {
            runner.speed = 0;
        } else {
            runner.anim = anim::RUN;
            runner.dash_timer = 0;
            if runner.special == 2 {
                runner.anim_phase = 0;
                runner.anim = anim::DASH;
                runner.speed -= 0x32;
            }
        }
    }
    let moved_speed = runner.speed;
    let course = &mut *frame.course;
    if course.side(runner.next_waypoint, runner.position) < 0 {
        runner.stuck += 1;
        if runner.stuck > STUCK_FRAMES && frame.started && !runner.finished {
            // A runner that does not reach the next waypoint skips ahead.
            runner.waypoint += 2;
            runner.next_waypoint += 2;
            runner.position = course.point(runner.waypoint, runner.lane);
            runner.target = course.point(runner.next_waypoint, runner.lane);
            runner.target_speed = runner.run_speed;
            runner.cruise_speed = runner.target_speed;
            runner.speed = runner.cruise_speed;
            runner.stuck = 0;
            runner.heading_target = heading_between(runner.position, runner.target);
            runner.heading = runner.heading_target;
        }
    } else {
        runner.stuck = 0;
        let mut wrapped = course.wrap(runner.waypoint - 5);
        for candidate in runner.waypoint - 5..runner.waypoint + 0x14 {
            wrapped = course.wrap(candidate);
            if course.side(wrapped, runner.position) < 0 {
                break;
            }
        }
        runner.waypoint = runner.next_waypoint;
        runner.next_waypoint = course.wrap(wrapped);
        let manual_player = index == 0 && frame.player_rides && !runner.automatic;
        if manual_player {
            if runner.final_waypoint < runner.waypoint && runner.dash_timer != 0 {
                frame.events.final_dash = true;
            }
            if runner.stamina > 0 && !runner.finished {
                if frame.input.any(SWITCH) {
                    runner.speed_delta = 2;
                }
                if frame.input.any(CANCEL) {
                    runner.speed_delta = -2;
                }
                if frame.input.any(OK) && runner.stamina > 0 {
                    runner.dash_timer = 2;
                }
            }
        } else {
            if rng.next() < STRATEGY_CHANCE {
                strategy(runner, index, leader, frame.last_place, rng);
                if runner.final_waypoint < runner.waypoint
                    && runner.strategy != RunnerStrategy::Sprinter
                {
                    if runner.final_sprint {
                        runner.dash_timer = 0x32;
                    }
                    if runner.dash_timer != 0 {
                        frame.events.final_dash = true;
                    }
                    runner.lane = shr(runner.lane * 7 + runner.home_lane, 3);
                }
            }
            runner.lane_smoothed = (runner.lane_smoothed + runner.lane) / 2;
        }
        if ((rng.next() & 0x3f) as i32) < runner.cooperation && runner.dash_timer == 0 {
            runner.target_speed += div(runner.target_speed * runner.speed_delta, 100);
            let cap = shr(runner.run_speed * 5, 2);
            if cap < runner.target_speed {
                runner.target_speed = cap;
            }
            if runner.stamina < 0 {
                runner.target_speed = runner.run_speed;
            }
            if runner.run_speed < runner.target_speed {
                runner.stamina -= shr(runner.target_speed - runner.run_speed, 7);
            }
            if runner.speed_delta < 1 {
                if runner.speed_delta < 0 {
                    runner.speed_delta += 1;
                }
            } else {
                runner.speed_delta -= 1;
            }
        }
        if runner.dash_timer == 0 {
            if runner.instant_speed {
                runner.cruise_speed = runner.run_speed;
            } else {
                runner.cruise_speed += div(
                    (runner.target_speed - runner.cruise_speed) * runner.acceleration,
                    100,
                );
            }
        } else {
            runner.dash_timer = (runner.dash_timer - 1).max(0);
            runner.stamina -= runner.stamina_max / 300;
            if runner.stamina < 1 {
                runner.dash_timer = 0;
                runner.stamina = 0;
            }
            runner.anim = if runner.dash_timer == 0 {
                anim::RUN
            } else {
                anim::DASH
            };
            runner.cruise_speed = if !runner.long_start_dash || 0x95 < frame.start_frames {
                runner.dash_speed
            } else {
                0x157c
            };
        }
        if 1 < runner.order && runner.special == 1 {
            runner.cruise_speed = (runner.cruise_speed * 9) / 10;
        }
        if !runner.automatic && frame.player_rides {
            player_steer(runner, frame.input, rng);
        } else {
            ai_lane(runner, index, course, neighbors, rng);
        }
        if !runner.finished {
            let modifier = course.speed_modifier(runner.waypoint, runner.intelligence_class);
            runner.speed = shr(modifier * runner.cruise_speed, 10) + runner.cruise_speed;
            if runner.stamina < TIRED_STAMINA {
                runner.speed -= shr(runner.speed, 2);
                runner.anim = anim::TIRED;
            } else if frame.last_place == index {
                runner.speed += shr(runner.speed, 3);
            }
        }
        if runner.dash_timer == 0 && runner.order < 3 && runner.waypoint < runner.final_waypoint {
            let divisor = if runner.strategy == RunnerStrategy::Sprinter {
                8
            } else {
                7
            };
            runner.speed -= div(runner.speed, runner.order + divisor);
        }
        if let Some(waypoint) = course.waypoint(runner.waypoint) {
            let slow = runner.running_type & i32::from(waypoint.terrain.slowed_types);
            if slow != 0 {
                runner.speed -= shr(runner.speed * slow, 2);
            }
        }
        runner.lane = runner.lane.clamp(LANE_MIN, LANE_MAX);
        runner.target = course.point(runner.next_waypoint, runner.lane);
        let after = course.point(runner.next_waypoint + 1, runner.lane);
        runner.heading_target = heading_between(runner.position, after);
        let current = runner.waypoint;
        let preset = course
            .waypoint(current)
            .and_then(|waypoint| waypoint.camera_preset);
        if let Some(preset) = preset {
            frame.events.camera_presets.push((preset, index));
            for neighbor in [current - 1, current, current + 1] {
                let wrapped = course.wrap(neighbor) as usize;
                if let Some(waypoint) = course.waypoints.get_mut(wrapped) {
                    waypoint.camera_preset = None;
                }
            }
        }
        let trigger = course
            .waypoint(current)
            .and_then(|waypoint| waypoint.object_trigger);
        if let Some(trigger) = trigger {
            frame.events.object_triggers.push(trigger);
        }
    }
    let mut finished_now = false;
    if course.len() - FINISH_MARGIN < runner.waypoint && !runner.finished {
        runner.finished = true;
        runner.target = runner.start;
        finished_now = true;
    }
    // The heading turns a quarter of the way to the target per frame.
    if 3000 < runner.heading - runner.heading_target {
        runner.heading -= 0x1000;
    }
    if runner.heading - runner.heading_target < -3000 {
        runner.heading += 0x1000;
    }
    runner.heading = shr(runner.heading * 3 + runner.heading_target, 2);
    if moved_speed != 0 {
        (runner.position.x, runner.sub_x) = advance(
            runner.position.x,
            runner.sub_x,
            shr(TRIG.sin(Angle(runner.heading)).0 * moved_speed, 6),
        );
        (runner.position.z, runner.sub_z) = advance(
            runner.position.z,
            runner.sub_z,
            shr((-TRIG.cos(Angle(runner.heading))).0 * moved_speed, 6),
        );
    }
    let height = course.height(
        runner.waypoint,
        runner.next_waypoint,
        runner.position,
        runner.position.y,
    );
    runner.position.y = (runner.ground + height) / 2;
    runner.ground = runner.position.y;
    finished_now
}

/// Applies the strategy of an automatic runner at a passed waypoint.
fn strategy(
    runner: &mut Runner,
    index: usize,
    leader: usize,
    last_place: usize,
    rng: &mut SmallRng,
) {
    let cap = shr(runner.run_speed * 5, 2);
    match runner.strategy {
        RunnerStrategy::LastPlaceDash => {
            if last_place == index {
                if runner.dash_timer == 0 {
                    runner.dash_timer = (rng.next() & 0x28) as i32;
                }
            } else if cap < runner.target_speed {
                runner.speed_delta = -5;
            } else if runner.target_speed < (runner.run_speed * 9) / 10 {
                runner.speed_delta = 3;
            } else {
                runner.speed_delta = 0;
            }
        }
        RunnerStrategy::Sprinter => {
            if runner.stamina_max / 3 < runner.stamina {
                runner.speed_delta = 0x14;
                if runner.waypoint < runner.final_waypoint && runner.final_sprint {
                    runner.dash_timer = 10;
                }
            } else if (runner.run_speed * 10) / 9 < runner.target_speed {
                runner.speed_delta = -10;
            } else {
                runner.speed_delta = 2;
            }
        }
        RunnerStrategy::PaceLeader | RunnerStrategy::HoldLane => {
            if runner.strategy == RunnerStrategy::HoldLane
                && runner.final_waypoint < runner.waypoint
            {
                runner.lane = shr(runner.lane * 7 + runner.home_lane, 3);
            }
            // The leader keeps its pace; the others close up to it. The
            // original compares the order gap with 31, which always passes.
            if leader != index {
                if cap < runner.target_speed {
                    runner.speed_delta = -5;
                } else if runner.target_speed < runner.run_speed {
                    runner.speed_delta = 3;
                } else {
                    runner.speed_delta = 0;
                }
            }
        }
    }
}

/// Moves an automatic runner toward the preferred lane of its class.
///
/// Near other runners the lane sometimes jumps by up to three steps of
/// `0x10`; finished runners jump at every close runner.
fn ai_lane(
    runner: &mut Runner,
    index: usize,
    course: &Course,
    neighbors: &[(i32, i32); RUNNER_COUNT],
    rng: &mut SmallRng,
) {
    let mut correction =
        course.preferred_lane(runner.waypoint, runner.intelligence_class) - runner.lane;
    if correction < 0 {
        if -runner.steer_step != correction && runner.steer_step <= -correction {
            correction = runner.steer_base - runner.steer_step;
        }
    } else if runner.steer_step < correction {
        correction = runner.steer_step + runner.steer_base;
    }
    for (other, (waypoint, lane)) in neighbors.iter().enumerate() {
        if other == index || (runner.waypoint - waypoint).abs() >= 0x14 {
            continue;
        }
        let close = (runner.lane - lane).abs() < 0x10 && rng.next() & 0x1f == 0;
        if close || runner.finished {
            correction += ((rng.next() & 7) as i32 - 3) * 0x10;
        }
    }
    runner.lane += correction;
}

/// Steers the player chocobo with Left and Right.
fn player_steer(runner: &mut Runner, input: &ChocoboInput, rng: &mut SmallRng) {
    if ((rng.next() & 0x3f) as i32) < runner.cooperation {
        let step = runner.steer_step + shr(runner.cooperation, 5);
        if input.any(LEFT) {
            runner.lane += step;
        }
        if input.any(RIGHT) {
            runner.lane -= step;
        }
    }
    if input.bits != 0 && runner.cooperation < (rng.next() & 0x1f) as i32 {
        // The chocobo ignores the rider: the lane jumps and stamina drops.
        let jitter = 0x19 - runner.cooperation / 2;
        runner.lane += ((rng.next() & 3) as i32 - 1) * jitter;
        if runner.stamina > 0 && rng.next() & 7 == 0 {
            runner.stamina -= runner.stamina_max / 500;
            if runner.special == 2 {
                runner.dash_timer = 10;
            } else {
                runner.speed -= shr(runner.speed, 2);
            }
        }
    }
}
