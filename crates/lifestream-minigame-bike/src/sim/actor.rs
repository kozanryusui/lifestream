//! Defines the actors, their road coordinates and their presentation state.
//!
//! [`Actors`] holds Cloud, the truck, three enemies and the boss bike. Each
//! role pairs the common [`Actor`] state with its own brain in a [`Driver`].
//! Actor positions use road coordinates in 1/256 world units: `x` is the
//! lateral offset from the road center and `z` is the distance from the
//! course reference point in 1/65536 slices (`z >> 8` adds to a road
//! distance in 1/256 slices). Each frame the simulation converts them into a
//! world [`Placement`] for collisions and presentation.
//!
//! | Slot | Role | Rider instance | Vehicle instance |
//! | --- | --- | --- | --- |
//! | 0 | Cloud | 0 (`cloud_sk`) | 1 (`c_bike_sk`) |
//! | 1 | Truck | 17 (`red_sk`, story only) | 2 story, 3 G-Bike (`mizet_sk`) |
//! | 2..=4 | Enemies | `slot + 3` (`rid_1_sk`) | by enemy type |
//! | 5 | Boss bike | none | 4 (`bos_sk`) |

use super::{math::Placement, path::PathFollow, road::Road, sound::Sounds};
use lifestream_fixed::{Angle, Trig};

use bevy::math::IVec3;
use lifestream_formats::minigame::bike::BikeMode;
use lifestream_types::SoundChannel;
use rand::{Rng, RngExt};

/// Number of actor slots.
pub(crate) const SLOT_COUNT: usize = 6;
/// Number of enemy slots.
pub(crate) const ENEMY_COUNT: usize = 3;

/// Model id of the bike headlight node.
const HEADLIGHT: u8 = 0x9b;
/// Model id of the truck light node.
const TRUCK_LIGHT: u8 = 0x99;
/// Model id of the truck shadow node.
const TRUCK_SHADOW: u8 = 0x9a;
/// Model id of an invisible node.
const EMPTY_NODE: u8 = 0x61;
/// Road distance ahead of an actor that sets its curve lean, in 1/256 slices.
const LEAN_LOOKAHEAD: i32 = 4000;

/// Rider clips indexed by slot and animation request, as clip indices of the
/// rider skeleton. Index 0 is the looping base clip.
const RIDER_CLIPS: [[usize; 7]; SLOT_COUNT] = [
    [0, 4, 2, 3, 0, 0, 5],
    [0, 1, 0, 0, 0, 0, 0],
    [0, 5, 1, 2, 3, 4, 0],
    [0, 5, 1, 2, 3, 4, 0],
    [0, 5, 1, 2, 3, 4, 0],
    [0, 0, 0, 0, 0, 0, 0],
];

/// Vehicle clips indexed by slot and animation request, as clip indices of
/// the vehicle skeleton. Index 0 is the looping base clip.
const VEHICLE_CLIPS: [[usize; 7]; SLOT_COUNT] = [
    [1, 2, 0, 0, 0, 0, 0],
    [1, 2, 3, 1, 0, 0, 0],
    [0, 1, 2, 3, 4, 0, 0],
    [0, 1, 2, 3, 4, 0, 0],
    [0, 1, 2, 3, 4, 0, 0],
    [0, 0, 0, 0, 0, 0, 0],
];

/// Names an actor slot.
///
/// The slot order sets the collision pair order and the presentation order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Slot {
    /// Slot 0: Cloud.
    Cloud,
    /// Slot 1: the truck.
    Truck,
    /// Slots 2..=4: an enemy by enemy index `0..ENEMY_COUNT`.
    Enemy(usize),
    /// Slot 5: the boss bike.
    Boss,
}

impl Slot {
    /// Lists the slots in slot order.
    pub(crate) const ALL: [Slot; SLOT_COUNT] = [
        Slot::Cloud,
        Slot::Truck,
        Slot::Enemy(0),
        Slot::Enemy(1),
        Slot::Enemy(2),
        Slot::Boss,
    ];
}

/// Names the state of an actor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActorState {
    /// State 0: normal driving.
    Active,
    /// State 1: staggers after a hit.
    Hit {
        /// Hit animation frames left; the countdown ends after `-1` is drawn.
        frames: i32,
    },
    /// State 2: an enemy crashes and drops behind.
    Crash {
        /// Crash frames left; the enemy is removed after `0` is counted down.
        frames: i32,
        /// Crash animation, `0..=2`.
        anim: usize,
        /// Fall-behind speed of the crash.
        fall: i32,
    },
    /// State 6: drives under course script control.
    Scripted,
}

