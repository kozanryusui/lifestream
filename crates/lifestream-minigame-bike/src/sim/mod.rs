//! Simulates the bike minigame in 30 Hz frames without engine dependencies.
//!
//! [`BikeSim`] owns the course state. The presentation calls
//! [`BikeSim::tick`] once per fixed frame with the sampled input and then
//! reads the road, the actors, the camera, the effects, the HUD state and the
//! sound requests of that frame. A frame runs in this order:
//!
//! 1. Sound cooldowns, course events and the course end sequence.
//! 2. Road advance by the speed; new slices place their scenery.
//! 3. Enemy spawns, actor motion, poses, road clamps and collisions.
//! 4. Effects, the HUD timers and the camera.
//!
//! # Modules
//!
//! | Module | Content |
//! | --- | --- |
//! | `math` | Fixed-point angles, Q12 matrices and placements |
//! | `road` | Slice ring generated from the segment script |
//! | `scenery` | Scenery lanes that place models next to new slices |
//! | `actor` | Actor roles and slots, road coordinates and presentation state |
//! | `player`, `enemy`, `escort` | Cloud, the enemies, the truck and the boss bike |
//! | `collision` | Sphere tests, push-back and hit damage |
//! | `camera` | Camera modes and engine sound pan and volume |
//! | `party`, `effects`, `sound` | HP ratios, spark effects and sound requests |

mod actor;
mod camera;
mod collision;
mod effects;
mod enemy;
mod escort;
pub(crate) mod input;
mod math;
mod party;
mod path;
mod player;
mod road;
mod scenery;
mod sound;

pub(crate) use actor::{Actor, AnimRequest, Attachment, ModelAnim, Slot, SLOT_COUNT};
pub(crate) use camera::Camera;
pub(crate) use effects::Effects;
pub(crate) use math::{Mat3, Placement};
pub(crate) use party::Party;
pub(crate) use road::{Road, Slice, RING};
pub(crate) use scenery::SceneryModel;
pub(crate) use sound::SoundCue;

use actor::{ActorState, Actors, Driver};
use camera::CameraMode;
use input::BikeInput;
use lifestream_fixed::{vector, Angle};
use path::PathFollow;
use scenery::Scenery;
use sound::Sounds;

use lifestream_formats::minigame::bike::{
    BikeCourse, BikeData, BikeMode, BikePath, CourseAction, HudMessage,
};
use lifestream_types::SoundChannel;
use rand::{Rng, RngExt};

/// Start speed in 1/256 slices per frame.
const START_SPEED: i32 = 0x7a;
/// Distance of the course reference point ahead of the course position, in 1/256 slices.
const REFERENCE_AHEAD: i32 = 0x2300;
/// Slices between the newest slice and the event trigger point.
const EVENT_LAG: i32 = 0x2d;
/// Frames before the first enemy can spawn.
const SPAWN_DELAY: i32 = 0x78;
/// Chance per frame and empty slot that an enemy spawns: 1 in this value.
const SPAWN_CHANCE: i32 = 0x3c;
/// Course distance of the far camera fly-by ahead of the reference point.
const FLY_BY_FAR: i32 = 0x29e0;
/// Course distance of the near camera fly-by ahead of the reference point.
const FLY_BY_NEAR: i32 = 0x14f0;
/// Fade alpha increase per frame after the end sequence starts the fade.
const FADE_STEP: u8 = 5;
/// Number of backdrop layers.
pub(crate) const BACKDROP_LAYERS: usize = 4;

/// Holds a running course end sequence.
#[derive(Debug, Clone)]
struct Ending {
    /// Course of the sequence: the story end stops the truck and fades after
    /// 315 frames, the G-Bike end fades after 265 frames.
    mode: BikeMode,
    /// Frames since the sequence started.
    frame: i32,
}

