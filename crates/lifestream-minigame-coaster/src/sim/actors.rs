//! Runs the actors of the ride: targets, debris, the gun, the sky and the
//! ride events.
//!
//! The ride keeps 100 actor slots. Spawn records and code spawns copy a
//! template actor; record spawns first copy the record's path, path speed
//! and parameters into the template, so code spawns keep the parameters of
//! the last record. At most 99 actors exist at a time.
//!
//! An actor update runs its type behavior, then the actor draws and runs
//! the hit test. A hit applies on the next update.
//!
//! # Coordinate space
//!
//! Positions use PSX world units with Y pointing down; rotations use
//! `0x1000` units per turn.

use super::{
    math::rotation,
    sound::SoundCue,
    track::{track_point, View},
    RideRandom,
};
use lifestream_fixed::{vector, Angle};

use bevy::math::{IVec3, Mat3, Vec3};
use lifestream_formats::minigame::coaster::{ActorKind, CoasterData};
use rand::rngs::SmallRng;

/// Parameter `p0`: score of the kill. The event types use it differently.
const SCORE: usize = 0;
/// Parameter `p1`: path loop flag of the path types.
const PATH_LOOP: usize = 1;
/// Parameter `p2`: step after which the actor disappears. The stop and speed
/// change events use it differently.
const END_STEP: usize = 2;
/// Parameter `p10`: kill effect.
const KILL_EFFECT: usize = 10;
/// Parameter `p11`: X turn of kill effect `3`.
const KILL_SPIN: usize = 11;
/// Parameter `p13`: hit points.
const HIT_POINTS: usize = 13;
/// Parameter `p14`: model swap flag of kill effect `5`, added to [`SWAP_MODEL`].
const SWAP_MODEL_OFFSET: usize = 14;
/// Parameter `p17`: sound when the actor appears.
const SPAWN_SOUND: usize = 17;
/// Parameter `p18`: sound of the kill.
const KILL_SOUND: usize = 18;
/// Work value of the path types: path position in 1/65536 points.
const PATH_POSITION: usize = 0;
/// Work value of the path types: last path position in 1/65536 points.
const PATH_END: usize = 1;
/// Number of actor slots.
pub(crate) const SLOT_COUNT: usize = 100;
/// Actor count at which spawns fail.
const MAX_ACTIVE: usize = 99;
/// First model of the kill effect `5` swap.
const SWAP_MODEL: i32 = 91;
/// Model whose first two triangles mark the gun muzzles.
const MUZZLE_MODEL: usize = 79;
/// Speed below which kill effect `5` applies hits.
const SWAP_HIT_SPEED: i32 = 0x4015;
/// Track offset of the gun ahead of the camera: about four track points.
const GUN_AHEAD: u32 = 0x3fffc;
/// Height of the sky above the camera.
const SKY_HEIGHT: i32 = 0x9c4;

/// Holds an actor.
#[derive(Debug, Clone, Default)]
pub(crate) struct Actor {
    /// Position in world units.
    pub position: IVec3,
    /// Rotation X, Y and Z.
    pub rotation: [i16; 3],
    /// Actor type.
    pub kind: ActorKind,
    /// Whether a shot hit the actor in the last hit test.
    hit: bool,
    /// Model of the spawn.
    pub model: i32,
    /// Alive flag or remaining ticks, by type.
    alive: i32,
    /// First-update flag: `1` until the first update ends.
    frame: i32,
    /// Ticks since the first update.
    ticks: i32,
    /// Path of the spawn record.
    path_id: i32,
    /// Path speed in 1/65536 points per tick.
    path_speed: i32,
    /// Work values; their meaning depends on the type. The path types keep
    /// their path position in [`PATH_POSITION`] and its end in [`PATH_END`].
    work: [i32; 4],
    /// Type parameters `p0..p19`. The constants such as [`HIT_POINTS`] name the
    /// slots that most types share; `p3..p9` and the event parameters depend
    /// on the type.
    params: [i32; 20],
    /// Points of the actor path.
    path: Vec<[i16; 3]>,
    /// Model that draws; kill effect `5` swaps it.
    pub draw_model: i32,
    /// Bounding box face centers in model space.
    hit_points: [IVec3; 6],
}

/// Holds a drawn actor.
#[derive(Debug, Clone)]
pub(crate) struct ActorDraw {
    /// Index into the ride models of the drawn actor.
    pub model: i32,
    /// Position in world units.
    pub position: IVec3,
    /// Rotation X, Y and Z.
    pub rotation: [i16; 3],
}