/// Holds a collision sphere on the forward axis of an actor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sphere {
    /// Offset along the local Z axis in world units.
    pub offset: i32,
    /// Radius in world units.
    pub radius: i32,
}

/// Holds the road coordinates and motion of an actor.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    /// Lateral offset in 1/256 world units.
    pub x: i32,
    /// Distance from the course reference point in 1/65536 slices.
    pub z: i32,
    /// Lateral velocity in 1/256 world units per frame.
    pub vx: i32,
    /// Distance velocity in 1/65536 slices per frame.
    pub vz: i32,
    /// Lowest distance that the actor drives toward.
    pub z_min: i32,
    /// Highest distance of the actor.
    pub z_max: i32,
    /// Collision spheres.
    pub spheres: [Sphere; 2],
    /// Radius added to both spheres while Cloud leans, in world units.
    pub lean_radius: i32,
    /// Path that drives the actor; `None` uses the actor's own motion.
    pub path: Option<PathFollow>,
}

impl Body {
    /// Builds a body at rest without a path.
    ///
    /// Each sphere is an `(offset, radius)` pair in world units.
    fn new(x: i32, z: i32, z_min: i32, z_max: i32, spheres: [(i32, i32); 2]) -> Self {
        Self {
            x,
            z,
            vx: 0,
            vz: 0,
            z_min,
            z_max,
            spheres: spheres.map(|(offset, radius)| Sphere { offset, radius }),
            lean_radius: 0,
            path: None,
        }
    }

    /// Applies the velocity damping and moves the actor.
    ///
    /// Velocities keep 8/10 per frame.
    pub(crate) fn damp_and_move(&mut self) {
        self.vx = (self.vx << 3) / 10;
        self.vz = (self.vz << 3) / 10;
        self.x += self.vx;
        self.z += self.vz;
    }

    /// Accelerates the actor toward a road-relative angle.
    ///
    /// Angle `0` points right, `0x400` forward. The distance axis receives
    /// twice the lateral scale.
    pub(crate) fn push(&mut self, angle: i32, speed: i32) {
        self.vx += Trig::F64Round.cos(Angle(angle)).mul(speed);
        self.vz += (Trig::F64Round.sin(Angle(angle)).0 * speed) >> 11;
    }

    /// Returns the heading back into the distance range, or `None` inside it.
    pub(crate) fn range_heading(&self) -> Option<i32> {
        if self.z > self.z_max {
            Some(0xc00)
        } else if self.z < self.z_min {
            Some(0x400)
        } else {
            None
        }
    }

    /// Returns the road distance of the actor in 1/256 slices.
    pub(crate) fn distance(&self, course: i32) -> i32 {
        course + (self.z >> 8)
    }

    /// Returns the angle from this actor to another in road coordinates.
    pub(crate) fn angle_to(&self, other: &Body) -> i32 {
        Angle::atan2(other.z - self.z, other.x - self.x).0
    }

    /// Returns the road placement of the actor and the road yaw change ahead of it.
    ///
    /// The yaw change is the unwrapped difference between the road yaw
    /// [`LEAN_LOOKAHEAD`] ahead and the road yaw at the actor.
    pub(crate) fn road_turn(&self, road: &Road, course: i32) -> (Placement, i32) {
        let distance = self.distance(course);
        let placement = road.placement(distance, self.x >> 8);
        let ahead = road.placement(distance + LEAN_LOOKAHEAD, self.x >> 8);
        let turn = ahead.angles.yaw - placement.angles.yaw;
        (placement, turn)
    }
}

/// Selects the animation of a model for the current frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AnimRequest {
    /// Plays the base clip and advances its frame by one per frame.
    Loop {
        /// Base clip index.
        clip: usize,
    },
    /// Shows a frame of a clip.
    Frame {
        /// Clip index.
        clip: usize,
        /// Frame index; presentation clamps it to the clip.
        frame: i32,
    },
}

/// Holds the animated model of an actor.
#[derive(Debug, Clone)]
pub(crate) struct ModelAnim {
    /// Skeleton instance index in the animated model table.
    pub instance: usize,
    /// Animation of the current frame.
    pub request: AnimRequest,
    /// Whether the model flashes for this frame after a hit.
    pub flash: bool,
    /// Clip indices by animation request index; index 0 is the base clip.
    clips: [usize; 7],
}

impl ModelAnim {
    /// Starts a model on its base clip.
    fn new(instance: usize, clips: [usize; 7]) -> Self {
        Self {
            instance,
            request: AnimRequest::Loop { clip: clips[0] },
            flash: false,
            clips,
        }
    }

