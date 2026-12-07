//! Runs the Gold Saucer object behaviours.
//!
//! Some objects follow fixed world lines of the course: the crossers and
//! chasers ride along the line `y = ground_line(z)` and turn at the X
//! limits of their crossing.

use super::{
    super::{hud::Banner, math::Mat3q, sound::Sound, SnowboardSim},
    Behaviour, Object, SLOTS,
};
use crate::{
    data,
    tables::{BalloonType, HitResult, RiderState},
};
use lifestream_fixed::{vector, Angle, Trig, Q12};

use rand::{rngs::SmallRng, RngExt};
use std::array;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64TruncF32Tau;

/// X limits of a crossing in world units, masked to 20 bits: turn start
/// going right, leave going right, turn start going left, leave going left.
const CROSSING: [u32; 4] = [0xf_0364, 0xf_08e5, 0xf_0364, 0xe_fde6];
/// X limits of a waddler's walk in world units, masked to 20 bits.
const WADDLE_LIMITS: [u32; 2] = [0xe_fda0, 0xf_0900];

/// Returns the height of the crossing line at a Q12 Z in Q12 world units.
fn ground_line(z: i32) -> i32 {
    (((Q12(z).floor() - 0xb042).wrapping_mul(0x5865)) / 0x1_4a33 + 0x1_0a36).wrapping_mul(0x1000)
}

/// Returns the global step of a Q12 Z on the crossing line.
fn line_step(z: i32) -> i16 {
    (((Q12(z).floor() - 0xb042).wrapping_mul(0x39)) / 0x1_4a33 + 0x8e) as i16
}

/// Returns a quarter-truncated three quarters of a value.
fn three_quarters(value: i32) -> i32 {
    value.wrapping_mul(3) / 4
}

impl SnowboardSim {
    /// Returns the rider position in Q12 world units, truncated.
    fn rider_q12(&self) -> [i32; 3] {
        self.body.position.map(|value| value as i32)
    }

    /// Returns the rider velocity in Q12 world units, truncated.
    fn rider_velocity(&self) -> [i32; 3] {
        self.body.velocity.map(|value| value as i32)
    }

    /// Returns an object slot.
    fn slot(&mut self, slot: usize) -> &mut Object {
        &mut self.objects.slots[slot]
    }

    /// Returns a linked object slot of a parameter.
    fn linked(&self, slot: usize, param: usize) -> Option<usize> {
        usize::try_from(self.objects.slots[slot].params[param])
            .ok()
            .filter(|linked| *linked < SLOTS)
    }

    /// Plays an effect on a channel at full volume.
    fn effect(&mut self, channel: u8, id: u16) {
        self.sounds.extend(Sound::effect(channel, id, 0));
    }

    /// Plays the landing thud of an object at a Q12 Z ahead of the rider:
    /// louder when nearer.
    fn thud(&mut self, z: i32) {
        let rider = self.rider_q12()[2];
        let distance = Q12(z.wrapping_sub(rider)).floor();
        if 0 < distance && distance < 0x1000 {
            let volume = 0x7f - (z.wrapping_sub(rider) >> 0x11);
            self.sounds.extend(Sound::effect(4, 0x1ab, volume as u16));
        }
    }