/// Holds the course state of a bike run.
pub(crate) struct BikeSim {
    /// Course of the run.
    pub mode: BikeMode,
    /// Road slice ring.
    pub road: Road,
    /// Scenery models by ring slot.
    pub scenery_models: Vec<Vec<SceneryModel>>,
    /// Ring slots regenerated in the last frame.
    pub new_slices: Vec<usize>,
    /// Actors by role.
    pub actors: Actors,
    /// Course camera with its mode, eye, look-at target and up direction.
    pub camera: Camera,
    /// Party HP ratios.
    pub party: Party,
    /// Spark effects.
    pub effects: Effects,
    /// Sound requests of the last frame.
    pub sounds: Sounds,
    /// G-Bike score; can drop below zero.
    pub score: i32,
    /// G-Bike best score before this run.
    pub best: i32,
    /// Visible backdrop layers indexed by [`BackdropLayer`](lifestream_formats::minigame::bike::BackdropLayer)
    /// order: `bgfar`, `bgfar2`, `bgfar3` and the sky.
    pub backdrop: [bool; BACKDROP_LAYERS],
    /// HUD message of the G-Bike course.
    pub hud: HudMessage,
    /// Fade-out alpha `0..=255`; `None` before the fade starts.
    pub fade: Option<u8>,
    /// Whether the run ended; the scene returns to the field.
    pub finished: bool,
    /// Course tables.
    course: BikeCourse,
    /// Paths that the camera and the actors follow.
    paths: Vec<BikePath>,
    /// Scenery lane progress.
    scenery: Scenery,
    /// Speed in 1/256 slices per frame.
    speed: i32,
    /// Course position in 1/256 slices.
    position: i32,
    /// Sub-slice remainder of the course position.
    fraction: i32,
    /// Next course event.
    event: usize,
    /// Frames before enemies can spawn.
    spawn_delay: i32,
    /// Whether enemy spawns stopped.
    spawns_stopped: bool,
    /// Enemies spawned and not destroyed.
    alive: i32,
    /// Whether the course script ignores the player input.
    locked: bool,
    /// Cloud's roll lean limit from the road edge distance.
    lean_limit: i32,
    /// Cloud's engine volume, used for the swing sounds.
    cloud_volume: i32,
    /// Running course end sequence.
    ending: Option<Ending>,
    /// Serial of the next added actor.
    next_serial: u32,
}

impl BikeSim {
    /// Starts a run on the course of `mode`.
    ///
    /// `best` is the stored G-Bike best score.
    pub(crate) fn new(data: &BikeData, mode: BikeMode, best: u16) -> Self {
        let course = data.course(&mode).clone();
        let mut scenery = Scenery::default();
        let mut road = Road::new();
        let mut scenery_models = vec![Vec::new(); RING];
        for _ in 0..RING {
            let slot = road.generate(&course);
            if let Some(models) = scenery_models.get_mut(slot) {
                *models = scenery.advance(&course, &road, slot);
            }
        }
        let mut sounds = Sounds::default();
        sounds.play(0xb3, SoundChannel::Channel4, 0);
        sounds.play(299, SoundChannel::Channel3, 0);
        Self {
            actors: Actors::new(&mode),
            mode,
            road,
            scenery_models,
            new_slices: (0..RING).collect(),
            camera: Camera::default(),
            party: Party::new(),
            effects: Effects::default(),
            sounds,
            score: 0,
            best: i32::from(best),
            backdrop: [false; BACKDROP_LAYERS],
            hud: HudMessage::None,
            fade: None,
            finished: false,
            course,
            paths: data.paths.clone(),
            scenery,
            speed: START_SPEED,
            position: 0,
            fraction: 0,
            event: 0,
            spawn_delay: SPAWN_DELAY,
            spawns_stopped: false,
            alive: 0,
            locked: false,
            lean_limit: 0x200,
            cloud_volume: 0x7f,
            ending: None,
            next_serial: 2,
        }
    }

    /// Returns the course reference distance in 1/256 slices.
    pub(crate) fn reference(&self) -> i32 {
        self.position + REFERENCE_AHEAD
    }