    /// Requests a frame of a clip by request index `0..=6`.
    fn show(&mut self, index: usize, frame: i32) {
        self.request = AnimRequest::Frame {
            clip: self.clips[index.min(6)],
            frame,
        };
    }

    /// Returns to the looping base clip and clears the flash.
    fn reset(&mut self) {
        self.request = AnimRequest::Loop {
            clip: self.clips[0],
        };
        self.flash = false;
    }
}

/// Returns the clip row of a slot; a slot past the table uses clip 0 for every request.
fn clips(table: &[[usize; 7]; SLOT_COUNT], slot: usize) -> [usize; 7] {
    table.get(slot).copied().unwrap_or_default()
}

/// Holds a rigid model attached to an actor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Attachment {
    /// Model id in the RSD name table.
    pub model: u8,
    /// Offset in the actor's local axes, in world units.
    pub offset: IVec3,
}

/// Holds the presentation state of an actor.
#[derive(Debug, Clone)]
pub(crate) struct Look {
    /// World placement including lean.
    pub placement: Placement,
    /// Rider model.
    pub rider: Option<ModelAnim>,
    /// Vehicle model.
    pub vehicle: Option<ModelAnim>,
    /// Attached rigid models in node order; node 0 is the actor root.
    pub nodes: Vec<Attachment>,
    /// Number of leading nodes that are not drawn plus one; nodes
    /// `1..visible_nodes` are drawn.
    pub visible_nodes: usize,
    /// Rigid model that flickers on a node for this frame, such as sparks.
    pub effects: Vec<Attachment>,
}

impl Look {
    /// Builds the look of the actor in a slot with its models and nodes.
    ///
    /// `nodes` lists `(model id, offset)` pairs; nodes `1..visible_nodes` are drawn.
    fn new(
        slot: usize,
        rider: Option<usize>,
        vehicle: Option<usize>,
        nodes: &[(u8, IVec3)],
        visible_nodes: usize,
    ) -> Self {
        Self {
            placement: Placement::default(),
            rider: rider.map(|instance| ModelAnim::new(instance, clips(&RIDER_CLIPS, slot))),
            vehicle: vehicle.map(|instance| ModelAnim::new(instance, clips(&VEHICLE_CLIPS, slot))),
            nodes: nodes
                .iter()
                .map(|(model, offset)| Attachment {
                    model: *model,
                    offset: *offset,
                })
                .collect(),
            visible_nodes,
            effects: Vec::new(),
        }
    }

    /// Requests a frame of a rider animation by request index.
    pub(crate) fn rider_frame(&mut self, index: usize, frame: i32) {
        if let Some(rider) = &mut self.rider {
            rider.show(index, frame);
        }
    }

    /// Requests a frame of a vehicle animation by request index.
    pub(crate) fn vehicle_frame(&mut self, index: usize, frame: i32) {
        if let Some(vehicle) = &mut self.vehicle {
            vehicle.show(index, frame);
        }
    }

    /// Resets both models to their looping base clips and clears flashes and effects.
    pub(crate) fn reset_frame(&mut self) {
        for model in [&mut self.rider, &mut self.vehicle].into_iter().flatten() {
            model.reset();
        }
        self.effects.clear();
    }

    /// Returns the offset of a node, or zero for a missing node.
    pub(crate) fn node_offset(&self, node: usize) -> IVec3 {
        self.nodes.get(node).map_or(IVec3::ZERO, |node| node.offset)
    }
}

/// Holds the exhaust flame of a vehicle.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Exhaust {
    /// Flame frames left.
    frames: i32,
}

impl Exhaust {
    /// Starts a flame with a chance of 1 in 30 per frame.
    ///
    /// A flame that starts while none burns plays sound `0x12d` on channel 2.
    pub(crate) fn ignite(&mut self, sounds: &mut Sounds, rng: &mut impl Rng) {
        if rng.random_range(0..30) == 0 {
            if self.frames == 0 {
                sounds.play(0x12d, SoundChannel::Channel2, 0);
            }
            self.frames = 3;
        }
    }

    /// Adds the flame model of this frame at a node.
    ///
    /// The model ids count down from `first_model` over the three frames.
    pub(crate) fn show(&mut self, look: &mut Look, first_model: u8, node: usize) {
        if self.frames != 0 {
            self.frames -= 1;
            look.effects.push(Attachment {
                model: first_model.wrapping_sub(self.frames as u8),
                offset: look.node_offset(node),
            });
        }
    }
}