    /// Runs a Gold Saucer behaviour; returns false for story behaviours.
    pub(crate) fn gold_behaviour(
        &mut self,
        slot: usize,
        behaviour: &Behaviour,
        rng: &mut SmallRng,
    ) -> bool {
        match behaviour {
            Behaviour::SignStand => self.sign_stand(slot),
            Behaviour::FadeOut => self.slot(slot).fade_after(0, 0x3c),
            Behaviour::SignFly => self.sign_fly(slot),
            Behaviour::FlagStand => self.flag_stand(slot),
            Behaviour::FlagShake => {
                let object = self.slot(slot);
                let wave = TRIG.sin(Angle(
                    TRIG.sin(Angle(i32::from(object.counters[0]) << 5)).0 >> 4,
                ));
                object.turn(0, ((-wave).0 >> 3) as i16);
                object.fade_after(0, 0x78);
            }
            Behaviour::CrosserWait | Behaviour::SkaterWait => self.crosser_wait(slot, behaviour),
            Behaviour::CrosserRide | Behaviour::SkaterRide => self.crosser_ride(slot, behaviour),
            Behaviour::CrosserFall => self.crosser_fall(slot),
            Behaviour::Tumble => self.tumble(slot, 0x200),
            Behaviour::DebrisSpin => self.debris_spin(slot),
            Behaviour::CrosserLeave => self.crosser_leave(slot),
            Behaviour::ChaserWait | Behaviour::RacerWait => {
                let rider = self.rider_q12();
                let velocity = self.rider_velocity();
                let racer = *behaviour == Behaviour::RacerWait;
                let object = self.slot(slot);
                if object.position[2] - rider[2] < 0x20_0001 {
                    object.blink = 0;
                    object.velocity[2] = velocity[2];
                    object.radius = 0x40;
                    object.behaviour = Some(if racer {
                        Behaviour::RacerRide
                    } else {
                        Behaviour::ChaserRide
                    });
                }
            }
            Behaviour::ChaserRide | Behaviour::RacerRide => self.chaser_ride(slot, behaviour),
            Behaviour::ChaserJump | Behaviour::RacerJump => self.chaser_jump(slot, behaviour),
            Behaviour::ThrownFall => self.thrown_fall(slot),
            Behaviour::DebrisFly => {
                let object = self.slot(slot);
                object.fade_after(0, 0x3c);
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.velocity[1] += 0x1000;
                object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                object.spin(0, -0x200);
            }
            Behaviour::BreakableStand => self.breakable_stand(slot),
            Behaviour::ShardFly => {
                let object = self.slot(slot);
                let early = object.count(0) < 0x29;
                if early || object.fade_tick() {
                    object.advance();
                    object.velocity[1] += 0x1000;
                } else {
                    object.active = 0;
                }
            }
            Behaviour::PartBlink => {
                let object = self.slot(slot);
                let value = object.count(0);
                if value > 0x3c {
                    object.model = if value & 4 != 0 { 0xde } else { 0 };
                }
            }
            Behaviour::PartPop => self.part_pop(slot, rng),
            Behaviour::PartPopped => self.part_popped(slot),
            Behaviour::PartFade => {
                let linked = self.linked(slot, 0);
                let object = self.slot(slot);
                if object.count(0) > 0x3c {
                    let blink = object.blink as u16;
                    object.blink = object.blink.wrapping_add(1);
                    let shown = object.blink;
                    if blink < 0x1f {
                        if let Some(linked) = linked {
                            self.objects.slots[linked].blink = shown;
                        }
                    } else {
                        object.active = 0;
                        if let Some(linked) = linked {
                            self.objects.slots[linked].active = 0;
                        }
                    }
                }
            }
            Behaviour::PartHop => self.part_hop(slot),
            Behaviour::PartSlide => {
                let object = self.slot(slot);
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.position[2] -= 0x4000;
                object.velocity[1] += 0x1000;
                let mut y = object.position[1] + object.velocity[1];
                let ground = ground_line(object.position[2]);
                if ground + 0x20 < y {
                    object.behaviour = Some(Behaviour::FadeOut);
                    y = ground + 0x20;
                }
                object.position[1] = y;
            }
            Behaviour::WaddlerFall => self.waddler_fall(slot),
            Behaviour::WaddlerWalk => self.waddler_walk(slot),
            Behaviour::OrbiterSpin => self.orbiter_spin(slot),
            Behaviour::OrbiterFly => {
                let step = self.track.global;
                let object = self.slot(slot);
                let early = object.count(0) < 0x3d;
                if early || object.fade_tick() {
                    object.step = step;
                    object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                    object.velocity[1] += 0x1000;
                    object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                    object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                    object.spin(0, 0x80);
                } else {
                    object.active = 0;
                }
            }
            Behaviour::BouncerRest => {
                let object = self.slot(slot);
                if object.hit != 0 {
                    if object.hit & 2 != 0 {
                        self.bouncer_hit(slot);
                        return true;
                    }
                    object.behaviour = Some(Behaviour::FadeOut);
                }
                let object = self.slot(slot);
                if object.count(0) > 0xf {
                    object.velocity[1] = -0x10000;
                    object.behaviour = Some(Behaviour::BouncerFall);
                }
            }
            Behaviour::BouncerFall => {
                let object = self.slot(slot);
                if object.hit & 2 == 0 {
                    object.velocity[1] += 0x1000;
                    object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                    if object.rest < object.position[1] {
                        object.counters[0] = 0;
                        object.position[1] = object.rest;
                        object.attachment = 0xe5;
                        object.behaviour = Some(Behaviour::BouncerRest);
                    } else {
                        object.attachment = 0xd0;
                    }
                } else {
                    self.bouncer_hit(slot);
                }
            }
            Behaviour::BouncerFly => {
                let object = self.slot(slot);
                let early = object.count(0) < 0x3d;
                if early || object.fade_tick() {
                    object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                    object.velocity[1] += 0x1000;
                    object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                    object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                    object.spin(0, 0x80);
                } else {
                    object.active = 0;
                }
            }
            Behaviour::BalloonFloat => self.balloon_float(slot),
            Behaviour::BalloonRise => {
                let object = self.slot(slot);
                let early = object.count(2) < 0x3d;
                if early || object.fade_tick() {
                    let frame = object.count(0) >> 3;
                    object.model = ((frame & 3) + 0xb8) as u16;
                    object.draw_param = (object.draw_param & 0xf) | ((frame as u32 & 3) << 4);
                    object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                    object.velocity[1] -= 0x800;
                } else {
                    object.active = 0;
                }
            }
            Behaviour::TimeAttackBanner | Behaviour::BoostBanner => {
                self.hud.banner = Some(if *behaviour == Behaviour::TimeAttackBanner {
                    Banner::TimeAttack
                } else {
                    Banner::Boost
                });
                let object = self.slot(slot);
                if object.count(0) > 0x3c {
                    object.active = 0;
                }
            }
            Behaviour::TreeBackStand | Behaviour::TreeFrontStand => {
                let object = self.slot(slot);
                if object.hit != 0 {
                    if object.hit & 2 == 0 {
                        object.behaviour = Some(Behaviour::FadeOut);
                    } else {
                        object.radius = 0;
                        object.behaviour = Some(if *behaviour == Behaviour::TreeBackStand {
                            Behaviour::TreeBackFall
                        } else {
                            Behaviour::TreeFrontFall
                        });
                        self.sounds.extend(Sound::effect(1, 0x10c, 0x7f));
                    }
                }
            }
            Behaviour::TreeBackFall | Behaviour::TreeFrontFall => {
                let object = self.slot(slot);
                let push = (TRIG.sin(Angle(i32::from(object.count(1)) >> 1)).0 >> 2) as i16;
                if *behaviour == Behaviour::TreeBackFall {
                    object.spin(0, push.wrapping_neg());
                    if object.rotation[0] < -0x480 {
                        object.behaviour = Some(Behaviour::FadeOut);
                    }
                } else {
                    object.spin(0, push);
                    if object.rotation[0] > 0x480 {
                        object.behaviour = Some(Behaviour::FadeOut);
                    }
                }
            }
            Behaviour::PostStand => {
                let object = self.slot(slot);
                if object.hit != 0 {
                    if object.hit & 2 != 0 {
                        object.radius = 0;
                        self.effect(2, 0x10c);
                    }
                    self.slot(slot).behaviour = Some(Behaviour::FadeOut);
                }
            }
            Behaviour::PoleStand => {
                let left = self.slope & 0x800 != 0;
                let object = self.slot(slot);
                if object.hit != 0 {
                    if object.hit & 2 == 0 {
                        object.behaviour = Some(Behaviour::FadeOut);
                    } else {
                        object.radius = 0;
                        object.behaviour = Some(if left {
                            Behaviour::PoleFallLeft
                        } else {
                            Behaviour::PoleFallRight
                        });
                        self.effect(2, 0x10c);
                    }
                }
            }
            Behaviour::PoleFallLeft | Behaviour::PoleFallRight => {
                let object = self.slot(slot);
                object.counters[0] = object.counters[0].wrapping_add(8);
                let step = object.counters[0];
                let done = if *behaviour == Behaviour::PoleFallLeft {
                    object.spin(0, step.wrapping_neg());
                    object.rotation[0] < -0x500
                } else {
                    object.spin(0, step);
                    object.rotation[0] > 0x500
                };
                if done {
                    object.counters[0] = 0;
                    object.behaviour = Some(Behaviour::FadeOut);
                }
            }
            Behaviour::CircleRide => {
                if !self.knock_check(slot) {
                    let object = self.slot(slot);
                    let angle =
                        i32::from(object.counters[1]) * 0x20 + i32::from(object.counters[2]);
                    object.position[0] = object.params[0] + TRIG.sin(Angle(angle)).0 * 0x1c0;
                    object.position[2] = object.params[1] + TRIG.cos(Angle(angle)).0 * 0x1c0;
                    object.spin(1, 0x20);
                    let bob = i32::from(object.counters[1]) * 0x40 + i32::from(object.counters[2]);
                    object.position[1] = object.params[2] + TRIG.sin(Angle(bob)).0 * 0x40;
                    object.counters[1] = object.counters[1].wrapping_add(1);
                }
            }
            Behaviour::KnockedFly => {
                let object = self.slot(slot);
                object.fade_after(0, 0x3c);
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                object.velocity[1] -= 0xc00;
                object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                object.spin(1, object.params[3] as i16);
                object.params[3] += if object.params[3] >= 0 { 4 } else { -4 };
            }
            Behaviour::BobRide => {
                if !self.knock_check(slot) {
                    let object = self.slot(slot);
                    let angle = i32::from(object.count(1)) * 0x20 + i32::from(object.counters[2]);
                    object.position[1] = object.params[2] + TRIG.sin(Angle(angle)).0 * 0x20;
                    object.spin(1, object.params[3] as i16);
                }
            }
            Behaviour::FallerWait => {
                let rider = self.rider_q12();
                let near = i32::from(self.body.speed) + 0x400;
                let player_step = self.track.global;
                let object = self.slot(slot);
                object.blink = if object.step - player_step < 3 { 0 } else { -1 };
                let dx = Q12(rider[0] - object.position[0]).floor();
                let dz = Q12(rider[2] - object.position[2]).floor();
                if vector::isqrt(i64::from(dx * dx + dz * dz)) < near {
                    object.behaviour = Some(Behaviour::FallerFall);
                    object.radius = if object.params[0] == 0 { 0x40 } else { 0x180 };
                    object.height = 0x100;
                    object.split = 0x100;
                }
            }
            Behaviour::FallerFall => self.faller_fall(slot),
            Behaviour::FallerRest => {
                let object = self.slot(slot);
                if object.counters[0] == 0 {
                    object.radius = 0;
                    let blink = object.blink as u16;
                    object.blink = object.blink.wrapping_add(1);
                    if blink > 0x1e {
                        object.active = 0;
                    }
                } else {
                    object.counters[0] -= 1;
                    if object.hit & 2 != 0 {
                        object.hit = 0;
                        object.radius = 0;
                        self.effect(2, 0xf0);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Sign: a fast hit throws it; any hit scatters nearby balloons.
    fn sign_stand(&mut self, slot: usize) {
        let object = self.slot(slot);
        if object.hit == 0 {
            return;
        }
        let step = object.step;
        if object.hit & 2 == 0 {
            object.behaviour = Some(Behaviour::FadeOut);
        } else {
            object.velocity = [
                object.hit_velocity[0],
                -0x28000,
                object.hit_velocity[1],
                object.velocity[3],
            ];
            object.radius = 0;
            object.behaviour = Some(Behaviour::SignFly);
            self.effect(3, 0xf0);
        }
        self.objects.scatter_step = step;
    }

    /// Thrown sign: flies until it falls past its rest height.
    fn sign_fly(&mut self, slot: usize) {
        let step = self.track.global;
        let object = self.slot(slot);
        if object.rest < object.position[1] {
            object.active = 0;
            return;
        }
        object.step = step;
        object.advance();
        object.velocity[1] += 0x1000;
        object.spin(0, -0x20);
        if object.velocity[1] > 0 {
            object.blink = object.blink.wrapping_add(1);
        }
    }

    /// Flag: a fast hit shakes it; the flag of kind 2 sways.
    fn flag_stand(&mut self, slot: usize) {
        let object = self.slot(slot);
        if object.hit != 0 {
            if object.hit & 2 == 0 {
                object.behaviour = Some(Behaviour::FadeOut);
            } else {
                object.radius = 0;
                object.behaviour = Some(Behaviour::FlagShake);
                self.effect(3, 0xf0);
            }
        }
        let object = self.slot(slot);
        if object.params[0] == 2 {
            let wave = TRIG.sin(Angle(
                TRIG.sin(Angle(i32::from(object.count(1)) << 5)).0 >> 4,
            ));
            object.turn(2, (wave.0 >> 3) as i16);
        }
    }

    /// Crosser or skater: starts crossing when the rider comes within
    /// `0x700` units.
    fn crosser_wait(&mut self, slot: usize, behaviour: &Behaviour) {
        let rider = self.rider_q12();
        let velocity = self.rider_velocity();
        let object = self.slot(slot);
        if object.position[2] - rider[2] >= 0x70_0001 {
            return;
        }
        let speed = (velocity[2] >> 1).max(0x8000);
        object.velocity[2] = speed;
        object.velocity[0] = if object.counters[0] == 0 {
            speed
        } else {
            -speed
        };
        object.blink = 0;
        object.radius = 0x40;
        object.behaviour = Some(if *behaviour == Behaviour::SkaterWait {
            Behaviour::SkaterRide
        } else {
            Behaviour::CrosserRide
        });
    }

    /// Crosser or skater: crosses the course and turns away at the crossing
    /// limits; a hit throws it.
    fn crosser_ride(&mut self, slot: usize, behaviour: &Behaviour) {
        if self.objects.slots[slot].hit != 0 {
            if *behaviour == Behaviour::SkaterRide {
                self.skater_hit(slot);
            } else {
                self.crosser_hit(slot);
            }
            return;
        }
        let rider = self.rider_q12();
        let object = self.slot(slot);
        if Q12(rider[2] - object.position[2]).floor() >= 0x201 {
            object.active = 0;
            return;
        }
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        object.position[1] = ground_line(object.position[2]);
        let x = Q12(object.position[0]).floor() as u32 & 0xf_ffff;
        if object.counters[0] == 0 {
            if x > CROSSING[0] {
                object.spin(1, -0x80);
                object.velocity[1] = -0x10000;
                if x > CROSSING[1] {
                    object.behaviour = Some(Behaviour::CrosserLeave);
                }
            }
        } else if x < CROSSING[2] {
            object.spin(1, 0x80);
            object.velocity[1] = -0x10000;
            if x < CROSSING[3] {
                object.behaviour = Some(Behaviour::CrosserLeave);
            }
        }
    }

    /// Throws a hit crosser away from the rider.
    fn crosser_hit(&mut self, slot: usize) {
        let object = self.slot(slot);
        object.radius = 0;
        object.velocity[0] = three_quarters(object.hit_velocity[0]);
        object.velocity[1] = -0x20000;
        object.velocity[2] = three_quarters(object.hit_velocity[1]);
        object.behaviour = Some(Behaviour::CrosserFall);
        self.effect(3, 0x135);
    }

    /// Thrown crosser: falls to the crossing line, then tumbles and leaves
    /// debris.
    fn crosser_fall(&mut self, slot: usize) {
        let rider = self.rider_q12();
        let object = self.slot(slot);
        if Q12(rider[2] - object.position[2]).floor() >= 0x201 {
            object.active = 0;
            return;
        }
        object.model = 0xd3;
        object.attachment = 0xd4;
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        let ground = ground_line(object.position[2]);
        object.velocity[1] += 0x1000;
        let mut y = object.position[1] + object.velocity[1];
        let mut debris = None;
        if object.velocity[1] > 0 && ground - 0x40000 < y {
            object.model = 0xe2;
            object.attachment = 0;
            // The tumble keeps the cached matrix of the fall.
            object.rotation[1] = 0x200;
            object.behaviour = Some(Behaviour::Tumble);
            object.velocity[1] = -0x20000;
            object.velocity[0] >>= 1;
            object.velocity[2] >>= 1;
            object.counters[0] = 0;
            debris = Some([object.position[0], ground, object.position[2]]);
            y = ground;
        }
        object.position[1] = y;
        if object.count(1) < 0x40 {
            object.spin(0, -0x20);
        }
        if let Some(position) = debris {
            let mut piece = Object::from_template(&data::CRASH_DEBRIS, line_step(position[2]), 1);
            piece.position = position;
            self.add_object(piece);
            self.thud(position[2]);
        }
    }

    /// Tumbling object: moves, spins and fades out.
    fn tumble(&mut self, slot: usize, spin: i16) {
        let object = self.slot(slot);
        let early = object.count(0) < 0x3d;
        if early || object.fade_tick() {
            object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
            object.velocity[1] += 0x1000;
            object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
            object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
            object.spin(0, -spin);
        } else {
            object.active = 0;
        }
    }

    /// Crash debris: spins its model frames; a hit fades it out.
    fn debris_spin(&mut self, slot: usize) {
        let object = self.slot(slot);
        if object.hit != 0 {
            let fast = object.hit & 2 != 0;
            if fast {
                object.radius = 0;
            }
            object.counters[0] = 0;
            object.behaviour = Some(Behaviour::FadeOut);
            if fast {
                self.effect(3, 0x135);
            }
        }
        let object = self.slot(slot);
        let frame = usize::try_from((object.counters[0] >> 2) & 3).unwrap_or(0);
        object.model = data::DEBRIS_MODELS[frame] as u16;
        object.counters[0] = object.counters[0].wrapping_add(1);
    }

    /// Crosser at the crossing end: falls off the course.
    fn crosser_leave(&mut self, slot: usize) {
        let rider = self.rider_q12();
        let object = self.slot(slot);
        if Q12(rider[2] - object.position[2]).floor() >= 0x201 {
            object.active = 0;
            return;
        }
        object.model = 0xd3;
        object.attachment = 0xd4;
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        let ground = ground_line(object.position[2]);
        object.velocity[1] += 0x1000;
        if object.velocity[1] < 1 || object.position[1] + object.velocity[1] <= ground - 0x40000 {
            object.position[1] += object.velocity[1];
            object.spin(0, -0x40);
        } else {
            object.active = 0;
        }
    }

    /// Chaser or racer: keeps pace with the rider, weaves and jumps off at
    /// its end Z; a hit throws it.
    fn chaser_ride(&mut self, slot: usize, behaviour: &Behaviour) {
        let racer = *behaviour == Behaviour::RacerRide;
        if self.objects.slots[slot].hit != 0 {
            if racer {
                self.skater_hit(slot);
            } else {
                self.crosser_hit(slot);
            }
            return;
        }
        let rider = self.rider_q12();
        let rider_vz = self.rider_velocity()[2];
        let fast = self.body.speed > 0x200;
        let object = self.slot(slot);
        let mut speed = object.velocity[2]
            + if object.position[2] <= rider[2] {
                0x800
            } else {
                -0x400
            };
        speed = speed.max(0x4000);
        object.velocity[2] = speed;
        let mut z = object.position[2] + speed;
        if fast {
            if rider[2] - z < 0x8_0001 {
                if rider[2] - z < -0x100_0000 {
                    z = rider[2] + 0x100_0000;
                }
            } else {
                z = rider[2] - 0x8_0000;
                if object.velocity[2] < rider_vz {
                    object.velocity[2] = rider_vz;
                }
            }
        }
        object.position[2] = z;
        object.position[1] = ground_line(z);
        let (step, scale) = if racer { (0x20, 0x20) } else { (0x10, 0x10) };
        object.counters[0] = object.counters[0].wrapping_add(step);
        object.position[0] =
            object.position[0].wrapping_add(TRIG.cos(Angle::from(object.counters[0])).0 * scale);
        if object.params[0] < z {
            object.counters[1] = 0;
            object.behaviour = Some(if racer {
                Behaviour::RacerJump
            } else {
                Behaviour::ChaserJump
            });
        }
    }

    /// Chaser or racer jumping off: weaves, spins and falls after 31 ticks.
    fn chaser_jump(&mut self, slot: usize, behaviour: &Behaviour) {
        if self.objects.slots[slot].hit != 0 {
            self.crosser_hit(slot);
            return;
        }
        let object = self.slot(slot);
        object.counters[0] = object.counters[0].wrapping_add(0x10);
        object.position[0] =
            object.position[0].wrapping_add(TRIG.cos(Angle::from(object.counters[0])).0 * 8);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        object.position[1] = ground_line(object.position[2]);
        object.counters[2] = object.counters[2].wrapping_add(8);
        let turn = object.counters[2];
        object.spin(1, turn);
        if object.count(1) > 0x1e {
            object.radius = 0;
            object.velocity[1] = -0x20000;
            object.behaviour = Some(if *behaviour == Behaviour::RacerJump {
                Behaviour::ThrownFall
            } else {
                Behaviour::CrosserFall
            });
        }
    }

    /// Throws a hit skater and spawns its debris.
    fn skater_hit(&mut self, slot: usize) {
        let step = self.track.global;
        let object = self.objects.slots[slot].clone();
        let mut debris = Object::from_template(&data::SKATER_DEBRIS, step, 1);
        debris.position = object.position;
        debris.rotation[0] = object.rotation[0];
        debris.rotation[1] = object.rotation[1];
        if let Some(piece) = self.add_object(debris) {
            let piece = &mut self.objects.slots[piece];
            piece.velocity[0] = (object.velocity[0] << 2) / 5;
            piece.velocity[1] = -0x22000;
            piece.velocity[2] = (object.velocity[2] << 2) / 5;
        }
        let object = self.slot(slot);
        object.hit = 0;
        object.velocity[0] = three_quarters(object.hit_velocity[0]);
        object.velocity[1] = -0x20000;
        object.velocity[2] = three_quarters(object.hit_velocity[1]);
        object.model = 0xc9;
        object.attachment = 0xd0;
        object.radius = 0;
        object.behaviour = Some(Behaviour::ThrownFall);
        self.effect(3, 0x135);
    }

    /// Thrown skater: falls to the crossing line and becomes spinning
    /// debris.
    fn thrown_fall(&mut self, slot: usize) {
        let rider = self.rider_q12();
        let object = self.slot(slot);
        if Q12(rider[2] - object.position[2]).floor() >= 0x201 {
            object.active = 0;
            return;
        }
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        let ground = ground_line(object.position[2]);
        object.velocity[1] += 0x1000;
        if object.velocity[1] < 1 || object.position[1] + object.velocity[1] <= ground - 0x40000 {
            object.position[1] += object.velocity[1];
            if object.count(1) < 0x40 {
                object.spin(0, -0x20);
            }
            return;
        }
        object.active = 1;
        object.step = line_step(object.position[2]);
        object.model = 0xd5;
        object.attachment = 0;
        object.radius = 0x40;
        object.position[1] = ground;
        object.rotation[0] = -0xaa;
        object.rotation[1] = 0;
        object.matrix_ready = false;
        object.behaviour = Some(Behaviour::DebrisSpin);
        object.split = 0x40;
        object.height = 0x40;
        object.results[3] = HitResult::State(RiderState::Crash);
        object.results[2] = HitResult::State(RiderState::Crash);
        let z = object.position[2];
        self.thud(z);
    }

    /// Breakable object: a fast hit breaks it into three shards and starts
    /// its contents.
    fn breakable_stand(&mut self, slot: usize) {
        let object = self.slot(slot);
        if object.hit == 0 {
            return;
        }
        if object.hit & 2 == 0 {
            object.behaviour = Some(Behaviour::FadeOut);
            return;
        }
        object.radius = 0;
        object.velocity[0] = -0x1260;
        object.velocity[1] = -0x2_4000;
        object.velocity[2] = -0x1a40;
        object.model += 1;
        object.behaviour = Some(Behaviour::ShardFly);
        self.effect(3, 0xf0);
        let Some(first) = self.objects.allocate() else {
            return;
        };
        let mut copy = self.objects.slots[slot].clone();
        copy.velocity[0] = -self.objects.slots[slot].velocity[2];
        self.objects.slots[slot].velocity[1] = -0x2_4800;
        copy.velocity[2] = self.objects.slots[slot].velocity[0];
        copy.model = self.objects.slots[slot].model + 1;
        self.objects.slots[first] = copy;
        let Some(second) = self.objects.allocate() else {
            return;
        };
        let mut copy = self.objects.slots[slot].clone();
        copy.velocity[0] = self.objects.slots[slot].velocity[2];
        self.objects.slots[slot].velocity[1] = -0x2_3800;
        copy.velocity[2] = -self.objects.slots[slot].velocity[0];
        copy.model = self.objects.slots[slot].model + 2;
        self.objects.slots[second] = copy;
        match self.objects.slots[slot].params[0] {
            1 => self.spawn_popper(slot),
            2 => self.spawn_contents(slot, &data::SKATER_THROWN, None),
            3 => self.spawn_contents(slot, &data::WADDLER, Some(-0x20)),
            4 => self.spawn_contents(slot, &data::WADDLER, Some(0x20)),
            _ => {}
        }
    }

    /// Spawns the popper of a broken object: a body, a blinking marker and
    /// two parts.
    fn spawn_popper(&mut self, slot: usize) {
        let source = self.objects.slots[slot].clone();
        let mut body = Object::from_template(&data::BREAKABLE_PART, source.step, 1);
        body.model = 0xd8;
        body.attachment = 0xd9;
        body.position = source.position;
        body.rest = source.position[1] + 0x60_0000;
        body.behaviour = Some(Behaviour::PartPop);
        let Some(body) = self.add_object(body) else {
            return;
        };
        let mut marker = Object::from_template(&data::BREAKABLE_PART, source.step, 1);
        marker.model = 0;
        marker.attachment = 0;
        marker.position = source.position;
        marker.rest = source.position[1] + 0x60_0000;
        marker.behaviour = Some(Behaviour::PartBlink);
        let marker = self.add_object(marker).map_or(-1, |slot| slot as i32);
        self.objects.slots[body].params[0] = marker;
        let part_position = [
            source.position[0],
            source.position[1] - 0x2_2000,
            source.position[2] - 0x8_0000,
        ];
        for (index, (model, lift)) in [(0xdc, -0x1_8000), (0xdd, -0x1_e000)]
            .into_iter()
            .enumerate()
        {
            let mut part = Object::from_template(&data::BREAKABLE_PART, source.step, 1);
            part.model = model;
            part.attachment = 0;
            part.position = part_position;
            part.rest = source.position[1] + 0x60_0000;
            part.behaviour = None;
            let part = self.add_object(part);
            if let Some(part) = part {
                self.objects.slots[part].velocity[1] = lift;
            }
            self.objects.slots[body].params[1 + index] = part.map_or(-1, |slot| slot as i32);
        }
    }

    /// Spawns the contents of a broken object with the object's velocity.
    fn spawn_contents(
        &mut self,
        slot: usize,
        template: &crate::tables::Template,
        turn: Option<i32>,
    ) {
        let step = self.track.global;
        let source = self.objects.slots[slot].clone();
        let mut object = Object::from_template(template, step, 1);
        if let Some(turn) = turn {
            object.params[0] = turn;
        }
        object.position = source.position;
        object.rest = source.rest;
        object.velocity = source.velocity;
        self.add_object(object);
    }

    /// Popper body: after two seconds launches its parts toward the rider.
    fn part_pop(&mut self, slot: usize, rng: &mut SmallRng) {
        let rider = self.rider_q12();
        let random = rng.random_range(0..0x8000u32) as i32;
        let hop = self.linked(slot, 1);
        let slide = self.linked(slot, 2);
        let object = self.slot(slot);
        if object.count(0) <= 0x78 {
            return;
        }
        object.counters[0] = 0;
        object.model = 0xda;
        object.attachment = 0xdb;
        object.behaviour = Some(Behaviour::PartPopped);
        object.radius = 0x40;
        object.height = 0x80;
        if let Some(hop) = hop {
            let part = &mut self.objects.slots[hop];
            part.behaviour = Some(Behaviour::PartHop);
            part.radius = 0xc0;
            part.height = 0x40;
            part.results = array::from_fn(|_| HitResult::State(RiderState::CrashBack));
            part.velocity[0] = (rider[0] - part.position[0]) >> 4;
            part.velocity[2] = (rider[2] - part.position[2]) >> 4;
        }
        if let Some(slide) = slide {
            let part = &mut self.objects.slots[slide];
            part.behaviour = Some(Behaviour::PartSlide);
            part.velocity[0] = (0x10 - (random & 0x1f)) * 0x800;
        }
    }

    /// Launched popper: resets its model after a second; a hit throws it
    /// or fades it out with its marker.
    fn part_popped(&mut self, slot: usize) {
        let marker = self.linked(slot, 0);
        let object = self.slot(slot);
        if object.hit == 0 {
            if object.count(0) == 0x3c {
                object.model = 0xd8;
                object.attachment = 0xd9;
            }
        } else if object.hit & 2 == 0 {
            object.counters[0] = 0;
            object.behaviour = Some(Behaviour::PartFade);
        } else {
            object.hit = 0;
            object.radius = 0;
            object.velocity = [
                object.hit_velocity[0],
                -0x2_0000,
                object.hit_velocity[1],
                object.velocity[3],
            ];
            object.model = 0xca;
            object.attachment = 0xd0;
            object.behaviour = Some(Behaviour::ThrownFall);
            if let Some(marker) = marker {
                self.objects.slots[marker].active = 0;
            }
            self.effect(3, 0x135);
        }
    }

    /// Hopping part: flies toward the rider's start point and lands on the
    /// crossing line.
    fn part_hop(&mut self, slot: usize) {
        let object = self.slot(slot);
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        object.velocity[1] += 0x1000;
        let mut y = object.position[1] + object.velocity[1];
        let ground = ground_line(object.position[2]);
        if ground < y {
            object.radius = 0;
            object.behaviour = Some(Behaviour::FadeOut);
            y = ground;
        }
        object.position[1] = y;
        if object.count(1) < 0x15 {
            object.spin(0, 0x60);
        }
        if object.hit != 0 {
            object.radius = 0;
            object.hit = 0;
            self.effect(3, 0xf0);
        }
    }

    /// Walker of a broken object: falls, then lands and walks.
    fn waddler_fall(&mut self, slot: usize) {
        let rider = self.rider_q12();
        let object = self.slot(slot);
        if Q12(rider[2] - object.position[2]).floor() >= 0x201 {
            object.active = 0;
            return;
        }
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        let ground = ground_line(object.position[2]);
        object.velocity[1] += 0x1000;
        if object.velocity[1] < 1 || object.position[1] + object.velocity[1] <= ground - 0x40000 {
            object.position[1] += object.velocity[1];
            if object.count(1) < 0x40 {
                object.spin(0, -0x40);
            }
            return;
        }
        object.active = 1;
        object.model = 0xdb;
        object.attachment = 0xda;
        object.radius = 0x40;
        object.position[1] = ground;
        object.rotation[0] = 0;
        object.rotation[1] = 0;
        object.matrix_ready = false;
        object.split = 0x40;
        object.height = 0x40;
        object.results[3] = HitResult::State(RiderState::Crash);
        object.results[2] = HitResult::State(RiderState::Crash);
        object.counters[1] = 0;
        object.counters[0] = 0;
        object.behaviour = Some(Behaviour::WaddlerWalk);
        self.effect(3, 0x38);
    }

    /// Walker: walks along its heading after a short wait and stops at the
    /// walk limits; a hit throws it or fades it out.
    fn waddler_walk(&mut self, slot: usize) {
        let object = self.slot(slot);
        if object.hit != 0 {
            if object.hit & 2 == 0 {
                object.counters[0] = 0;
                object.behaviour = Some(Behaviour::FadeOut);
            } else {
                object.hit = 0;
                object.radius = 0;
                object.velocity = [
                    object.hit_velocity[0],
                    -0x2_0000,
                    object.hit_velocity[1],
                    object.velocity[3],
                ];
                object.model = 0xca;
                object.attachment = 0xd0;
                object.behaviour = Some(Behaviour::ThrownFall);
                self.effect(3, 0x135);
            }
            return;
        }
        if object.counters[1] != 0 {
            if object.rotation[0] != 0x400 {
                object.spin(0, 0x80);
            }
            return;
        }
        if object.count(0) <= 0xe {
            return;
        }
        object.spin(1, object.params[0] as i16);
        let step = Mat3q::rotation_y(object.rotation[1]).apply([0, 0, -0xc00]);
        object.position[0] = object.position[0].wrapping_add(step[0] * 0x10);
        object.position[2] = object.position[2].wrapping_add(step[2] * 0x10);
        object.position[1] = ground_line(object.position[2]);
        let x = Q12(object.position[0]).floor() as u32 & 0xf_ffff;
        if x > WADDLE_LIMITS[1] || x < WADDLE_LIMITS[0] {
            object.counters[1] = 1;
        }
        // The walk frames replace the stop models in the same tick.
        object.model = 0xc9;
        let frame = usize::try_from((object.counters[0] >> 1) % 6).unwrap_or(0);
        object.attachment = data::WADDLER_FRAMES[frame] as u16;
    }

    /// Orbiter: turns around its center with its rider; a fast hit throws
    /// both.
    fn orbiter_spin(&mut self, slot: usize) {
        let rider = self.linked(slot, 0);
        let object = self.slot(slot);
        if object.counters[0] == 0 {
            if object.hit != 0 {
                let step = object.step;
                if object.hit & 2 == 0 {
                    object.counters[0] = 1;
                } else {
                    object.radius = 0;
                    let impact = [
                        Q12(object.hit_velocity[0]).floor(),
                        0,
                        Q12(object.hit_velocity[1]).floor(),
                    ]
                    .map(|value| value as i16 as i32);
                    let away = Mat3q::rotation_y(0x100).apply(impact);
                    object.velocity[0] = Q12::from_int(away[0]).0;
                    object.velocity[1] = -0x2_8000;
                    object.velocity[2] = Q12::from_int(away[2]).0;
                    object.behaviour = Some(Behaviour::OrbiterFly);
                    let aside = Mat3q::rotation_y(0xf00).apply(impact);
                    if let Some(rider) = rider {
                        let part = &mut self.objects.slots[rider];
                        part.velocity[0] = Q12::from_int(aside[0]).0;
                        part.velocity[1] = -0x2_8000;
                        part.velocity[2] = Q12::from_int(aside[2]).0;
                        part.behaviour = Some(Behaviour::OrbiterFly);
                        part.model = 0xca;
                        part.attachment = 0xd0;
                    }
                    self.effect(3, 0x135);
                }
                self.objects.scatter_step = step;
            }
        } else if object.count(1) > 0x3c {
            object.blink = object.blink.wrapping_add(1);
            let blink = object.blink as u16;
            if let Some(rider) = rider {
                let part = &mut self.objects.slots[rider];
                part.blink = part.blink.wrapping_add(1);
            }
            if blink > 0x1e {
                self.objects.slots[slot].active = 0;
                if let Some(rider) = rider {
                    self.objects.slots[rider].active = 0;
                }
                return;
            }
        }
        let object = self.slot(slot);
        let shift = object.params[1] as u32 & 0x1f;
        let angle = i32::from(object.count(1));
        let reach = TRIG.cos(Angle(angle.wrapping_shl(shift)));
        let tilt = TRIG.sin(Angle(i32::from(object.counters[1]).wrapping_shl(shift)));
        object.turn(2, tilt.0 as i16);
        let turn = Mat3q::rotation_y(object.rotation[1].wrapping_add(0x400));
        let offset = turn.apply_short([0, 0, reach.0 as i16]);
        let scale = object.params[2] as u32 & 0x1f;
        object.position[0] =
            object.position[0].wrapping_add(i32::from(offset[0]).wrapping_shl(scale));
        object.position[2] =
            object.position[2].wrapping_add(i32::from(offset[2]).wrapping_shl(scale));
        let (x, z) = (object.position[0], object.position[2]);
        if let Some(rider) = rider {
            let part = &mut self.objects.slots[rider];
            part.position[0] = x;
            part.position[2] = z;
            let frame = usize::try_from((part.count(1) >> 2) % 6).unwrap_or(0);
            part.attachment = data::WADDLER_FRAMES[frame] as u16;
        }
    }

    /// Throws a hit bouncer and keeps it after its step.
    fn bouncer_hit(&mut self, slot: usize) {
        let object = self.slot(slot);
        object.active = 2;
        object.counters[0] = 0;
        object.radius = 0;
        object.velocity = [
            object.hit_velocity[0],
            -0x2_0000,
            object.hit_velocity[1],
            object.velocity[3],
        ];
        object.behaviour = Some(Behaviour::BouncerFly);
        self.effect(3, 0x135);
    }

    /// Balloon: floats and animates; a touch collects it, an obstacle hit
    /// within a step lets it rise away.
    fn balloon_float(&mut self, slot: usize) {
        let scatter = self.objects.scatter_step;
        let object = self.slot(slot);
        if object.hit == 0 {
            let frame = object.count(0);
            let phase = frame >> 3;
            object.model = ((phase & 3) + 0xb8) as u16;
            object.draw_param = (object.draw_param & 0xf) | ((phase as u32 & 3) << 4);
            object.position[1] =
                object.position[1].wrapping_add(TRIG.sin(Angle(i32::from(frame) << 5)).0 * 2);
            if scatter != 0 && (scatter - object.step).abs() < 2 {
                object.behaviour = Some(Behaviour::BalloonRise);
                self.objects.scatter_step = 0;
            }
            return;
        }
        object.active = 0;
        let kind = BalloonType::from_raw(object.params[0]);
        self.effect(3, 0xf9);
        match kind {
            Some(BalloonType::TimeAttack) => {
                self.spawn_banner(Behaviour::TimeAttackBanner);
                self.time_attack = true;
            }
            Some(BalloonType::Boost) => {
                self.spawn_banner(Behaviour::BoostBanner);
                self.boost = true;
            }
            _ => {
                let points = kind
                    .and_then(|kind| data::BALLOON_POINTS.get(kind.index()))
                    .copied()
                    .unwrap_or(0);
                self.balloon_points += points;
            }
        }
    }

    /// Spawns a banner object at step 0 that stays after its step.
    fn spawn_banner(&mut self, behaviour: Behaviour) {
        let mut object = Object::from_template(&data::BANNER, 0, 2);
        object.behaviour = Some(behaviour);
        self.add_object(object);
    }

    /// Circler or bobber hit: a fast hit knocks it away; returns true when
    /// the object stops its ride this tick.
    fn knock_check(&mut self, slot: usize) -> bool {
        let object = self.slot(slot);
        if object.counters[0] == 0 {
            if object.hit != 0 {
                if object.hit & 2 != 0 {
                    object.counters[0] = 0;
                    object.radius = 0;
                    object.velocity[0] = object.hit_velocity[0];
                    object.velocity[2] = object.hit_velocity[1];
                    object.behaviour = Some(Behaviour::KnockedFly);
                    self.effect(2, 0x10c);
                    return true;
                }
                object.counters[0] = 1;
            }
            false
        } else {
            let waited = object.count(0) > 0x3c;
            if waited {
                let blink = object.blink as u16;
                object.blink = object.blink.wrapping_add(1);
                if blink > 0x1e {
                    object.active = 0;
                    return true;
                }
            }
            false
        }
    }

    /// Falling tree: falls to its rest height; the story run fades its
    /// color in.
    fn faller_fall(&mut self, slot: usize) {
        let story = self.run.story;
        let object = self.slot(slot);
        if story {
            let frame = object.count(0);
            if frame < 8 {
                object.draw_kind = 1;
                object.draw_param = ((8 - object.counters[0]) as u32).wrapping_mul(0x80);
            } else {
                object.draw_kind = 0;
            }
        }
        object.velocity[1] += 0x1000;
        object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
        if object.rest < object.position[1] {
            object.behaviour = Some(Behaviour::FallerRest);
            object.counters[0] = 0x3c;
        }
        let mut sounds = Vec::new();
        if object.counters[1] == 0 && object.rest - 0x2_0000 < object.position[1] {
            sounds.push((3, 0x1ab));
            object.counters[1] = 1;
        }
        if object.hit & 2 != 0 {
            sounds.push((2, 0xf0));
            object.hit = 0;
            object.radius = 0;
        }
        for (channel, id) in sounds {
            self.effect(channel, id);
        }
    }
}

impl Object {
    /// Counts a fade tick and returns true while the object still shows:
    /// the blink counter before the tick is below 31.
    pub(crate) fn fade_tick(&mut self) -> bool {
        let blink = self.blink as u16;
        self.blink = self.blink.wrapping_add(1);
        blink < 0x1f
    }
}