    /// Runs a frame.
    pub(crate) fn tick(&mut self, input: &BikeInput, rng: &mut impl Rng) {
        self.sounds.cues.clear();
        self.new_slices.clear();
        let input = if self.locked {
            BikeInput::default()
        } else {
            *input
        };
        self.sounds.tick();
        self.run_event();
        self.run_ending();
        self.advance_road();
        self.update_actors(&input, rng);
        self.effects.tick();
        if self.mode == BikeMode::Story {
            self.party.tick(rng);
        }
        if let Some(alpha) = &mut self.fade {
            *alpha = alpha.saturating_add(FADE_STEP);
        }
        let reference = self.reference();
        self.cloud_volume =
            self.camera
                .update(&self.actors, &self.road, reference, &mut self.sounds);
    }

    /// Runs the next course event when the road passed its distance.
    fn run_event(&mut self) {
        let Some(event) = self.course.events.get(self.event) else {
            return;
        };
        if event.distance >= self.road.generated - EVENT_LAG {
            return;
        }
        let action = event.action.clone();
        self.event += 1;
        let reference = self.reference();
        match action {
            CourseAction::CameraFlyByFar => {
                self.camera.mode = CameraMode::FlyBy(reference + FLY_BY_FAR);
            }
            CourseAction::CameraFlyByNear => {
                self.camera.mode = CameraMode::FlyBy(reference + FLY_BY_NEAR);
            }
            CourseAction::CameraChase => self.camera.mode = CameraMode::Chase,
            CourseAction::CameraIntro => self.camera.follow(&self.paths, 5, 160_000),
            CourseAction::EnemiesRetreat => {
                for enemy in self.actors.enemies.iter_mut().flatten() {
                    enemy.brain.retreat = true;
                }
                self.spawns_stopped = true;
            }
            CourseAction::Backdrop { layer, visible } => {
                if let Some(shown) = self.backdrop.get_mut(layer as usize) {
                    *shown = visible;
                }
            }
            CourseAction::BossEnters => {
                self.sounds.stop(SoundChannel::Channel3);
                self.sounds.play(0x126, SoundChannel::Channel3, 0);
                self.enter_boss();
            }
            CourseAction::StoryFinish => self.start_story_ending(),
            CourseAction::GBikeFinish => self.start_g_bike_ending(),
            CourseAction::Hud(message) => self.hud = message,
            CourseAction::CloudToRightLane => {
                self.actors.cloud.actor.state = ActorState::Scripted;
            }
            CourseAction::Ignored(_) => {}
        }
    }

    /// Adds the boss bike unless it is on the course.
    fn enter_boss(&mut self) {
        if self.actors.boss.is_none() {
            self.actors.boss = Some(Driver::boss(self.next_serial));
            self.next_serial += 1;
        }
    }

    /// Starts the story end: Cloud, the boss bike and the truck follow paths.
    fn start_story_ending(&mut self) {
        self.enter_boss();
        let paths = &self.paths;
        let cloud = &mut self.actors.cloud;
        cloud.brain.stop = 0;
        cloud.actor.body.path =
            Some(PathFollow::new(paths, 7, 0x10000).with_origin(-0xc800, 0x38400));
        if let Some(boss) = &mut self.actors.boss {
            boss.actor.state = ActorState::Scripted;
            boss.actor.body.path =
                Some(PathFollow::new(paths, 6, 0x10000).with_origin(0xaa00, 0x1f400));
        }
        let truck = &mut self.actors.truck.actor;
        truck.state = ActorState::Scripted;
        truck.body.path = Some(PathFollow::new(paths, 8, 0x10000).with_origin(-0xb400, 0x5dc00));
        self.camera.follow(paths, 2, 0x10000);
        self.locked = true;
        self.ending = Some(Ending {
            mode: BikeMode::Story,
            frame: 0,
        });
    }