/// Holds the score popup of a kill.
#[derive(Debug, Clone, Default)]
pub(crate) struct Popup {
    /// Model of the killed actor; `0` hides the popup.
    pub model: i32,
    /// Points of the kill.
    pub points: i32,
    /// Remaining ticks.
    pub timer: i32,
    /// Whether the popup draws this tick.
    pub visible: bool,
    /// Rotation X, Y and Z.
    pub rotation: [i16; 3],
}

/// Holds the ride state that actors read and change.
pub(crate) struct ActorWorld<'a> {
    /// Ride data.
    pub data: &'a CoasterData,
    /// Camera of the tick.
    pub view: &'a View,
    /// Track position of the camera after this tick's advance.
    pub track_position: u32,
    /// Steps passed in the ride; a step is four track points.
    pub step: i32,
    /// Ride speed.
    pub speed: &'a mut i32,
    /// Ride score that kills add their points to.
    pub score: &'a mut i32,
    /// Beam power `8..=0x80`.
    pub power: i32,
    /// Whether a shot fired this tick.
    pub fired: bool,
    /// Cursor in 320 by 240 pixels.
    pub cursor: (i32, i32),
    /// Score popup.
    pub popup: &'a mut Popup,
    /// Fade alpha drawn this tick.
    pub fade: &'a mut Option<u8>,
    /// Whether the ride draws; the start actor sets it and the end actor clears it.
    pub drawing: &'a mut bool,
    /// Whether the end actor finished.
    pub quit: &'a mut bool,
    /// Ticks since the ride started; it replaces the wall clock.
    pub clock: i32,
    /// Sound requests.
    pub sounds: &'a mut Vec<SoundCue>,
    /// Effect channel of the last sound, `0` or `1`.
    pub sound_channel: &'a mut u8,
    /// Application random generator for spawn choices.
    pub rng: &'a mut SmallRng,
}

impl ActorWorld<'_> {
    /// Plays a sound effect on channel 1 or 2, alternating.
    pub(crate) fn effect(&mut self, id: i32) {
        play_effect(self.sounds, self.sound_channel, id);
    }
}

/// Plays a sound effect on channel 1 or 2, alternating: tempo `0`, the
/// effect and volume `0x7f`.
pub(crate) fn play_effect(sounds: &mut Vec<SoundCue>, channel: &mut u8, id: i32) {
    *channel = (*channel + 1) & 1;
    let channel = if *channel == 0 { 1 } else { 2 };
    sounds.push(SoundCue::ChannelTempo { channel, tempo: 0 });
    sounds.push(SoundCue::Channel {
        channel,
        id: id as u16,
    });
    sounds.push(SoundCue::ChannelVolume {
        channel,
        volume: 0x7f,
    });
}

/// Holds the actor slots.
pub(crate) struct Actors {
    /// Slots; `None` for free slots.
    slots: Vec<Option<Actor>>,
    /// Free slots, the next free slot last.
    free: Vec<usize>,
    /// Number of actors, including the one that updates.
    count: usize,
    /// Template that spawns copy.
    template: Actor,
    /// Next spawn record.
    next_record: usize,
    /// Step up to which the records spawned.
    spawned_step: i32,
    /// Actors drawn in the last tick.
    pub drawn: Vec<ActorDraw>,
    /// Muzzle points of the gun in 640 by 480 pixels, from the last gun draw.
    pub muzzles: [(i32, i32); 2],
}

impl Actors {
    /// Creates empty slots.
    pub(crate) fn new() -> Self {
        Self {
            slots: vec![None; SLOT_COUNT],
            free: (0..SLOT_COUNT).rev().collect(),
            count: 0,
            template: Actor {
                frame: 1,
                ..Actor::default()
            },
            next_record: 0,
            spawned_step: 0,
            drawn: Vec::new(),
            muzzles: [(0, 0); 2],
        }
    }

    /// Spawns the records of the steps up to `step`.
    fn spawn_records(&mut self, data: &CoasterData, step: i32) {
        for step in self.spawned_step..step {
            let count = usize::try_from(step)
                .ok()
                .and_then(|step| data.spawn_counts.get(step))
                .copied()
                .unwrap_or(0);
            for _ in 0..count {
                let Some(record) = data.spawns.get(self.next_record) else {
                    break;
                };
                self.template.params = record.parameters;
                self.template.path_id = record.path;
                self.template.path_speed = record.path_speed;
                self.spawn(data, IVec3::ZERO, record.kind, i32::from(record.model));
                self.next_record += 1;
            }
        }
        self.spawned_step = step;
    }

