//! Detects actor collisions and applies push-back, damage and score.
//!
//! Each actor has two spheres on its forward axis. Lean adds Cloud's lean
//! radius to both spheres. The first overlapping sphere pair of two actors
//! sets the push direction. The push angle is road-relative: it uses the road
//! yaw at the second actor and points from the second actor to the first.

use super::{
    actor::{ActorState, Actors, Slot},
    camera::CameraMode,
    enemy::{self, HitOutcome},
    road::Road,
    BikeSim,
};
use lifestream_fixed::{vector, Angle, Trig};

use lifestream_types::SoundChannel;
use rand::{Rng, RngExt};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64Round;

/// Push speed of a collision.
const PUSH: i32 = 5000;
/// Damage to Cloud's HP ratio when he collides with an enemy or the boss.
const CLOUD_DAMAGE: u16 = 0x40;
/// Damage to the HP ratio of a truck passenger when an enemy hits the truck.
const TRUCK_DAMAGE: u16 = 400;
/// Score lost when an enemy hits the truck.
const TRUCK_PENALTY: i32 = 50;
/// Score gained when an enemy crashes.
const CRASH_SCORE: i32 = 500;

/// Describes a collision of two actors.
pub(crate) struct Contact {
    /// Actor with the lower slot.
    first: Slot,
    /// Actor with the higher slot.
    second: Slot,
    /// Road-relative push angle from the second actor to the first.
    angle: i32,
}

/// Returns the colliding actor pairs and their push angles.
///
/// Sphere centers use the poses of this frame.
pub(crate) fn detect(actors: &Actors, road: &Road, reference: i32) -> Vec<Contact> {
    let present: Vec<_> = actors.iter().collect();
    let mut contacts = Vec::new();
    for (index, (first, a)) in present.iter().enumerate() {
        for (second, b) in present.iter().skip(index + 1) {
            let yaw = road
                .placement(b.body.distance(reference), b.body.x >> 8)
                .angles
                .yaw;
            let lean = a.body.lean_radius + b.body.lean_radius;
            let combos = [(0, 0), (1, 0), (0, 1), (1, 1)];
            let hit = combos.iter().find_map(|(sa, sb)| {
                let ca = a.sphere_center(*sa);
                let cb = b.sphere_center(*sb);
                let reach = a.body.spheres[*sa].radius + b.body.spheres[*sb].radius + lean;
                let delta = cb - ca;
                (vector::length(delta) < reach)
                    .then(|| Angle::atan2(delta.z, delta.x).0 - 0x800 + yaw)
            });
            if let Some(angle) = hit {
                contacts.push(Contact {
                    first: first.clone(),
                    second: second.clone(),
                    angle,
                });
            }
        }
    }
    contacts
}

impl BikeSim {
    /// Pushes two colliding actors apart and applies the collision effects.
    pub(super) fn resolve(&mut self, contact: &Contact, rng: &mut impl Rng) {
        let Contact {
            first,
            second,
            angle,
        } = contact;
        let first_enemy = matches!(first, Slot::Enemy(_));
        if matches!(first, Slot::Cloud | Slot::Truck) && *second != Slot::Truck {
            self.sounds.play(0x91, SoundChannel::Channel2, 5);
            self.sounds.volume(SoundChannel::Channel2, 0x6f);
            self.sounds.tempo(SoundChannel::Channel2, 0);
        }
        let angle = Angle(*angle).masked().0;
        let along_z = (TRIG.sin(Angle(angle)).0 * PUSH) >> 11;
        let along_x = TRIG.cos(Angle(angle)).mul(PUSH);
        // An enemy that hits the boss bike bounces off at twice the speed; the boss keeps still.
        let enemy_on_boss = first_enemy && *second == Slot::Boss;
        if let Some(actor) = self.actors.get_mut(first) {
            let body = &mut actor.body;
            (body.vx, body.vz) = if enemy_on_boss {
                (along_x << 1, along_z << 1)
            } else if *first == Slot::Cloud {
                (
                    (TRIG.cos(Angle(angle)).0 * PUSH) >> 13,
                    TRIG.sin(Angle(angle)).mul(PUSH),
                )
            } else {
                (along_x, along_z)
            };
        }
        if let Some(actor) = self.actors.get_mut(second) {
            let body = &mut actor.body;
            (body.vx, body.vz) = if enemy_on_boss {
                (0, 0)
            } else {
                (-along_x, -along_z)
            };
        }
        let crashing = |slot: &Slot| {
            self.actors
                .get(slot)
                .is_some_and(|actor| matches!(actor.state, ActorState::Crash { .. }))
        };
        let first_crashing = crashing(first);
        let second_crashing = crashing(second);
        if first_enemy && matches!(second, Slot::Enemy(_) | Slot::Boss) {
            if second_crashing && !first_crashing {
                self.hit(first, 0xf, rng);
            }
            if first_crashing && !second_crashing {
                self.hit(second, 0xf, rng);
            }
        }
        if *first == Slot::Truck {
            self.truck_hit(angle);
        }
        if *first == Slot::Cloud && *second != Slot::Truck {
            self.party.damage(0, CLOUD_DAMAGE);
            if !second_crashing {
                self.hit(second, 1, rng);
            }
        }
        if *second == Slot::Boss {
            self.hit(first, 0x14, rng);
        }
    }

    /// Applies an enemy hit to the truck: score loss and passenger damage.
    ///
    /// The road-relative push angle selects the passenger on the hit side.
    fn truck_hit(&mut self, angle: i32) {
        if self.score > 0 {
            self.score -= TRUCK_PENALTY;
        }
        let member = match Angle(angle + 0x800).masked().0 {
            0..0x400 => 2,
            0x400..0x800 => 3,
            0x800..0xc00 => 1,
            _ => 4,
        };
        self.party.damage(member, TRUCK_DAMAGE);
        if let Some(vehicle) = &mut self.actors.truck.actor.look.vehicle {
            vehicle.flash = true;
        }
    }

    /// Applies a hit to the actor in a slot.
    ///
    /// The truck shows its hit animation. An enemy staggers or crashes; a
    /// crash adds [`CRASH_SCORE`] points and can start a camera shot. Cloud
    /// and the boss bike ignore hits.
    pub(super) fn hit(&mut self, slot: &Slot, damage: i32, rng: &mut impl Rng) {
        match slot {
            Slot::Truck => {
                self.actors.truck.actor.state = ActorState::Hit { frames: 0x12 };
            }
            Slot::Enemy(index) => {
                let Some(Some(enemy)) = self.actors.enemies.get_mut(*index) else {
                    return;
                };
                if enemy::hit(enemy, damage, rng) == HitOutcome::Destroyed {
                    self.score += CRASH_SCORE;
                    self.sounds.play(0x138, SoundChannel::Channel1, 10);
                    if self.alive != 1 && self.camera.mode == CameraMode::Chase {
                        self.camera
                            .follow(&self.paths, rng.random_range(3..5), 40_000);
                    }
                    self.alive -= 1;
                }
            }
            Slot::Cloud | Slot::Boss => {}
        }
    }
}