    /// Starts the G-Bike end unless an end sequence runs: Cloud and the truck stop.
    fn start_g_bike_ending(&mut self) {
        if self.ending.is_some() {
            return;
        }
        let cloud = &mut self.actors.cloud;
        cloud.actor.look.visible_nodes = cloud.actor.look.visible_nodes.saturating_sub(1);
        cloud.brain.stop = 0x4a;
        self.actors.truck.brain.stop = 0x31;
        self.camera.follow(&self.paths, 9, 0x10000);
        self.locked = true;
        self.hud = HudMessage::Finish;
        self.ending = Some(Ending {
            mode: BikeMode::GBike,
            frame: 0,
        });
    }

    /// Advances the course end sequence by a frame.
    fn run_ending(&mut self) {
        let Some(ending) = &mut self.ending else {
            return;
        };
        let frame = ending.frame;
        ending.frame += 1;
        let story = ending.mode == BikeMode::Story;
        let (decay_start, decay, skid, skid_end, fade, finish) = if story {
            (0xb4, 3, 0xb8, 0xcb, 0x13b, 0x1c2)
        } else {
            (5, 10, 5, 0x19, 0x109, 400)
        };
        if story && frame > 0xdc {
            if let Some(boss) = &mut self.actors.boss {
                boss.brain.anim += 1;
            }
        }
        if frame > decay_start {
            self.speed = (self.speed - decay).max(0);
        }
        if frame == fade {
            self.sounds.cues.push(SoundCue::FadeOut { frames: 0xf0 });
            self.fade = Some(0);
        }
        if story && frame > fade {
            self.sounds
                .cues
                .push(SoundCue::MusicVolume((0x7f - (frame - fade)).max(0) as u8));
        }
        if frame == skid {
            for channel in [SoundChannel::Channel3, SoundChannel::Channel4] {
                self.sounds.volume(channel, 0x7f);
                self.sounds.tempo(channel, 1);
                self.sounds.play(0x241, channel, 0);
            }
            if !story {
                self.actors.cloud.actor.body.z -= 0x2800;
                self.actors.truck.actor.body.z += 0x6400;
            }
        }
        if frame == skid_end {
            for channel in [SoundChannel::Channel3, SoundChannel::Channel4] {
                self.sounds.stop(channel);
                self.sounds.volume(channel, 0);
            }
        }
        if frame == finish {
            self.finished = true;
        }
    }

    /// Advances the course position by the speed and generates the passed slices.
    fn advance_road(&mut self) {
        self.position += self.speed;
        let slices = (self.fraction + self.speed) >> 8;
        self.fraction = (self.fraction + self.speed) & 0xff;
        for _ in 0..slices {
            let slot = self.road.generate(&self.course);
            let models = self.scenery.advance(&self.course, &self.road, slot);
            if let Some(entry) = self.scenery_models.get_mut(slot) {
                *entry = models;
            }
            self.new_slices.push(slot);
        }
    }

    /// Spawns enemies and updates every actor for a frame.
    fn update_actors(&mut self, input: &BikeInput, rng: &mut impl Rng) {
        let reference = self.reference();
        for slot in &Slot::ALL {
            if let Some(actor) = self.actors.get_mut(slot) {
                actor.look.reset_frame();
            }
        }
        self.spawn_enemies(rng);
        self.steer(input, rng);
        self.pose(input, reference, rng);
        self.clamp(reference);
        for contact in collision::detect(&self.actors, &self.road, reference) {
            self.resolve(&contact, rng);
        }
    }

    /// Spawns enemies into empty enemy slots.
    fn spawn_enemies(&mut self, rng: &mut impl Rng) {
        if !self.spawns_stopped && self.spawn_delay == 0 {
            for (index, slot) in self.actors.enemies.iter_mut().enumerate() {
                if rng.random_range(0..SPAWN_CHANCE) == 0 && slot.is_none() {
                    *slot = Some(Driver::enemy(
                        self.next_serial,
                        index,
                        enemy::random_type(rng),
                    ));
                    self.next_serial += 1;
                    self.alive += 1;
                }
            }
        }
        if self.spawn_delay > 0 {
            self.spawn_delay -= 1;
        }
    }