    /// Spawns a copy of the template at a position; fails silently when 99
    /// actors exist.
    pub(crate) fn spawn(
        &mut self,
        data: &CoasterData,
        position: IVec3,
        kind: ActorKind,
        model: i32,
    ) {
        self.template.position = position;
        self.template.kind = kind;
        self.template.model = model;
        self.template.frame = 1;
        self.template.hit = false;
        if self.count >= MAX_ACTIVE {
            return;
        }
        let Some(slot) = self.free.pop() else {
            return;
        };
        self.count += 1;
        let mut actor = self.template.clone();
        actor.draw_model = model;
        actor.hit_points = hit_points(data, model);
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = Some(actor);
        }
    }

    /// Spawns a code actor at a position whose components the ride passes as
    /// 16-bit values; code spawns clear `p12` of the template.
    fn spawn_short(&mut self, data: &CoasterData, position: IVec3, kind: ActorKind, model: i32) {
        self.template.params[12] = 0;
        let position = position.map(|value| i32::from(value as i16));
        self.spawn(data, position, kind, model);
    }

    /// Sets the score check parameters of a code spawn.
    fn set_template_speed_change(&mut self) {
        self.template.params[0] = 300;
        self.template.params[1] = 400;
        self.template.params[2] = 0;
    }

    /// Spawns the records of the new steps and updates every actor.
    pub(crate) fn update(&mut self, world: &mut ActorWorld) {
        self.spawn_records(world.data, world.step);
        self.drawn.clear();
        for slot in 0..SLOT_COUNT {
            let Some(mut actor) = self.slots.get_mut(slot).and_then(Option::take) else {
                continue;
            };
            let mut removed = false;
            let mut gun = false;
            self.behave(&mut actor, world, &mut removed, &mut gun);
            self.drawn.push(ActorDraw {
                model: actor.draw_model,
                position: actor.position,
                rotation: actor.rotation,
            });
            if gun {
                self.muzzles = muzzles(world.data, world.view, &actor);
            } else {
                hit_test(world, &mut actor);
            }
            if removed {
                self.free.push(slot);
                self.count = self.count.saturating_sub(1);
            } else if let Some(entry) = self.slots.get_mut(slot) {
                *entry = Some(actor);
            }
        }
    }

    /// Runs the type behavior of an actor.
    ///
    /// `removed` turns true when the actor leaves; `gun` turns true for the
    /// gun, which draws without a hit test.
    fn behave(
        &mut self,
        actor: &mut Actor,
        world: &mut ActorWorld,
        removed: &mut bool,
        gun: &mut bool,
    ) {
        let data = world.data;
        let step = world.step;
        match actor.kind {
            ActorKind::PathTurn | ActorKind::PathFacing | ActorKind::Gun => {
                if actor.frame == 1 {
                    if actor.params[SPAWN_SOUND] != 0 {
                        world.effect(actor.params[SPAWN_SOUND]);
                    }
                    if actor.kind == ActorKind::Gun {
                        load_rail_path(actor, data);
                    } else {
                        load_path(actor, data);
                    }
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.ticks = 0;
                    actor.hit = false;
                    actor.work[PATH_POSITION] = 0;
                    actor.work[PATH_END] = path_end(actor, 1);
                } else {
                    actor.ticks += 1;
                }
                advance_path(actor, step);
                if actor.alive == 0 {
                    *removed = true;
                    return;
                }
                match actor.kind {
                    ActorKind::PathTurn => {
                        actor.position = path_point(&actor.path, actor.work[PATH_POSITION]);
                        for (angle, speed) in actor.rotation.iter_mut().zip(&actor.params[3..6]) {
                            *angle = angle.wrapping_add(*speed as i16);
                        }
                    }
                    ActorKind::PathFacing => {
                        actor.position = path_point(&actor.path, actor.work[PATH_POSITION]);
                        let end = path_end(actor, 1);
                        let next = if end == 0 {
                            actor.position
                        } else {
                            path_point(
                                &actor.path,
                                actor.work[PATH_POSITION].wrapping_add(0x10000) % end,
                            )
                        };
                        let delta = next - actor.position;
                        let horizontal = vector::isqrt(i64::from(
                            delta
                                .x
                                .wrapping_mul(delta.x)
                                .wrapping_add(delta.z.wrapping_mul(delta.z)),
                        ));
                        actor.rotation = [
                            Angle::atan2(delta.y, horizontal).0 as i16,
                            (-0x400 - Angle::atan2(delta.z, delta.x).0) as i16,
                            0,
                        ];
                    }
                    _ => {
                        *gun = true;
                        let point =
                            track_point(data, world.track_position.wrapping_add(GUN_AHEAD), 10);
                        actor.position = point.position;
                        actor.rotation = point.rotation.map(|angle| angle as i16);
                    }
                }
                if actor.hit {
                    self.apply_hit(actor, world);
                }
            }
            ActorKind::PathDrift => {
                if actor.frame == 1 {
                    if actor.params[SPAWN_SOUND] != 0 {
                        world.effect(actor.params[SPAWN_SOUND]);
                    }
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    let range = actor.params[3];
                    let random = if range == 0 {
                        0
                    } else {
                        world.rng.next() % range
                    };
                    actor.work = [random * 2 - range - 1, 0, 0, path_end(actor, 1)];
                    actor.rotation = [0; 3];
                    actor.position = path_point(&actor.path, 0);
                }
                actor.work[2] = actor.work[2].wrapping_add(actor.path_speed);
                if actor.work[3] < actor.work[2] || actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.work[0] < actor.work[1] {
                    actor.work[1] -= 5;
                }
                if actor.work[1] < actor.work[0] {
                    actor.work[1] += 5;
                }
                actor.rotation[0] = actor.work[1] as i16;
                actor.rotation[1] = actor.rotation[1].wrapping_add(actor.params[4] as i16);
                if actor.alive == 0 {
                    *removed = true;
                } else {
                    actor.position = path_point(&actor.path, actor.work[2]);
                    if actor.hit {
                        self.apply_hit(actor, world);
                    }
                }
            }
            ActorKind::Sky => {
                actor.position = world.view.position - IVec3::new(0, SKY_HEIGHT, 0);
                actor.rotation = [0; 3];
            }
            ActorKind::Fall => {
                if actor.frame == 1 {
                    if actor.params[SPAWN_SOUND] != 0 {
                        world.effect(actor.params[SPAWN_SOUND]);
                    }
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    actor.position = path_point(&actor.path, 0);
                }
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.params[3] < step {
                    actor.work[1] += 4;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else {
                    actor.position.y = actor.position.y.wrapping_add(actor.work[1]);
                    if 0 < actor.position.y {
                        actor.alive = 0;
                    }
                    if actor.hit {
                        self.apply_hit(actor, world);
                    }
                }
            }
            ActorKind::PathSpin => {
                if actor.frame == 1 {
                    if actor.params[SPAWN_SOUND] != 0 {
                        world.effect(actor.params[SPAWN_SOUND]);
                    }
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    actor.work[PATH_POSITION] = 0;
                    actor.work[PATH_END] = path_end(actor, 1);
                    actor.rotation = [
                        actor.params[3] as i16,
                        actor.params[4] as i16,
                        actor.params[5] as i16,
                    ];
                } else {
                    actor.ticks += 1;
                }
                advance_path(actor, step);
                for (angle, speed) in actor.rotation.iter_mut().zip(&actor.params[6..9]) {
                    *angle = angle.wrapping_add(*speed as i16);
                }
                let swap = actor.params[KILL_EFFECT] == 5;
                if swap {
                    actor.draw_model = SWAP_MODEL + actor.params[SWAP_MODEL_OFFSET];
                }
                if actor.params[SWAP_MODEL_OFFSET] == 1 {
                    actor.params[SWAP_MODEL_OFFSET] = 0;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else {
                    actor.position = path_point(&actor.path, actor.work[PATH_POSITION]);
                    if actor.hit {
                        if !swap || *world.speed < SWAP_HIT_SPEED {
                            self.apply_hit(actor, world);
                        }
                        if swap {
                            actor.params[SWAP_MODEL_OFFSET] = 1;
                        }
                    }
                }
            }
            ActorKind::Tilt | ActorKind::TiltAlt => {
                if actor.frame == 1 {
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    actor.rotation = [actor.params[3] as i16, actor.params[4] as i16, 0];
                    actor.position = path_point(&actor.path, 0);
                    actor.work[0] = 0;
                }
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.params[5] < step {
                    let tilted = actor.work[0];
                    actor.work[0] += 1;
                    if tilted < actor.params[7] {
                        actor.rotation[0] = actor.rotation[0].wrapping_add(actor.params[6] as i16);
                    }
                }
                if actor.alive == 0 {
                    *removed = true;
                } else if actor.hit {
                    self.apply_hit(actor, world);
                }
            }
            ActorKind::Burst => {
                if actor.frame == 1 {
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    actor.work[0] = 0;
                    actor.position = path_point(&actor.path, 0);
                }
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else {
                    actor.position.y = actor.position.y.wrapping_sub(actor.params[3]);
                    actor.params[3] = actor.params[3].wrapping_sub(actor.params[4]);
                    if actor.params[3] < 0 {
                        world.effect(0x98);
                        for _ in 0..20 {
                            let model = world.rng.next() % 3 + 0x44;
                            self.spawn_short(data, actor.position, ActorKind::Rock, model);
                        }
                        actor.alive = 0;
                    }
                }
            }
            ActorKind::Rock => {
                if actor.frame == 1 {
                    actor.hit = false;
                    actor.alive = 100;
                    actor.frame = 0;
                    actor.ticks = 0;
                    actor.work[0] = world.rng.next() % 60 - 30;
                    actor.work[1] = world.rng.next() % 60 - 30;
                    actor.work[2] = world.rng.next() % 60 - 30;
                } else {
                    actor.ticks += 1;
                }
                drift(actor, [10, 400, 200]);
                count_down(actor, removed);
            }
            ActorKind::RockFall => {
                world.effect(0x8e);
                for _ in 0..actor.params[3] {
                    self.spawn_short(
                        data,
                        IVec3::new(0x3446, -10000, 0x20cb),
                        ActorKind::FallingRock,
                        0x2a,
                    );
                }
                *removed = true;
                // The ride falls through to the falling rock behavior with the
                // removed actor; it draws once more and draws three random
                // values.
                self.falling_rock(actor, world, &mut false);
            }
            ActorKind::FallingRock => self.falling_rock(actor, world, removed),
            ActorKind::SmokeRise => {
                if actor.frame == 1 {
                    world.effect(10);
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                    actor.ticks = 0;
                    actor.work[0] = -0x46;
                    actor.position = path_point(&actor.path, 0);
                }
                actor.work[0] += 1;
                actor.ticks += 1;
                if actor.ticks == 5 {
                    for _ in 0..actor.params[3] {
                        let z = actor.position.z - 0x32 + world.rng.next() % 100;
                        let y = actor.position.y + 500;
                        let x = actor.position.x - 0x32 + world.rng.next() % 100;
                        self.spawn_short(data, IVec3::new(x, y, z), ActorKind::Smoke, 0x2a);
                    }
                    self.spawn_short(data, actor.position, ActorKind::SmokeColumn, 0x29);
                }
                if actor.work[0] < 0 {
                    actor.rotation[1] = actor.rotation[1].wrapping_add(0x14);
                }
                if actor.work[0] == 0x50 {
                    actor.alive = 0;
                }
                actor.position.y = actor.position.y.wrapping_add(actor.work[0]);
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else if actor.hit {
                    self.apply_hit(actor, world);
                }
            }
            ActorKind::Smoke => {
                if actor.frame == 1 {
                    actor.hit = false;
                    actor.alive = 200;
                    actor.frame = 0;
                    actor.ticks = 0;
                    actor.work[0] = world.rng.next() % 0x50 - 0x28;
                    actor.work[1] = world.rng.next() % 0x50 - 0x28;
                    actor.work[2] = -(world.rng.next() % 0x28 + 0x28);
                } else {
                    actor.ticks += 1;
                }
                actor.work[2] += 1;
                for (angle, speed) in actor.rotation.iter_mut().zip([0x1e0, 0x28, 0x262]) {
                    *angle = angle.wrapping_add(speed);
                }
                actor.position += IVec3::new(actor.work[0], actor.work[2], actor.work[1]);
                count_down(actor, removed);
            }
            ActorKind::SmokeColumn => {
                if actor.frame == 1 {
                    actor.hit = false;
                    actor.alive = 200;
                    actor.frame = 0;
                    actor.ticks = 0;
                    actor.work[0] = -0x3c;
                } else {
                    actor.ticks += 1;
                }
                if 0x14 < actor.ticks {
                    actor.position.y = actor.position.y.wrapping_add(actor.work[0]);
                    actor.work[0] += 1;
                }
                count_down(actor, removed);
            }
            ActorKind::PathWait => {
                if actor.frame == 1 {
                    if actor.params[SPAWN_SOUND] != 0 {
                        world.effect(actor.params[SPAWN_SOUND]);
                    }
                    load_path(actor, data);
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.ticks = 0;
                    actor.hit = false;
                    actor.work[PATH_POSITION] = 0;
                    actor.work[PATH_END] = path_end(actor, 2);
                } else {
                    actor.ticks += 1;
                }
                if actor.params[3] < step {
                    actor.work[PATH_POSITION] =
                        actor.work[PATH_POSITION].wrapping_add(actor.path_speed);
                }
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else {
                    if actor.hit {
                        self.apply_hit(actor, world);
                    }
                    if actor.work[PATH_POSITION] < actor.work[PATH_END] {
                        actor.position = path_point(&actor.path, actor.work[PATH_POSITION]);
                        actor.rotation = [0; 3];
                    }
                }
            }
            ActorKind::SparkEmitter => {
                if actor.frame == 1 {
                    actor.alive = 0x14;
                    actor.frame = 0;
                    actor.ticks = 0;
                    actor.hit = false;
                } else {
                    actor.ticks += 1;
                }
                self.spawn_short(data, actor.position, ActorKind::Spark, 0x2a);
                count_down(actor, removed);
            }
            ActorKind::Spark | ActorKind::Shard => {
                let (range, spin) = if actor.kind == ActorKind::Spark {
                    ([0x14, 0x28, 0x14], [10, 100, 0x14])
                } else {
                    ([200, 200, 200], [0, 300, 0])
                };
                if actor.frame == 1 {
                    actor.hit = false;
                    actor.alive = 0x32;
                    actor.frame = 0;
                    actor.ticks = 0;
                    for (work, range) in actor.work.iter_mut().zip(range) {
                        *work = world.rng.next() % range - range / 2;
                    }
                } else {
                    actor.ticks += 1;
                }
                drift(actor, spin);
                count_down(actor, removed);
            }
            ActorKind::Hidden => {
                if actor.frame == 1 {
                    actor.frame = 0;
                    actor.alive = 1;
                    actor.hit = false;
                }
                if actor.params[END_STEP] < step {
                    actor.alive = 0;
                }
                if actor.alive == 0 {
                    *removed = true;
                } else if actor.hit {
                    self.apply_hit(actor, world);
                }
            }
            ActorKind::ScoreCheck => {
                if *world.score < actor.params[0] {
                    self.set_template_speed_change();
                    self.spawn_short(data, actor.position, ActorKind::Speed, 0x1e);
                }
                *removed = true;
            }
            ActorKind::Start => {
                if actor.frame == 1 {
                    actor.frame = 0;
                    actor.ticks = 0;
                    *world.speed = 0;
                    *world.drawing = true;
                    self.spawn_short(data, IVec3::ZERO, ActorKind::Sky, 0x3b);
                } else {
                    actor.ticks += 1;
                }
                // The fade alpha is the byte `-2 * ticks - 1`.
                *world.fade = Some((actor.ticks.wrapping_mul(-2) - 1) as u8);
                if 0x7d < actor.ticks {
                    *removed = true;
                    *world.speed = 0x4000;
                }
            }
            ActorKind::End => {
                if actor.frame == 1 {
                    actor.frame = 0;
                    actor.ticks = 0;
                    *world.speed = 0;
                    world.sounds.push(SoundCue::MusicVolumeTransition {
                        ticks: 0xf0,
                        volume: 0,
                    });
                    world.sounds.push(SoundCue::EffectsVolumeTransition {
                        ticks: 0xf0,
                        volume: 0,
                    });
                } else {
                    actor.ticks += 1;
                }
                *world.fade = Some((actor.ticks << 1) as u8);
                if 0x7f < actor.ticks {
                    *removed = true;
                    *world.speed = 0x4000;
                    *world.drawing = false;
                    *world.quit = true;
                }
            }
            ActorKind::Stop => {
                if actor.frame == 1 {
                    actor.frame = 0;
                    actor.ticks = 0;
                    actor.work = [0, world.clock, 0, 0];
                } else {
                    actor.ticks += 1;
                }
                if actor.work[0] == 0 {
                    *world.speed = 0;
                }
                if actor.work[0] == 1 {
                    *world.speed = world.speed.wrapping_add(actor.params[1]);
                    actor.work[2] += 1;
                }
                // The ride waits on whole seconds of the wall clock; the
                // fixed clock counts 60 ticks per second.
                if actor.params[0] / 60 < (world.clock - actor.work[1]) / 60 {
                    actor.work[0] = 1;
                }
                if actor.params[2] < actor.work[2] {
                    *removed = true;
                }
            }
            ActorKind::Speed => {
                if actor.frame == 1 {
                    actor.frame = 0;
                    actor.ticks = 0;
                } else {
                    actor.ticks += 1;
                }
                if actor.params[2] < *world.speed {
                    *world.speed = world.speed.wrapping_sub(actor.params[0]);
                }
                if *world.speed < 0 {
                    *world.speed = 0;
                    self.spawn_short(data, IVec3::ZERO, ActorKind::End, 0x1d);
                }
                if actor.params[1] < actor.ticks {
                    *removed = true;
                }
            }
        }
    }

    /// Runs the falling rock behavior.
    fn falling_rock(&mut self, actor: &mut Actor, world: &mut ActorWorld, removed: &mut bool) {
        if actor.frame == 1 {
            actor.hit = false;
            actor.alive = 100;
            actor.frame = 0;
            actor.ticks = 0;
            actor.work[0] = world.rng.next() % 0x3c - 0x1e;
            actor.work[1] = -(world.rng.next() % 200);
            actor.work[2] = world.rng.next() % 0x3c - 0x1e;
        } else {
            actor.ticks += 1;
        }
        actor.work[1] += 1;
        drift(actor, [10, 400, 200]);
        count_down(actor, removed);
    }

    /// Applies a hit: the hit points drop by the beam power and a spark
    /// appears, or the kill effect runs below zero hit points.
    fn apply_hit(&mut self, actor: &mut Actor, world: &mut ActorWorld) {
        let damage = match (world.power >> 5) as i8 {
            0 => 1,
            damage => i32::from(damage),
        };
        actor.params[HIT_POINTS] = actor.params[HIT_POINTS].wrapping_sub(damage);
        if actor.params[HIT_POINTS] < 0 {
            self.kill(actor, world);
        } else {
            self.spawn_short(world.data, actor.position, ActorKind::Spark, 0x3f);
        }
    }

    /// Runs the kill effect of an actor.
    fn kill(&mut self, actor: &mut Actor, world: &mut ActorWorld) {
        let effect = actor.params[KILL_EFFECT];
        if !(1..=5).contains(&effect) {
            return;
        }
        *world.score = world.score.wrapping_add(actor.params[SCORE]);
        if effect == 3 {
            actor.rotation[0] = actor.rotation[0].wrapping_add(actor.params[KILL_SPIN] as i16);
            return;
        }
        world.effect(actor.params[KILL_SOUND]);
        actor.alive = 0;
        let (count, kind, first_model) = match effect {
            1 => (3, ActorKind::Spark, 0x3f),
            2 => (3, ActorKind::Shard, 0x3c),
            5 => (100, ActorKind::Shard, 0x3f),
            _ => (0, ActorKind::Spark, 0),
        };
        for _ in 0..count {
            let model = world.rng.next() % 3 + first_model;
            self.spawn_short(world.data, actor.position, kind, model);
        }
        *world.popup = Popup {
            model: actor.model,
            points: i32::from(actor.params[SCORE] as i16),
            timer: 100,
            visible: true,
            rotation: [0; 3],
        };
    }
}

/// Loads the path of the spawn record.
fn load_path(actor: &mut Actor, data: &CoasterData) {
    actor.path = usize::try_from(actor.path_id)
        .ok()
        .and_then(|path| data.paths.get(path))
        .cloned()
        .unwrap_or_default();
}

/// Loads the length of rail 0 as the gun path; the gun reads only its length.
fn load_rail_path(actor: &mut Actor, data: &CoasterData) {
    actor.path = data.rails[0].clone();
}

/// Returns `(point count - back) << 16`, the path position where the path ends.
fn path_end(actor: &Actor, back: i32) -> i32 {
    (actor.path.len() as i32 - back).wrapping_mul(0x10000)
}

/// Advances the path position: a looped path wraps, a path past its end or
/// a step past `p2` ends the actor.
fn advance_path(actor: &mut Actor, step: i32) {
    actor.work[PATH_POSITION] = actor.work[PATH_POSITION].wrapping_add(actor.path_speed);
    if actor.params[PATH_LOOP] == 1 && actor.work[PATH_END] != 0 {
        actor.work[PATH_POSITION] %= actor.work[PATH_END];
    }
    if actor.work[PATH_END] < actor.work[PATH_POSITION] || actor.params[END_STEP] < step {
        actor.alive = 0;
    }
}

/// Returns the point of a 16.16 path position; path points read `(x, -y, -z)`.
fn path_point(path: &[[i16; 3]], position: i32) -> IVec3 {
    let index = (position >> 16).max(0) as usize;
    let fraction = position & 0xffff;
    let point = |index: usize| {
        let [x, y, z] = path.get(index).or(path.last()).copied().unwrap_or([0; 3]);
        IVec3::new(i32::from(x), i32::from(y), i32::from(z))
    };
    let start = point(index);
    let end = point(index + 1);
    let delta = ((end - start) * fraction).map(|value| value >> 16);
    IVec3::new(start.x + delta.x, -delta.y - start.y, -delta.z - start.z)
}

/// Moves an actor by its velocity in the first three work values and turns it.
fn drift(actor: &mut Actor, spin: [i16; 3]) {
    actor.position += IVec3::new(actor.work[0], actor.work[1], actor.work[2]);
    for (angle, speed) in actor.rotation.iter_mut().zip(spin) {
        *angle = angle.wrapping_add(speed);
    }
}

/// Counts down the remaining ticks and ends the actor at zero.
fn count_down(actor: &mut Actor, removed: &mut bool) {
    actor.alive -= 1;
    if actor.alive == 0 {
        *removed = true;
    }
}

/// Returns the face centers of a model's bounding box.
fn hit_points(data: &CoasterData, model: i32) -> [IVec3; 6] {
    let Some(model) = usize::try_from(model)
        .ok()
        .and_then(|model| data.models.get(model))
    else {
        return [IVec3::ZERO; 6];
    };
    let max = IVec3::from(model.max.map(i32::from));
    let min = IVec3::from(model.min.map(i32::from));
    let center = (max + min).map(|value| i32::from((value >> 1) as i16));
    [
        IVec3::new(center.x, center.y, min.z),
        IVec3::new(center.x, center.y, max.z),
        IVec3::new(center.x, min.y, center.z),
        IVec3::new(center.x, max.y, center.z),
        IVec3::new(min.x, center.y, center.z),
        IVec3::new(max.x, center.y, center.z),
    ]
}

/// Returns a model-space point of an actor in view axes.
fn actor_view_point(view: &View, actor: &Actor, point: Vec3) -> Vec3 {
    let world = actor.position.as_vec3() + model_rotation(actor) * point;
    view.to_view(world)
}

/// Returns the rotation of an actor model; zero angles give the identity.
fn model_rotation(actor: &Actor) -> Mat3 {
    rotation(actor.rotation.map(i32::from))
}

/// Projects a view point like the ride's hit test: a zero depth becomes
/// `0.1`, and the pixel values wrap to 16 bits.
fn screen_point(view: Vec3) -> (i32, i32) {
    let depth = if view.z == 0.0 { 0.1 } else { view.z };
    let screen = View::screen(Vec3::new(view.x, view.y, depth));
    (
        i32::from(screen.x as i32 as i16),
        i32::from(screen.y as i32 as i16),
    )
}

/// Runs the hit test of an actor.
///
/// The actor origin must lie within `|x| < 0.625 z` in view axes; then the
/// hit flag clears, and it sets when a shot fired this tick and the cursor
/// lies inside the screen rectangle of the bounding box face centers.
fn hit_test(world: &ActorWorld, actor: &mut Actor) {
    let origin = world.view.to_view(actor.position.as_vec3());
    let [x, _, z] = [
        origin.x as i32 >> 2,
        origin.y as i32 >> 2,
        origin.z as i32 >> 2,
    ];
    // Planes through the camera and the points (±40, ±30, 64).
    let left = (-2400i32)
        .wrapping_mul(z)
        .wrapping_sub(3840i32.wrapping_mul(x));
    let right = 2400i32
        .wrapping_mul(z)
        .wrapping_sub(3840i32.wrapping_mul(x));
    if !(left < 0 && right > 0) {
        return;
    }
    actor.hit = false;
    let points = actor
        .hit_points
        .map(|point| screen_point(actor_view_point(world.view, actor, point.as_vec3())));
    let min_x = points.iter().map(|point| point.0).min().unwrap_or(0);
    let max_x = points.iter().map(|point| point.0).max().unwrap_or(0);
    let min_y = points.iter().map(|point| point.1).min().unwrap_or(0);
    let max_y = points.iter().map(|point| point.1).max().unwrap_or(0);
    let cursor_x = world.cursor.0 * 2;
    let cursor_y = world.cursor.1 * 2;
    if cursor_x < max_x && min_x < cursor_x && cursor_y < max_y && min_y < cursor_y && world.fired {
        actor.hit = true;
    }
}

/// Returns the muzzle points of the gun: vertex 1 of the first two
/// triangles of model 79 under the gun transform, in 640 by 480 pixels.
fn muzzles(data: &CoasterData, view: &View, gun: &Actor) -> [(i32, i32); 2] {
    let Some(model) = data.models.get(MUZZLE_MODEL) else {
        return [(0, 0); 2];
    };
    let muzzle = |offset: usize| {
        data.triangles
            .get(model.first_triangle + offset)
            .map(|triangle| {
                let vertex = IVec3::from(triangle.vertices[1].map(i32::from));
                screen_point(actor_view_point(view, gun, vertex.as_vec3()))
            })
            .unwrap_or((0, 0))
    };
    [muzzle(0), muzzle(1)]
}