/// Holds Cloud's steering, swing and stop state.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlayerBrain {
    /// Swing frames left; positive swings start with the Switch button,
    /// negative swings with the Ok button.
    pub swing: i32,
    /// Steering lean from the D-pad, `-0x4400..=0x4400`.
    pub steer: i32,
    /// Displayed roll lean, limited by the distance to the road edge.
    pub roll: i32,
    /// Stop animation frames left after the course end; holds at `1`.
    pub stop: i32,
    /// Backfire flame.
    pub backfire: Exhaust,
    /// Whether sparks show in this frame.
    pub sparks: bool,
    /// Spark model cycle position.
    pub spark_frame: i32,
    /// Previous path X while following a path, in world units.
    pub path_x: i32,
}

/// Holds the truck's wander and hit state.
#[derive(Debug, Clone, Default)]
pub(crate) struct TruckBrain {
    /// Frames left in the current wander move.
    pub wander: i32,
    /// Angle of the current wander move.
    pub heading: i32,
    /// Stop animation frames left after the course end; holds at `2`.
    pub stop: i32,
    /// Chance per frame in 1/4096 units to start a wander move.
    pub wander_chance: i32,
    /// Acceleration per frame while moving.
    pub accel: i32,
}

/// Names an enemy bike type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnemyType {
    /// Type 0: 5 HP; drives to the truck at speed 1000 and flees from Cloud's swing.
    Light,
    /// Type 1: 60 HP; drives to the truck at speed 800.
    Heavy,
    /// Type 2: 30 HP; drives to the truck at speed 800 and sometimes turns to Cloud.
    Raider,
}

/// Holds an enemy's AI, damage and crash state.
#[derive(Debug, Clone)]
pub(crate) struct EnemyBrain {
    /// Bike type.
    pub kind: EnemyType,
    /// Hit points; a hit below `1` destroys the enemy.
    pub hp: i32,
    /// Whether the enemy retreats after the course end.
    pub retreat: bool,
    /// Frames left in which a raider drives toward Cloud.
    pub harass: i32,
    /// Driving angle.
    pub heading: i32,
}

/// Holds the boss bike's wander state.
#[derive(Debug, Clone, Default)]
pub(crate) struct BossBrain {
    /// Frames left in the current wander move.
    pub wander: i32,
    /// Angle of the current wander move.
    pub heading: i32,
    /// Exhaust flame.
    pub fire: Exhaust,
    /// Animation counter after the course end in 1/4 frames.
    pub anim: i32,
}

/// Holds the state that every actor has.
#[derive(Debug, Clone)]
pub(crate) struct Actor {
    /// Identifies the actor for presentation; the simulation assigns a new
    /// serial to every actor it adds.
    pub serial: u32,
    /// Behavior state.
    pub state: ActorState,
    /// Road coordinates and motion.
    pub body: Body,
    /// Presentation state.
    pub look: Look,
}

impl Actor {
    /// Returns the world position of a collision sphere center.
    pub(crate) fn sphere_center(&self, index: usize) -> IVec3 {
        let offset = self
            .body
            .spheres
            .get(index)
            .map_or(0, |sphere| sphere.offset);
        self.look
            .placement
            .offset(IVec3::new(0, 0, offset))
            .position
    }
}

/// Holds an actor with the brain of its role.
#[derive(Debug, Clone)]
pub(crate) struct Driver<B> {
    /// Common actor state.
    pub actor: Actor,
    /// Role state.
    pub brain: B,
}

impl Driver<PlayerBrain> {
    /// Builds Cloud.
    fn cloud(serial: u32) -> Self {
        Self {
            actor: Actor {
                serial,
                state: ActorState::Active,
                body: Body::new(0, 0x3e800, 0x1f400, 0xdac00, [(0x14, 0x24), (100, 0x24)]),
                look: Look::new(
                    0,
                    Some(0),
                    Some(1),
                    &[
                        (EMPTY_NODE, IVec3::ZERO),
                        (HEADLIGHT, IVec3::new(0, -10, 0x55)),
                        (0x95, IVec3::new(-80, 0, -40)),
                        (EMPTY_NODE, IVec3::ZERO),
                    ],
                    2,
                ),
            },
            brain: PlayerBrain::default(),
        }
    }
}