    /// Updates the motion of every actor.
    fn steer(&mut self, input: &BikeInput, rng: &mut impl Rng) {
        if self.actors.cloud.actor.state == ActorState::Scripted {
            self.locked = true;
        }
        let Actors {
            cloud,
            truck,
            enemies,
            boss,
        } = &mut self.actors;
        if player::steer(cloud, input, &self.mode, self.lean_limit) {
            truck.brain.stop = 0x31;
        }
        escort::steer_truck(truck, rng);
        if let Some(boss) = boss {
            escort::steer_boss(boss, &truck.actor.body, &mut self.sounds, rng);
        }
        let cloud_swinging = cloud.brain.swing != 0;
        for slot in enemies.iter_mut() {
            let Some(enemy) = slot else {
                continue;
            };
            let targets = enemy::Targets {
                cloud: &cloud.actor.body,
                truck: &truck.actor.body,
                cloud_swinging,
                cloud_distance: vector::length(
                    cloud.actor.look.placement.position - enemy.actor.look.placement.position,
                ),
                alive: self.alive,
            };
            if enemy::steer(enemy, &targets, rng) {
                *slot = None;
            }
        }
    }

    /// Builds the poses of every actor and applies Cloud's swing hits.
    fn pose(&mut self, input: &BikeInput, reference: i32, rng: &mut impl Rng) {
        if let Some(side) = self.pose_cloud(input, reference, rng) {
            self.swing_hits(&side, rng);
        }
        escort::pose_truck(&mut self.actors.truck, &self.road, reference);
        for slot in &mut self.actors.enemies {
            let Some(enemy) = slot else {
                continue;
            };
            let outcome = enemy::pose(enemy, &self.road, reference);
            if outcome.sparks {
                self.effects.spawn(enemy.actor.look.placement.clone());
            }
            if outcome.removed {
                *slot = None;
            }
        }
        if let Some(boss) = &mut self.actors.boss {
            escort::pose_boss(boss, &self.road, reference);
        }
    }

    /// Hits the enemies in the strike arc of Cloud's swing.
    ///
    /// The boss bike in the arc plays the hit sound but takes no hit.
    fn swing_hits(&mut self, side: &player::SwingSide, rng: &mut impl Rng) {
        let cloud = &self.actors.cloud.actor;
        let targets: Vec<Slot> = self
            .actors
            .iter()
            .filter(|(slot, actor)| {
                matches!(slot, Slot::Enemy(_) | Slot::Boss)
                    && matches!(actor.state, ActorState::Active | ActorState::Hit { .. })
                    && vector::length(actor.look.placement.position - cloud.look.placement.position)
                        < 0xa0
                    && player::in_strike_arc(
                        side,
                        Angle(cloud.body.angle_to(&actor.body)).masked().0,
                    )
            })
            .map(|(slot, _)| slot)
            .collect();
        if targets.is_empty() {
            return;
        }
        self.sounds
            .volume(SoundChannel::Channel2, self.cloud_volume);
        self.sounds.play(0x12, SoundChannel::Channel2, -30);
        self.sounds.tempo(SoundChannel::Channel2, 0);
        for slot in &targets {
            self.hit(slot, 0x32, rng);
        }
    }

    /// Keeps the actors inside the road and updates Cloud's lean limit.
    fn clamp(&mut self, reference: i32) {
        for slot in &Slot::ALL {
            let Some(actor) = self.actors.get_mut(slot) else {
                continue;
            };
            let body = &mut actor.body;
            let width = self.road.slice(body.distance(reference) >> 8).width;
            let half = ((width >> 1) - 0x60) * 0x100;
            // The boss bike keeps a wider margin from the road edges.
            let limit = if *slot == Slot::Boss {
                half - 0x7800
            } else {
                half
            };
            body.x = body.x.min(limit).max(-limit);
            if *slot == Slot::Cloud {
                body.z = body.z.min(body.z_max).max(body.z_min);
                self.lean_limit = player::lean_limit(body.x, half);
            }
        }
    }
}
