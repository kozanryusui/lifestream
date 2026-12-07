//! Spawns the objects of step event spawns.
//!
//! Gold Saucer records hold a heading, an offset from the step origin and
//! spawner values; Gold Saucer spawners other than the balloon and the prop
//! skip their objects in a time attack. Story records hold a Q12 world
//! position and spawner values.

use super::{
    super::{sound::Sound, SnowboardSim},
    Behaviour, Object,
};
use crate::{
    data,
    tables::{BalloonType, Placement, Spawn, Spawner, Template},
};
use lifestream_fixed::Q12;

/// Returns value `index` of a record, or zero.
fn value<T: Copy + Default>(record: &[T], index: usize) -> T {
    record.get(index).copied().unwrap_or_default()
}

/// Holds the options of a story tree that falls.
struct FallerOptions {
    /// Uses the wide tree model, which hits within `0x60` world units instead of `0x40`.
    wide: bool,
    /// Stands without falling.
    standing: bool,
}

impl From<i32> for FallerOptions {
    /// Decodes the spawn value: bit `0x01` wide, bit `0x02` standing.
    fn from(raw: i32) -> Self {
        Self {
            wide: raw & 0x01 != 0,
            standing: raw & 0x02 != 0,
        }
    }
}

/// Holds the options of an avalanche.
struct AvalancheOptions {
    /// Starts on the other side and moves the other way.
    mirrored: bool,
    /// Moves faster and starts lower.
    fast: bool,
}

impl From<i32> for AvalancheOptions {
    /// Decodes the spawn value: bit `0x01` mirrored, bit `0x02` fast.
    fn from(raw: i32) -> Self {
        Self {
            mirrored: raw & 0x01 != 0,
            fast: raw & 0x02 != 0,
        }
    }
}

impl SnowboardSim {
    /// Returns the origin of a global step in world units.
    pub(crate) fn global_origin(&self, global: i16) -> [i32; 3] {
        for (course, first) in self.run.first_steps.iter().enumerate() {
            let course = course as i16;
            let step = global - first;
            if step >= 0 && step < self.run.len(course) {
                if let Some(placement) = self.run.step(course, step) {
                    return placement.origin;
                }
            }
        }
        [0; 3]
    }

    /// Places a template at a Gold Saucer record: heading and offset from
    /// the step origin.
    fn place(&self, template: &mut Object, global: i16, record: &[i16]) {
        let origin = self.global_origin(global);
        template.rotation[1] = value(record, 0);
        for (axis, origin) in origin.iter().enumerate() {
            template.position[axis] =
                (i32::from(value(record, 1 + axis)) + origin).wrapping_mul(0x1000);
        }
    }

    /// Spawns an object and returns its slot.
    pub(crate) fn add_object(&mut self, object: Object) -> Option<usize> {
        let slot = self.objects.allocate()?;
        self.objects.slots[slot] = object;
        Some(slot)
    }

    /// Returns the object of a template at a step, active.
    fn object(template: &Template, global: i16) -> Object {
        Object::from_template(template, global, 1)
    }

    /// Runs a spawn of a step event.
    pub(crate) fn spawn_object(&mut self, global: i16, spawn: &Spawn) {
        let record: Vec<i32> = match &spawn.placement {
            Placement::None => Vec::new(),
            Placement::Shorts(values) => values.iter().map(|value| i32::from(*value)).collect(),
            Placement::Ints(values) => values.to_vec(),
            Placement::Offset(offset) => {
                let origin = self.global_origin(global);
                (0..3)
                    .map(|axis| (origin[axis] + offset[axis]).wrapping_mul(0x1000))
                    .collect()
            }
        };
        let shorts: Vec<i16> = record.iter().map(|value| *value as i16).collect();
        let [first, second] = spawn.args;
        if self.run.story {
            self.spawn_story(global, &spawn.spawner, first, second, &record);
        } else {
            self.spawn_gold(global, &spawn.spawner, &shorts);
        }
    }