impl Driver<TruckBrain> {
    /// Builds the truck of a course.
    fn truck(serial: u32, mode: &BikeMode) -> Self {
        let (rider, vehicle) = match mode {
            BikeMode::Story => (Some(17), 2),
            BikeMode::GBike => (None, 3),
        };
        let nodes = [
            (EMPTY_NODE, IVec3::ZERO),
            (TRUCK_LIGHT, IVec3::ZERO),
            (TRUCK_SHADOW, IVec3::new(0, 3, -6)),
        ];
        Self {
            actor: Actor {
                serial,
                state: ActorState::Active,
                body: Body::new(0, 640_000, 0x5dc00, 640_000, [(-30, 0x4b), (100, 0x4b)]),
                look: Look::new(1, rider, Some(vehicle), &nodes, nodes.len()),
            },
            brain: TruckBrain {
                wander_chance: 0x800,
                accel: 500,
                ..TruckBrain::default()
            },
        }
    }
}

impl Driver<EnemyBrain> {
    /// Builds an enemy of a type in an enemy slot `0..ENEMY_COUNT`.
    pub(crate) fn enemy(serial: u32, index: usize, kind: EnemyType) -> Self {
        let slot = index + 2;
        let (vehicle, hp) = match kind {
            EnemyType::Light => (slot + 6, 5),
            EnemyType::Heavy => (slot + 9, 0x3c),
            EnemyType::Raider => (slot + 12, 0x1e),
        };
        let x = match index {
            0 => -0xc800,
            1 => 0,
            _ => 0xc800,
        };
        Self {
            actor: Actor {
                serial,
                state: ActorState::Active,
                body: Body::new(x, -0xbb800, 0x1f400, 0xbb800, [(0x14, 0x24), (100, 0x24)]),
                look: Look::new(
                    slot,
                    Some(slot + 3),
                    Some(vehicle),
                    &[
                        (EMPTY_NODE, IVec3::ZERO),
                        (HEADLIGHT, IVec3::new(0, 0, 0x78)),
                        (0x94, IVec3::ZERO),
                    ],
                    2,
                ),
            },
            brain: EnemyBrain {
                kind,
                hp,
                retreat: false,
                harass: 0,
                heading: 0,
            },
        }
    }
}

impl Driver<BossBrain> {
    /// Builds the boss bike.
    pub(crate) fn boss(serial: u32) -> Self {
        Self {
            actor: Actor {
                serial,
                state: ActorState::Active,
                body: Body::new(
                    0x3e800,
                    -7000,
                    0x1f400,
                    0x5dc00,
                    [(-80, 0x84), (0x4b, 0xf0)],
                ),
                look: Look::new(
                    5,
                    None,
                    Some(4),
                    &[(EMPTY_NODE, IVec3::ZERO), (EMPTY_NODE, IVec3::ZERO)],
                    1,
                ),
            },
            brain: BossBrain::default(),
        }
    }
}

/// Holds the actors of a run by role.
pub(crate) struct Actors {
    /// Cloud; present for the whole run.
    pub cloud: Driver<PlayerBrain>,
    /// The truck; present for the whole run.
    pub truck: Driver<TruckBrain>,
    /// Enemies by enemy slot.
    pub enemies: [Option<Driver<EnemyBrain>>; ENEMY_COUNT],
    /// The boss bike after it enters.
    pub boss: Option<Driver<BossBrain>>,
}

impl Actors {
    /// Starts a run with Cloud as serial 0 and the truck of a course as serial 1.
    pub(crate) fn new(mode: &BikeMode) -> Self {
        Self {
            cloud: Driver::cloud(0),
            truck: Driver::truck(1, mode),
            enemies: Default::default(),
            boss: None,
        }
    }

    /// Returns the actor in a slot, or `None` for an empty slot.
    pub(crate) fn get(&self, slot: &Slot) -> Option<&Actor> {
        match slot {
            Slot::Cloud => Some(&self.cloud.actor),
            Slot::Truck => Some(&self.truck.actor),
            Slot::Enemy(index) => self.enemies.get(*index)?.as_ref().map(|enemy| &enemy.actor),
            Slot::Boss => self.boss.as_ref().map(|boss| &boss.actor),
        }
    }

    /// Returns the mutable actor in a slot, or `None` for an empty slot.
    pub(crate) fn get_mut(&mut self, slot: &Slot) -> Option<&mut Actor> {
        match slot {
            Slot::Cloud => Some(&mut self.cloud.actor),
            Slot::Truck => Some(&mut self.truck.actor),
            Slot::Enemy(index) => self
                .enemies
                .get_mut(*index)?
                .as_mut()
                .map(|enemy| &mut enemy.actor),
            Slot::Boss => self.boss.as_mut().map(|boss| &mut boss.actor),
        }
    }

    /// Returns the present actors in slot order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Slot, &Actor)> {
        Slot::ALL
            .into_iter()
            .filter_map(move |slot| Some((slot.clone(), self.get(&slot)?)))
    }
}
