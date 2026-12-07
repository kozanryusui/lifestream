//! Runs the story object behaviours.
//!
//! Signs and kicked penguins mark their step; story balloons within a step
//! of the mark rise away, and a hopping penguin on the marked step starts
//! to spin.

use super::{
    super::{
        math::{Mat3q, UNITS_PER_RADIAN},
        sound::Sound,
        SnowboardSim,
    },
    Behaviour, Object,
};
use crate::{data, tables::BalloonType};
use lifestream_fixed::{vector, Angle, Trig, Q12};

use rand::{rngs::SmallRng, RngExt};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64TruncF32Tau;

impl SnowboardSim {
    /// Runs a story behaviour.
    pub(crate) fn story_behaviour(
        &mut self,
        slot: usize,
        behaviour: &Behaviour,
        rng: &mut SmallRng,
    ) {
        match behaviour {
            Behaviour::StoryFlagStand => {
                let object = &mut self.objects.slots[slot];
                if object.hit != 0 {
                    if object.hit & 2 == 0 {
                        object.behaviour = Some(Behaviour::StoryFadeOut);
                    } else {
                        object.radius = 0;
                        object.behaviour = Some(Behaviour::StoryFlagShake);
                        self.sounds.extend(Sound::effect(3, 0xf0, 0));
                    }
                }
                Self::sway(&mut self.objects.slots[slot]);
            }
            Behaviour::StoryFlagShake => {
                let object = &mut self.objects.slots[slot];
                let wave = TRIG.sin(Angle(
                    TRIG.sin(Angle(i32::from(object.counters[0]) << 5)).0 >> 4,
                ));
                object.turn(0, ((-wave).0 >> 3) as i16);
                object.fade_after(0, 0x78);
            }
            Behaviour::StoryFadeOut => {
                let object = &mut self.objects.slots[slot];
                object.fade_after(0, 0x3c);
                Self::sway(object);
            }
            Behaviour::StoryPoleStand => {
                let object = &mut self.objects.slots[slot];
                if object.counters[0] == 0 {
                    if object.hit != 0 {
                        if object.hit & 2 != 0 {
                            object.radius = 0;
                            self.sounds.extend(Sound::effect(2, 0x10c, 0));
                        }
                        self.objects.slots[slot].counters[0] = 1;
                    }
                } else {
                    object.fade_after(0, 0x3c);
                }
            }
            Behaviour::StoryBreakableStand => self.story_breakable(slot),
            Behaviour::StoryShardFly => {
                let object = &mut self.objects.slots[slot];
                let early = object.count(0) < 0x29;
                if early || object.fade_tick() {
                    object.advance();
                    object.velocity[1] += 0x1000;
                } else {
                    object.active = 0;
                }
            }
            Behaviour::StoryShardFade
            | Behaviour::StoryPostFade
            | Behaviour::PenguinFade
            | Behaviour::StorySignFade => self.objects.slots[slot].fade_after(0, 0x3c),
            Behaviour::SnowmanStand => self.snowman(slot),
            Behaviour::SnowmanFly => {
                let object = &mut self.objects.slots[slot];
                Self::pulse(object);
                object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                if object.rest < object.position[1] {
                    object.active = 0;
                    return;
                }
                object.velocity[1] += 0x1000;
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                object.spin(0, 0x20);
                if object.velocity[1] > 0x8000 {
                    object.blink = object.blink.wrapping_add(1);
                }
            }
            Behaviour::SnowmanFade => {
                let object = &mut self.objects.slots[slot];
                let early = object.count(0) < 0x3d;
                if early || object.fade_tick() {
                    Self::pulse(object);
                } else {
                    object.active = 0;
                }
            }
            Behaviour::BushStand => {
                let object = &mut self.objects.slots[slot];
                Self::pulse(object);
                if object.hit != 0 {
                    if object.hit & 2 == 0 {
                        object.behaviour = Some(Behaviour::SnowmanFade);
                    } else {
                        object.radius = 0;
                        object.velocity[0] = object.hit_velocity[0] >> 1;
                        object.velocity[1] = -0x2_0000;
                        object.velocity[2] = object.hit_velocity[1] >> 1;
                        object.behaviour = Some(Behaviour::SnowmanFly);
                        self.sounds.extend(Sound::effect(3, 0x189, 0));
                    }
                }
            }
            Behaviour::StoryPostStand => {
                let object = &mut self.objects.slots[slot];
                if object.hit != 0 {
                    if object.hit & 2 != 0 {
                        object.radius = 0;
                        self.sounds.extend(Sound::effect(2, 0x10c, 0));
                    }
                    self.objects.slots[slot].behaviour = Some(Behaviour::StoryPostFade);
                }
            }
            Behaviour::StoryBalloonFloat => self.story_balloon(slot),
            Behaviour::StoryBalloonRise => {
                let object = &mut self.objects.slots[slot];
                let early = object.count(2) < 0x79;
                if early || object.fade_tick() {
                    let frame = object.count(0) >> 3;
                    object.model = ((frame & 3) + 0xf0) as u16;
                    object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                    object.velocity[1] -= 0x800;
                } else {
                    object.active = 0;
                }
            }
            Behaviour::StoryTreeStand => {
                let object = &mut self.objects.slots[slot];
                if object.hit != 0 {
                    if object.hit & 2 == 0 {
                        object.behaviour = Some(Behaviour::StoryTreeRest);
                    } else {
                        object.radius = 0;
                        object.behaviour = Some(Behaviour::StoryTreeFall);
                        self.sounds.extend(Sound::effect(1, 0x10c, 0x7f));
                    }
                }
            }
            Behaviour::StoryTreeFall => {
                let object = &mut self.objects.slots[slot];
                let push = (TRIG.sin(Angle(i32::from(object.count(0)) >> 1)).0 >> 2) as i16;
                object.spin(0, push);
                if object.rotation[0] > 0x480 {
                    object.behaviour = Some(Behaviour::StoryTreeRest);
                }
            }
            Behaviour::StoryTreeRest => self.objects.slots[slot].fade_after(1, 0x3c),
            Behaviour::PenguinWalk => {
                self.penguin_hit(slot);
                let object = &mut self.objects.slots[slot];
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                Self::penguin_step(object);
                let end = if object.velocity[3] != 0 {
                    object.params[1]
                } else {
                    object.params[0]
                };
                if (end - object.position[0]).abs() < 0x8000 {
                    object.velocity[3] ^= 1;
                    object.velocity[0] = -object.velocity[0];
                    object.velocity[2] = -object.velocity[2];
                    object.params[2] = 0x10;
                    object.behaviour = Some(Behaviour::PenguinTurn);
                }
            }
            Behaviour::PenguinTurn => {
                self.penguin_hit(slot);
                let object = &mut self.objects.slots[slot];
                let turn = if object.velocity[3] != 0 { -0x80 } else { 0x80 };
                object.spin(1, turn);
                Self::penguin_step(object);
                object.params[2] -= 1;
                if object.params[2] == 0 {
                    object.behaviour = Some(Behaviour::PenguinWalk);
                }
            }
            Behaviour::PenguinKicked => self.penguin_kicked(slot),
            Behaviour::PenguinWaitStand => {
                let rider_z = self.body.position[2] as i32;
                let fast = self.body.speed > 0x200;
                let object = &mut self.objects.slots[slot];
                if rider_z < object.params[1] {
                    object.behaviour = Some(if fast {
                        Behaviour::PenguinApproach
                    } else {
                        Behaviour::PenguinIdle
                    });
                }
            }
            Behaviour::PenguinApproach => {
                self.penguin_hit(slot);
                let object = &mut self.objects.slots[slot];
                object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
                object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
                Self::penguin_step(object);
                if (object.params[0] - object.position[0]).abs() < 0x1_0000 {
                    object.attachment = 0x106;
                    object.behaviour = Some(Behaviour::PenguinFace);
                    object.params[2] = 8;
                }
            }
            Behaviour::PenguinFace => {
                self.penguin_hit(slot);
                let object = &mut self.objects.slots[slot];
                let turn = if object.velocity[0] < 1 { 0x80 } else { -0x80 };
                object.spin(1, turn);
                Self::penguin_step(object);
                object.params[2] -= 1;
                if object.params[2] == 0 {
                    object.behaviour = Some(Behaviour::PenguinHop);
                    object.params[2] = object.position[1];
                    object.params[3] = 8;
                }
            }
            Behaviour::PenguinHop => self.penguin_hop(slot),
            Behaviour::PenguinIdle => self.penguin_hit(slot),
            Behaviour::PenguinSpin => {
                self.penguin_hit(slot);
                let object = &mut self.objects.slots[slot];
                let left = object.params[2];
                object.params[2] -= 1;
                if left < 1 {
                    if left < -0xb3 {
                        object.model = 0x105;
                        object.params[2] = 0xc;
                        object.behaviour = Some(Behaviour::PenguinFace);
                    } else {
                        object.attachment = 0x106;
                    }
                } else {
                    let turn = if object.velocity[0] < 1 { -0x80 } else { 0x80 };
                    object.spin(1, turn);
                    Self::penguin_step(object);
                }
            }
            Behaviour::StoryFallerWait => {
                let rider = self.body.position.map(|value| value as i32);
                let near = i32::from(self.body.speed) + 0x400;
                let player_step = self.track.global;
                let object = &mut self.objects.slots[slot];
                object.blink = if object.step - player_step < 3 { 0 } else { -1 };
                let dx = Q12(rider[0] - object.position[0]).floor();
                let dz = Q12(rider[2] - object.position[2]).floor();
                if vector::isqrt(i64::from(dx * dx + dz * dz)) < near {
                    object.behaviour = Some(Behaviour::StoryFallerFall);
                    object.radius = object.params[0] as i16;
                    object.height = 0x100;
                    object.split = 0x100;
                }
            }
            Behaviour::StoryFallerFall => self.story_faller_fall(slot),
            Behaviour::StoryFallerRest => {
                let object = &mut self.objects.slots[slot];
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
                        self.sounds.extend(Sound::effect(2, 0xf0, 0));
                    }
                }
            }
            Behaviour::AvalancheWait => {
                let player_step = self.track.global;
                let random = rng.random_range(0..0x8000u32) as i32;
                let object = &mut self.objects.slots[slot];
                if object.step - player_step >= 4 {
                    return;
                }
                let left = object.counters[0];
                object.counters[0] -= 1;
                if left == 0 {
                    object.blink = 0;
                    object.radius = 0xa0;
                    object.velocity[1] = 0x8000;
                    object.counters[0] = object.params[3] as i16;
                    object.counters[2] = 0;
                    object.position = [
                        object.params[0],
                        object.params[1] + (random & 0xf) * 0x1_0000,
                        object.params[2],
                    ];
                    object.behaviour = Some(Behaviour::AvalancheRoll);
                } else {
                    object.blink = -1;
                }
            }
            Behaviour::AvalancheRoll => self.avalanche_roll(slot, rng),
            Behaviour::IcicleWait => {
                let player_step = self.track.global;
                let object = &mut self.objects.slots[slot];
                if object.step - player_step >= 4 {
                    return;
                }
                let left = object.counters[0];
                object.counters[0] -= 1;
                if left == 0 {
                    object.radius = 0xa0;
                    object.position = [object.params[0], object.params[1], object.params[2]];
                    let pair = usize::try_from(object.params[3] >> 1).unwrap_or(0);
                    object.counters[0] = data::ICICLE_DELAYS.get(pair).copied().unwrap_or(0);
                    object.blink = 0;
                    object.behaviour = Some(Behaviour::IcicleFall);
                } else {
                    object.blink = -1;
                }
            }
            Behaviour::IcicleFall => self.icicle_fall(slot, rng),
            Behaviour::StorySignStand => self.story_sign(slot),
            Behaviour::StorySignFly => {
                let step = self.track.global;
                let object = &mut self.objects.slots[slot];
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
            Behaviour::StorySignHop => {
                if self.objects.slots[slot].hit != 0 {
                    self.story_sign(slot);
                    return;
                }
                let random = rng.random_range(0..0x8000u32) as i16;
                let object = &mut self.objects.slots[slot];
                let left = object.counters[0];
                object.counters[0] -= 1;
                if left < 0 {
                    object.velocity[1] = -0x8000;
                    object.counters[0] = (random & 0x1f) + 0x20;
                }
                object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                object.velocity[1] += 0x1000;
                if object.rest < object.position[1] {
                    object.position[1] = object.rest;
                    object.velocity[1] = 0;
                }
            }
            _ => {}
        }
    }

    /// Sways the waving story flag model `0xec` about Z.
    fn sway(object: &mut Object) {
        if object.model != 0xec {
            return;
        }
        let wave = TRIG.sin(Angle(
            TRIG.sin(Angle(i32::from(object.count(1)) << 5)).0 >> 4,
        ));
        object.turn(2, (wave.0 >> 3) as i16);
    }

    /// Pulses the light level of a snowman or bush draw parameter.
    fn pulse(object: &mut Object) {
        let mut level = i32::from(object.count(1)) & 0x1f;
        if level > 0x10 {
            level = 0x20 - level;
        }
        object.draw_param = (level << 7) as u32;
    }

    /// Story breakable: a fast hit breaks it into three shards and, when
    /// the race time's bits `16..=19` read 7, drops a snow chunk.
    fn story_breakable(&mut self, slot: usize) {
        let object = &mut self.objects.slots[slot];
        if object.hit == 0 {
            return;
        }
        if object.hit & 2 == 0 {
            object.behaviour = Some(Behaviour::StoryShardFade);
            return;
        }
        object.radius = 0;
        object.velocity[0] = -0x24c0;
        object.velocity[1] = -0x2_4000;
        object.velocity[2] = -0x3480;
        object.model += 1;
        object.behaviour = Some(Behaviour::StoryShardFly);
        self.sounds.extend(Sound::effect(3, 0xf0, 0));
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
        if (self.time_ms >> 16) & 0xf == 7 {
            let source = self.objects.slots[slot].clone();
            let heading = (self.body.heading * UNITS_PER_RADIAN) as i32 + 0x800;
            let mut chunk = Object::from_template(&data::SNOW_CHUNK, source.step, 1);
            chunk.rotation[1] = heading as i16;
            chunk.position = source.position;
            if let Some(chunk) = self.add_object(chunk) {
                let chunk = &mut self.objects.slots[chunk];
                chunk.velocity[0] = source.velocity[0];
                chunk.velocity[1] = source.velocity[1] - 0x1000;
                chunk.velocity[2] = source.velocity[2];
            }
        }
    }

    /// Snowman: pulses; a fast hit throws it and two copies to the sides.
    fn snowman(&mut self, slot: usize) {
        let object = &mut self.objects.slots[slot];
        Self::pulse(object);
        if object.hit == 0 {
            return;
        }
        if object.hit & 2 == 0 {
            object.behaviour = Some(Behaviour::SnowmanFade);
            return;
        }
        object.radius = 0;
        object.velocity[0] = object.hit_velocity[0] >> 1;
        object.velocity[1] = -0x2_0000;
        object.velocity[2] = object.hit_velocity[1] >> 1;
        object.model += 1;
        object.behaviour = Some(Behaviour::SnowmanFly);
        self.sounds.extend(Sound::effect(3, 0x189, 0));
        let mut source = self.objects.slots[slot].clone();
        source.model += 1;
        for (turn, spread) in [(0i16, -0x300i16), (0x800, 0x300)] {
            let Some(copy) = self.objects.allocate() else {
                continue;
            };
            let mut piece = source.clone();
            piece.rotation[1] = piece.rotation[1].wrapping_add(turn);
            piece.matrix_ready = false;
            let velocity = Mat3q::rotation_y(spread).apply_wide([
                source.velocity[0],
                source.velocity[1],
                source.velocity[2],
            ]);
            piece.velocity[0] = velocity[0];
            piece.velocity[2] = velocity[2];
            self.objects.slots[copy] = piece;
        }
    }

    /// Story balloon: floats and animates; a touch collects it, a marked
    /// step within one step lets it rise away.
    fn story_balloon(&mut self, slot: usize) {
        let scatter = self.objects.story_scatter;
        let object = &mut self.objects.slots[slot];
        if object.hit == 0 {
            let frame = object.count(0);
            object.model = (((frame >> 3) & 3) + 0xf0) as u16;
            object.position[1] =
                object.position[1].wrapping_add(TRIG.sin(Angle(i32::from(frame) << 5)).0 * 2);
            if (scatter - object.step).abs() < 2 {
                object.behaviour = Some(Behaviour::StoryBalloonRise);
            }
            return;
        }
        object.active = 0;
        let kind = BalloonType::from_raw(object.params[0]);
        self.sounds.extend(Sound::effect(3, 0xf9, 0));
        let points = kind
            .and_then(|kind| data::STORY_BALLOON_POINTS.get(kind.index()))
            .copied()
            .unwrap_or(0);
        self.balloon_points += points;
    }

    /// Penguin hit: a slow hit fades it out, a fast hit kicks it.
    fn penguin_hit(&mut self, slot: usize) {
        let object = &mut self.objects.slots[slot];
        if object.hit != 0 {
            if object.hit & 2 == 0 {
                object.behaviour = Some(Behaviour::PenguinFade);
            } else {
                object.radius = 0;
                object.behaviour = Some(Behaviour::PenguinKicked);
            }
        }
    }

    /// Advances the penguin walk frame.
    fn penguin_step(object: &mut Object) {
        let frame = object.params[3];
        object.params[3] += 1;
        let index = usize::try_from((frame >> 1) % 6).unwrap_or(0);
        object.attachment = data::PENGUIN_FRAMES[index] as u16;
    }

    /// Kicked penguin: flies, spins and marks its step.
    fn penguin_kicked(&mut self, slot: usize) {
        let step = self.track.global;
        let object = &mut self.objects.slots[slot];
        if object.hit & 2 != 0 {
            object.hit = 0;
            object.velocity[0] = object.hit_velocity[0];
            object.velocity[1] = -0x2_0000;
            object.velocity[2] = object.hit_velocity[1];
            object.model = 0x105;
            object.attachment = 0x10b;
            let marked = object.step;
            self.objects.story_scatter = marked;
            self.sounds.extend(Sound::effect(3, 0x135, 0));
        }
        let object = &mut self.objects.slots[slot];
        object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
        if object.rest < object.position[1] {
            object.active = 0;
            return;
        }
        object.velocity[1] += 0x1000;
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        object.spin(1, 0x100);
        object.step = step;
    }

    /// Hopping penguin: hops in place; a mark on its step makes it spin.
    fn penguin_hop(&mut self, slot: usize) {
        let scatter = self.objects.story_scatter;
        let object = &mut self.objects.slots[slot];
        if object.hit & 2 != 0 {
            object.radius = 0;
            object.behaviour = Some(Behaviour::PenguinKicked);
            return;
        }
        if object.params[3] < 1 {
            if object.params[3] < 0 {
                object.attachment = 0x10b;
                object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
                object.velocity[1] += 0x1000;
                if object.velocity[1] > 0 && object.params[2] <= object.position[1] {
                    object.position[1] = object.params[2];
                    object.params[3] = 0x10;
                }
            } else if scatter == object.step {
                object.behaviour = Some(Behaviour::PenguinSpin);
                object.params[2] = 0xe;
                object.params[3] = 0;
                self.objects.story_scatter = 0;
            } else {
                object.velocity[1] = -0x8000;
            }
        } else {
            object.attachment = 0x106;
            if object.hit & 1 != 0 {
                object.behaviour = Some(Behaviour::PenguinFade);
                return;
            }
        }
        self.objects.slots[slot].params[3] -= 1;
    }

    /// Falling story tree: fades its color in and falls to its rest height.
    fn story_faller_fall(&mut self, slot: usize) {
        let object = &mut self.objects.slots[slot];
        let frame = object.count(0);
        if frame < 8 {
            object.draw_kind = 1;
            object.draw_param = ((8 - object.counters[0]) as u32).wrapping_mul(0x80);
        } else {
            object.draw_kind = 0;
        }
        object.velocity[1] += 0x1000;
        object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
        if object.rest < object.position[1] {
            object.behaviour = Some(Behaviour::StoryFallerRest);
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
            self.sounds.extend(Sound::effect(channel, id, 0));
        }
    }

    /// Rolling snow lump: rolls, bounces on its rest height with thuds and
    /// waits again unless the rider hit it.
    fn avalanche_roll(&mut self, slot: usize, rng: &mut SmallRng) {
        let player_step = self.track.global;
        let random = rng.random_range(0..0x8000u32) as i16;
        let object = &mut self.objects.slots[slot];
        let left = object.counters[0];
        object.counters[0] -= 1;
        if left == 0 {
            if object.counters[1] == 0 {
                object.radius = 0;
                object.counters[0] = (random & 0x1f) + 8;
                object.behaviour = Some(Behaviour::AvalancheWait);
                object.blink = -1;
            } else {
                object.active = 0;
            }
            return;
        }
        if left < 0x10 {
            object.blink = object.blink.wrapping_add(1);
        }
        let mut thud = false;
        if object.hit != 0 {
            object.hit = 0;
            object.radius = 0;
            object.counters[1] = 1;
            thud = true;
        }
        object.position[0] = object.position[0].wrapping_add(object.velocity[0]);
        object.position[2] = object.position[2].wrapping_add(object.velocity[2]);
        object.position[1] = object.position[1].wrapping_add(object.velocity[1]);
        object.velocity[1] += 0x1000;
        let roll = (-object.velocity[0] >> 0xb) as i16;
        object.spin(2, roll);
        let mut bounce = None;
        if object.rest < object.position[1] {
            object.position[1] = object.rest;
            object.velocity[1] = -object.velocity[1] >> 1;
            if object.count(2) < 3 {
                bounce = Some((7 - (object.step - player_step)) * 0x10);
            }
        }
        if thud {
            self.sounds.extend(Sound::effect(2, 0xf0, 0));
        }
        if let Some(volume) = bounce {
            self.landing_thud(volume);
        }
    }

    /// Plays a landing thud unless a louder thud played in the last 10
    /// frames.
    fn landing_thud(&mut self, volume: i16) {
        let elapsed = i32::from(self.frame) - i32::from(self.objects.thud_frame);
        if self.objects.thud_volume <= volume || elapsed > 10 {
            self.objects.thud_frame = self.frame;
            self.objects.thud_volume = volume;
            self.sounds.extend(Sound::effect(4, 0x1ab, volume as u16));
        }
    }

    /// Falling icicle: falls and spins; waits again unless the rider hit it.
    fn icicle_fall(&mut self, slot: usize, rng: &mut SmallRng) {
        let random = rng.random_range(0..0x8000u32) as i16;
        let object = &mut self.objects.slots[slot];
        let mut hit = false;
        if object.hit != 0 {
            object.hit = 0;
            object.radius = 0;
            object.counters[1] = 1;
            hit = true;
        }
        let left = object.counters[0];
        object.counters[0] -= 1;
        if left == 0 {
            if object.counters[1] == 0 {
                object.hit = 0;
                object.behaviour = Some(Behaviour::IcicleWait);
                object.counters[0] = (random & 0x1f) + 8;
            } else {
                object.active = 0;
            }
        } else if left < 0x10 {
            object.blink = object.blink.wrapping_add(1);
        }
        object.advance();
        let spin = usize::try_from(object.params[3])
            .ok()
            .and_then(|kind| data::ICICLE_SPINS.get(kind))
            .copied()
            .unwrap_or(0);
        object.spin(0, spin);
        if hit {
            self.sounds.extend(Sound::effect(2, 0xf0, 0));
        }
    }

    /// Story sign: a hit marks its step; a fast hit throws it.
    fn story_sign(&mut self, slot: usize) {
        let object = &mut self.objects.slots[slot];
        if object.hit == 0 {
            return;
        }
        let step = object.step;
        if object.hit & 2 == 0 {
            object.behaviour = Some(Behaviour::StorySignFade);
        } else {
            object.velocity[0] = object.hit_velocity[0];
            object.velocity[1] = -0x2_8000;
            object.velocity[2] = object.hit_velocity[1];
            object.radius = 0;
            object.behaviour = Some(Behaviour::StorySignFly);
            self.sounds.extend(Sound::effect(3, 0xf0, 0));
        }
        self.objects.story_scatter = step;
    }
}