    /// Runs a Gold Saucer spawner.
    fn spawn_gold(&mut self, global: i16, spawner: &Spawner, record: &[i16]) {
        let skip = self.time_attack;
        let kind = value(record, 4);
        match spawner {
            Spawner::Balloon => {
                let boost = BalloonType::from_raw(i32::from(kind)) == Some(BalloonType::Boost);
                if !boost && skip {
                    return;
                }
                let mut object = Self::object(&data::BALLOON, global);
                object.params[0] = i32::from(kind);
                object.draw_param = kind as u32;
                self.place(&mut object, global, record);
                object.position[1] -= 0x80000;
                self.add_object(object);
            }
            Spawner::Prop => {
                let mut object = Self::object(&data::PROP, global);
                object.model = kind as u16;
                object.attachment = value(record, 5) as u16;
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            _ if skip => {}
            Spawner::Bouncer | Spawner::Sign => {
                let (template, base) = if *spawner == Spawner::Bouncer {
                    (&data::BOUNCER, 0xe6)
                } else {
                    (&data::SIGN, 0xb2)
                };
                let mut object = Self::object(template, global);
                object.model = (kind + base) as u16;
                self.place(&mut object, global, record);
                object.rest = object.position[1];
                self.add_object(object);
            }
            Spawner::Crosser | Spawner::Skater => {
                let template = if *spawner == Spawner::Crosser {
                    &data::CROSSER
                } else {
                    &data::SKATER
                };
                let mut object = Object::from_template(template, global, 2);
                self.place(&mut object, global, record);
                object.blink = -1;
                object.counters[0] = i16::from(value(record, 0) & 0x800 == 0);
                self.add_object(object);
            }
            Spawner::Chaser | Spawner::Racer => {
                let template = if *spawner == Spawner::Chaser {
                    &data::CHASER
                } else {
                    &data::RACER
                };
                let mut object = Object::from_template(template, global, 2);
                self.place(&mut object, global, record);
                object.counters[0] = kind;
                object.params[0] = object.position[2] + i32::from(value(record, 5)) * 0x1000;
                object.blink = -1;
                self.add_object(object);
            }
            Spawner::TreeBack | Spawner::TreeFront => {
                let template = if *spawner == Spawner::TreeBack {
                    &data::TREE_BACK
                } else {
                    &data::TREE_FRONT
                };
                let mut object = Self::object(template, global);
                object.model = (kind + 0xae) as u16;
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            Spawner::Breakable => {
                let mut object = Self::object(&data::BREAKABLE, global);
                object.params[0] = i32::from(kind);
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            Spawner::Post | Spawner::Pole => {
                let template = if *spawner == Spawner::Post {
                    &data::POST
                } else {
                    &data::POLE
                };
                let mut object = Self::object(template, global);
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            Spawner::Circler => {
                let mut object = Self::object(&data::CIRCLER, global);
                self.place(&mut object, global, record);
                object.counters[2] = kind;
                object.params[0] = object.position[0];
                object.params[1] = object.position[2];
                object.params[2] = object.position[1] - 0x60000;
                self.add_object(object);
            }
            Spawner::Bobber => {
                let mut object = Self::object(&data::BOBBER, global);
                self.place(&mut object, global, record);
                object.counters[2] = value(record, 6);
                object.params[3] = i32::from(value(record, 5));
                object.params[2] = object.position[1] - i32::from(kind) * 0x1000;
                self.add_object(object);
            }
            Spawner::Flag => {
                let mut object = Self::object(&data::FLAG, global);
                object.params[0] = i32::from(kind);
                object.model = (kind + 0xb2) as u16;
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            Spawner::Faller => {
                let mut object = Self::object(&data::FALLER, global);
                object.behaviour = (value(record, 6) == 0).then_some(Behaviour::FallerWait);
                self.place(&mut object, global, record);
                let variant = value(record, 5);
                object.params[0] = i32::from(variant);
                object.model = if variant != 0 { 0xf1 } else { 0xf6 };
                object.rest = object.position[1];
                object.position[1] -= i32::from(kind) * 0x1000;
                self.add_object(object);
            }
            Spawner::Barrier => {
                let mut object = Self::object(&data::BARRIER, global);
                // A zero size value selects the narrow barrier.
                let narrow = kind == 0;
                (object.model, object.radius) = if narrow { (0xf3, 0xc0) } else { (0xf2, 0x100) };
                self.place(&mut object, global, record);
                self.add_object(object);
            }
            Spawner::Orbiter => self.spawn_orbiter(global, record),
            _ => {}
        }
    }

    /// Spawns an orbiting object and its rider.
    fn spawn_orbiter(&mut self, global: i16, record: &[i16]) {
        let large = value(record, 7) != 0;
        let mut object = Self::object(&data::ORBITER, global);
        if large {
            object.model = 0xe8;
            object.radius = 0xa0;
            object.height = 0x100;
            object.split = 0xe0;
        } else {
            object.model = 0xe9;
            object.radius = 0x60;
            object.height = 0xc0;
            object.split = 0xa0;
        }
        self.place(&mut object, global, record);
        let lift = if large { 0x80 } else { 0x40 } * 0x1000;
        object.position[1] -= lift;
        let mut rider = Self::object(&data::ORBITER_RIDER, global);
        rider.position[1] = object.position[1] - lift;
        rider.rotation[1] = value(record, 0);
        object.params[1] = i32::from(value(record, 5));
        object.params[2] = i32::from(value(record, 6));
        object.counters[1] = value(record, 4);
        let Some(slot) = self.add_object(object) else {
            return;
        };
        let rider = self.add_object(rider).map_or(-1, |slot| slot as i32);
        self.objects.slots[slot].params[0] = rider;
    }

    /// Runs a story spawner.
    fn spawn_story(
        &mut self,
        global: i16,
        spawner: &Spawner,
        first: i32,
        second: i32,
        record: &[i32],
    ) {
        let position = [value(record, 0), value(record, 1), value(record, 2)];
        let at = |template: &Template| {
            let mut object = Self::object(template, global);
            object.position = position;
            object
        };
        let object = match spawner {
            Spawner::StoryFaller => {
                let options = FallerOptions::from(second);
                let mut object = at(&data::STORY_FALLER);
                object.behaviour = (!options.standing).then_some(Behaviour::StoryFallerWait);
                object.model = if options.wide { 0x10d } else { 0x10c };
                object.rotation[1] = first as i16;
                object.position[1] = position[1] - value(record, 3);
                object.rest = position[1] + 0x20000;
                // The fallen tree hits within this radius.
                object.params[0] = if options.wide { 0x60 } else { 0x40 };
                object
            }
            Spawner::StoryPost => {
                let mut object = at(&data::STORY_POST);
                object.rotation[1] = 0x238;
                object
            }
            Spawner::StoryMarker => {
                let mut object = at(&data::STORY_MARKER);
                object.model = (first + 0x101) as u16;
                object.rotation[1] = 0xe00;
                object
            }
            Spawner::Snowman => {
                let mut object = at(&data::SNOWMAN);
                object.model = (second * 3 + 0xf8) as u16;
                object.rotation[1] = first as i16;
                object.rest = position[1] + 0x400000;
                object
            }
            Spawner::StorySign => {
                let mut object = at(&data::STORY_SIGN);
                object.model = (second + 0xea) as u16;
                object.rotation[1] = first as i16;
                object.behaviour = Some(if second == 2 {
                    Behaviour::StorySignHop
                } else {
                    Behaviour::StorySignStand
                });
                object.rest = position[1];
                object
            }
            Spawner::Icicle => {
                let kind = usize::try_from(first).unwrap_or(0).min(3);
                // The record sets the drop start; the icicle appears there
                // when it drops.
                let mut object = Self::object(&data::ICICLE, global);
                object.rotation[1] = data::ICICLE_TURNS[kind];
                object.params = [position[0], position[1] - 0x80000, position[2], kind as i32];
                let velocity = data::ICICLE_VELOCITIES[kind];
                object.velocity = [velocity[0], velocity[1], velocity[2], 0];
                object.blink = -1;
                object
            }
            Spawner::Bush => {
                let mut object = at(&data::BUSH);
                object.model = second as u16;
                object.rotation[1] = first as i16;
                object.rest = position[1] + 0x400000;
                object
            }
            Spawner::StoryBalloon => {
                let mut object = at(&data::STORY_BALLOON);
                object.params[0] = second;
                object.model = 0xf0;
                object.draw_param = second as u32;
                object.rotation[1] = first as i16;
                object.position[1] = position[1] - 0x80000;
                object
            }
            Spawner::Avalanche => {
                let options = AvalancheOptions::from(second);
                let offset = if options.mirrored { -0xc0 } else { 0xc0 } * 0x1000;
                let mut object = Self::object(&data::AVALANCHE, global);
                object.rotation[1] = first as i16;
                object.params[0] = position[0] + offset;
                object.params[1] = position[1] - 0x400000;
                object.params[2] = position[2] + offset;
                object.rest = position[1] - 0x80000;
                object.params[3] = if options.fast { 0x68 } else { 0x90 };
                let speed = data::AVALANCHE_SPEEDS
                    .get(usize::from(options.mirrored) | usize::from(options.fast) << 1)
                    .copied()
                    .map_or(0, i32::from);
                object.velocity[0] = Q12::from_int(speed).0;
                object.velocity[2] = Q12::from_int(speed).0;
                object.blink = -1;
                object
            }
            Spawner::PenguinWait | Spawner::Penguin => {
                let waits = *spawner == Spawner::PenguinWait;
                let mut object = at(if waits {
                    &data::PENGUIN_WAIT
                } else {
                    &data::PENGUIN
                });
                object.rotation[1] = first as i16;
                object.rest = position[1] + 0x600000;
                object.params[0] = value(record, 3);
                object.params[1] = value(record, 4);
                object.velocity[0] = value(record, 5);
                object.velocity[2] = value(record, 6);
                if !waits {
                    object.velocity[3] = value(record, 7);
                }
                object
            }
            Spawner::StoryProp => {
                let mut object = at(&data::STORY_PROP);
                object.model = data::STORY_PROP_MODELS
                    .get(usize::try_from(second).unwrap_or(0))
                    .copied()
                    .unwrap_or(0) as u16;
                object.rotation[1] = first as i16;
                object
            }
            Spawner::StoryFlag | Spawner::StoryPole => {
                let (template, base) = if *spawner == Spawner::StoryFlag {
                    (&data::STORY_FLAG, 0xea)
                } else {
                    (&data::STORY_POLE, 0xed)
                };
                let mut object = at(template);
                object.model = (second + base) as u16;
                object.rotation[1] = first as i16;
                object
            }
            Spawner::StoryBreakable => {
                let mut object = at(&data::STORY_BREAKABLE);
                object.rotation[1] = first as i16;
                object
            }
            Spawner::TreeRow => {
                self.spawn_tree_row(global);
                return;
            }
            Spawner::Sound => {
                self.sounds
                    .extend(Sound::effect(first as u8, second as u16, 0));
                return;
            }
            _ => return,
        };
        self.add_object(object);
    }

    /// Spawns the four trees of a tree row at the step's row offsets plus a
    /// rotating offset.
    fn spawn_tree_row(&mut self, global: i16) {
        let origin = self.global_origin(global);
        let rows = data::TREE_ROWS[usize::try_from(global & 3).unwrap_or(0)];
        for (index, row) in rows.iter().enumerate() {
            let offset = i32::from(data::TREE_ROW_OFFSETS[self.objects.tree_row]);
            let mut object = Self::object(&data::STORY_TREE, global);
            object.model = 0xe7;
            // The rows alternate the headings `0xd80` and `0xe80`.
            object.rotation[1] = if index % 2 == 0 { 0xd80 } else { 0xe80 };
            object.position = [
                (origin[0] + i32::from(row[0]) + offset).wrapping_mul(0x1000),
                (origin[1] + i32::from(row[1])).wrapping_mul(0x1000),
                (origin[2] + i32::from(row[2]) + offset).wrapping_mul(0x1000),
            ];
            self.add_object(object);
            self.objects.tree_row = (self.objects.tree_row + 1) & 3;
        }
    }
}
