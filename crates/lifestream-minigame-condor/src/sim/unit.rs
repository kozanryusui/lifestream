//! Holds the unit slots and their start, animation and path steps.
//!
//! The battle keeps 70 slots: player units, enemies, projectiles and
//! effects, shop models and selection markers (see [`SlotRange`]). A slot
//! carries the fields of every kind of unit; projectiles reuse some of them
//! with their own meaning, noted at each field.
//!
//! # Coordinate space
//!
//! [`Unit::position`] holds map pixels with Y pointing down;
//! [`Unit::walk`] holds walk coordinates, map pixels minus `(0x100, 0x200)`,
//! with the depth (the focal length) as Z.

use super::{
    geometry::{self, line_step, step_to_angle},
    CondorSim,
};

use lifestream_formats::minigame::condor::{SpawnRecord, TargetMode, UnitClass, UnitKind};
use rand::{rngs::SmallRng, RngExt};

/// Unit slots: players `0..20`, enemies `20..40`, projectiles `40..69`.
pub(crate) const SLOT_COUNT: usize = 70;
/// Map height in pixels; spawn positions count Y up from it.
pub(crate) const MAP_HEIGHT: i16 = 0x400;
/// Offset of walk coordinates from map pixels.
pub(crate) const WALK_OFFSET: [i16; 2] = [0x100, 0x200];

/// Unit flag: the slot is in use.
pub(crate) const ACTIVE: u16 = 1;
/// Unit flag: the unit fights a melee partner.
pub(crate) const ENGAGED: u16 = 4;
/// Unit flag: the unit is stunned by a hit.
pub(crate) const STUNNED: u16 = 0x10;
/// Unit flag: the unit slides along a walkmesh border.
pub(crate) const SLIDING: u16 = 0x20;
/// Unit flag: a repair is pending.
pub(crate) const REPAIR: u16 = 0x40;

/// Names the slot ranges.
pub(crate) enum SlotRange {
    /// Player units, `0..20`.
    Players,
    /// Enemies, `20..40`.
    Enemies,
    /// Projectiles and effects, `40..69`.
    Projectiles,
}

impl SlotRange {
    /// Returns the slots of the range.
    pub(crate) fn slots(&self) -> std::ops::Range<usize> {
        match self {
            Self::Players => 0..20,
            Self::Enemies => 20..40,
            Self::Projectiles => 40..69,
        }
    }
}

/// Selects the order or action state of a unit's class behaviour.
///
/// Each class uses its own states; the raw values overlap between classes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum UnitState {
    /// Player walker, raw `0`: stop order; idle animation.
    #[default]
    Stop,
    /// Player walker, raw `1`: move order; walk animation.
    Move,
    /// Player walker, raw `3`: follows the order target to attack it.
    Attack,
    /// Repairer, raw `4`: repairs its order target in contact.
    Repairing,
    /// Player walker, raw `5`: follows the order target to repair it.
    Repair,
    /// Worker, raw `10`: plays the work animation and places a bomb.
    PlaceBomb,
    /// Thrower, raw `0`: waits until the next throw.
    Reload,
    /// Thrower, raw `2`: plays the attack animation and throws.
    Throw,
    /// Thrower, raw `4`: plays the recover animation after the shot lands.
    Recover,
    /// Enemy, raw `0`: switches to [`UnitState::EnemyWalk`] on the next tick.
    EnemyStart,
    /// Enemy, raw `1`: walks its path and scans for targets.
    EnemyWalk,
    /// Enemy, raw `3`: follows its target.
    EnemyChase,
}

impl UnitState {
    /// Returns the idle state of a class: stop, reload or enemy start.
    pub(crate) fn idle(class: &UnitClass) -> Self {
        match class {
            UnitClass::Stoner | UnitClass::Catapult => Self::Reload,
            UnitClass::Enemy => Self::EnemyStart,
            _ => Self::Stop,
        }
    }
}

/// Names the step of a melee exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum MeleeStep {
    /// Step 0: waits for the partner.
    #[default]
    Wait,
    /// Step 1: starts the swing.
    Swing,
    /// Step 2: plays the swing animation.
    SwingAnimation,
    /// Step 3: shows the damage and starts the hit reaction of the target.
    Strike,
    /// Step 4: plays the hit reaction of the target.
    Reaction,
    /// Step 5: subtracts the damage and ends the exchange.
    Finish,
}

/// Holds a unit slot.
#[derive(Debug, Clone, Default)]
pub(crate) struct Unit {
    /// Flags: [`ACTIVE`], [`ENGAGED`], [`STUNNED`], [`SLIDING`], [`REPAIR`].
    pub flags: u16,
    /// Order or action state of the class behaviour.
    pub state: UnitState,
    /// Request bits of the class behaviour; bit `0x80` marks a shot in
    /// flight.
    pub requests: u8,
    /// Death counter: `0` alive, `0xff` died, then counts down to `0`.
    pub death: u8,
    /// Unit type.
    pub kind: UnitKind,
    /// Slot index at start.
    pub slot: u16,
    /// Walkmesh triangle.
    pub triangle: u16,
    /// Spawn time of the record in seconds.
    pub spawn_time: u16,
    /// Price in gil; thrown stones keep their arc speed here.
    pub price: i16,
    /// HP; projectiles keep their lifetime here.
    pub hp: u8,
    /// Maximum HP.
    pub max_hp: u8,
    /// Attack value from the unit type; damage is a percentage of it.
    pub attack: u8,
    /// Behaviour class.
    pub class: UnitClass,
    /// Range in pixels; turned shooters keep their throw distance here.
    pub range: u8,
    /// Size in 16 pixel units.
    pub size: u8,
    /// Copied type value.
    pub unknown: u8,
    /// Action timer; drops by the speed each tick.
    pub timer: u16,
    /// Action period.
    pub period: u16,
    /// Stun ticks.
    pub stun: u16,
    /// Retarget wait of the enemy walker.
    pub retarget: u16,
    /// Enemy target mode.
    pub target_mode: TargetMode,
    /// Serial number of the type.
    pub serial: u8,
    /// Contact box width in pixels.
    pub width: u8,
    /// Contact box depth in pixels.
    pub depth: u8,
    /// Path word: path id in the high byte, node in the low byte; bit `0x80`
    /// marks a placed bomb of a worker.
    pub path: u16,
    /// Destination in map pixels; `(0, 0)` for none.
    pub destination: [u16; 2],
    /// Animation id.
    pub animation: u8,
    /// Model frame.
    pub frame: u8,
    /// Ticks until the next animation step; `0xff` holds.
    pub frame_ticks: u8,
    /// Step of the melee exchange that the unit runs.
    pub melee_step: MeleeStep,
    /// Melee cooldown, or the slot of the shot in flight.
    pub cooldown: u8,
    /// Animation script: unit type and animation.
    pub script: Option<(usize, usize)>,
    /// Next step of the animation script.
    pub script_step: usize,
    /// Heading, `0x1000` per turn.
    pub heading: u16,
    /// Drawn heading.
    pub draw_heading: u16,
    /// Flash pulse `0..=0x1ff`; bit `0x200` counts down.
    pub pulse: u16,
    /// Movement fractions of X and Y.
    pub fraction: [u8; 2],
    /// Wait after an attack.
    pub attack_wait: u8,
    /// Wait while idle.
    pub idle_wait: u8,
    /// Wait of the class behaviour.
    pub wait: u16,
    /// Order target slot; `0xff` for none.
    pub order_target: u8,
    /// Melee partner slot, or the owner of a projectile; `0xff` for none.
    pub melee_target: u8,
    /// Damage row: the type, or the owner type of a projectile.
    pub damage_row: u8,
    /// Slot of the attack effect of a melee attack; `None` for none.
    pub effect: Option<usize>,
    /// Map position in pixels and depth.
    pub position: [i16; 3],
    /// Walk position and depth.
    pub walk: [i16; 3],
    /// Step vector in 1/256 pixels per tick.
    pub step: [i16; 3],
    /// Model rotation about X, Y and Z.
    pub rotation: [i16; 3],
    /// Model scale in Q12 per axis.
    pub scale: [i32; 3],
}

impl Unit {
    /// Returns whether the slot is in use.
    pub(crate) fn active(&self) -> bool {
        self.flags != 0
    }

    /// Returns whether the unit is an enemy type.
    pub(crate) fn enemy(&self) -> bool {
        self.kind.is_enemy()
    }

    /// Returns whether the class fights in melee: every class that walks.
    pub(crate) fn melee(&self) -> bool {
        matches!(
            self.class,
            UnitClass::Melee
                | UnitClass::Gunner
                | UnitClass::Repairer
                | UnitClass::Worker
                | UnitClass::Enemy
        )
    }

    /// Returns the map position of X and Y as `i32`.
    pub(crate) fn map(&self) -> [i32; 2] {
        [i32::from(self.position[0]), i32::from(self.position[1])]
    }
}

/// Holds the start values of a unit: type, map position (Y counted up), path
/// and record values.
pub(crate) struct Spawn {
    /// Unit type.
    pub kind: UnitKind,
    /// Map X and Y counted up from the map bottom.
    pub position: [i16; 2],
    /// Path id.
    pub path: u8,
    /// Spawn time.
    pub time: u16,
    /// Enemy target mode.
    pub target_mode: TargetMode,
}

impl Spawn {
    /// Returns the start values of a record; its position counts in 16 pixel
    /// units.
    pub(crate) fn from_record(record: &SpawnRecord) -> Self {
        Self {
            kind: record.unit_type,
            position: [i16::from(record.x) << 4, i16::from(record.y) << 4],
            path: record.path,
            time: record.time,
            target_mode: record.target_mode,
        }
    }

    /// Returns start values of a type at a position without a record.
    pub(crate) fn at(kind: UnitKind, position: [i16; 2]) -> Self {
        Self {
            kind,
            position,
            path: 0,
            time: 0,
            target_mode: TargetMode::NoTarget,
        }
    }
}

impl CondorSim {
    /// Returns the first free slot of `slots`.
    pub(crate) fn free_slot(&self, slots: std::ops::Range<usize>) -> Option<usize> {
        slots
            .into_iter()
            .find(|slot| self.units.get(*slot).is_some_and(|unit| !unit.active()))
    }

    /// Starts a unit in `slot`; returns `false` when a unit slot (below 40,
    /// or `placed`) finds no free spot or no walkmesh triangle.
    pub(crate) fn init_unit(
        &mut self,
        slot: usize,
        spawn: &Spawn,
        placed: bool,
        rng: &mut SmallRng,
    ) -> bool {
        let Some(kind) = self.tables.unit_types.get(spawn.kind.index()).cloned() else {
            return false;
        };
        let focal = self.focal;
        let mut unit = Unit {
            position: [
                spawn.position[0],
                MAP_HEIGHT.wrapping_sub(spawn.position[1]),
                focal,
            ],
            walk: [
                spawn.position[0].wrapping_sub(WALK_OFFSET[0]),
                WALK_OFFSET[1].wrapping_sub(spawn.position[1]),
                focal,
            ],
            width: kind.width,
            depth: kind.depth,
            ..Unit::default()
        };
        if slot < 40 || placed {
            if self.count_overlaps(&unit, 0..39) != 0 {
                return false;
            }
            let Some(triangle) = geometry::find_triangle(&self.walkmesh, walk(&unit)) else {
                return false;
            };
            unit.triangle = triangle as u16;
            self.set_tilt(&mut unit);
        }
        let scale = focal as i32 / i32::from(self.depth_divisor);
        unit.scale = [scale; 3];
        unit.flags = ACTIVE;
        unit.slot = slot as u16;
        unit.kind = spawn.kind;
        unit.spawn_time = spawn.time;
        unit.price = if slot < 20 { kind.price as i16 } else { 0 };
        unit.hp = kind.hp;
        unit.max_hp = kind.hp;
        unit.attack = kind.attack;
        unit.state = UnitState::idle(&kind.class);
        unit.class = kind.class;
        unit.range = kind.range << 4;
        unit.size = kind.size;
        unit.unknown = kind.unknown;
        unit.timer = u16::from(kind.period) + 1 + slot as u16;
        unit.period = u16::from(kind.period);
        unit.target_mode = spawn.target_mode;
        unit.serial = self.serials.get(spawn.kind.index()).copied().unwrap_or(1);
        unit.path = u16::from(spawn.path) << 8;
        unit.pulse = (rng.random_range(0..=0x7fff_i32) & 0x3ff) as u16;
        unit.attack_wait = kind.attack_wait;
        unit.idle_wait = kind.idle_wait;
        unit.wait = u16::from(kind.idle_wait);
        unit.order_target = 0xff;
        unit.melee_target = 0xff;
        unit.damage_row = spawn.kind.index() as u8;
        self.start_animation(&mut unit);
        unit.frame_ticks = unit.frame_ticks.wrapping_add((slot & 7) as u8);
        self.next_path_node(&mut unit);
        if unit.destination[0] as i16 == unit.position[0]
            && unit.destination[1] as i16 == unit.position[1]
        {
            self.next_path_node(&mut unit);
        }
        if let Some(target) = self.units.get_mut(slot) {
            *target = unit;
        }
        true
    }

    /// Copies the tilt of the unit's triangle into its model rotation.
    pub(crate) fn set_tilt(&self, unit: &mut Unit) {
        if let Some(triangle) = self.walkmesh.get(usize::from(unit.triangle)) {
            unit.rotation[0] = triangle.tilt[0];
            unit.rotation[2] = triangle.tilt[1];
        }
        unit.walk[2] = self.focal;
    }

    /// Sets the next path destination of a unit.
    ///
    /// Player units stop and face +Y. Enemies take the next node of their
    /// path; at the path end they stop walking and face up.
    pub(crate) fn next_path_node(&self, unit: &mut Unit) {
        unit.fraction = [0; 2];
        unit.step = [0; 3];
        if !unit.enemy() {
            unit.step[1] = 0x100;
            unit.destination = [0; 2];
            unit.path = 0;
            unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
        } else {
            let path = self.tables.paths.get(usize::from(unit.path >> 8));
            match path.and_then(|nodes| nodes.get(usize::from(unit.path & 0xff))) {
                None => {
                    unit.requests &= !1;
                    unit.heading = 0x800;
                }
                Some(node) => {
                    unit.path = unit.path.wrapping_add(1);
                    unit.destination = [node.position[0] as u16, node.position[1] as u16];
                    let step = line_step(
                        unit.map(),
                        [i32::from(node.position[0]), i32::from(node.position[1])],
                    );
                    unit.step = [step[0] as i16, step[1] as i16, 0];
                    unit.heading = step_to_angle([unit.step[0], unit.step[1]]);
                }
            }
        }
        unit.pulse = 0;
        unit.draw_heading = 0;
    }

    /// Starts the animation of [`Unit::animation`] from its first step and
    /// clears the melee step and cooldown.
    ///
    /// Returns the word of the first step, `0` when the script ends at once.
    pub(crate) fn start_animation(&self, unit: &mut Unit) -> u16 {
        unit.frame = 0;
        unit.script_step = 0;
        unit.frame_ticks = 0;
        unit.melee_step = MeleeStep::Wait;
        unit.cooldown = 0;
        unit.script = Some((unit.kind.index(), usize::from(unit.animation)));
        self.step_animation(unit)
    }

    /// Runs the next animation step: sets the frame and its ticks.
    ///
    /// Returns the step word; bit `0x80` marks a pulse step. At the end of a
    /// holding script the frame ticks become `0xff` and the result is `0`.
    pub(crate) fn step_animation(&self, unit: &mut Unit) -> u16 {
        let script = unit.script.and_then(|(kind, animation)| {
            self.tables
                .animations
                .get(kind)
                .and_then(|scripts| scripts.get(animation))
                .and_then(Option::as_ref)
        });
        let Some(script) = script else {
            unit.frame_ticks = 0xff;
            return 0;
        };
        if unit.script_step >= script.steps.len() && script.looping {
            unit.script_step = 0;
        }
        let Some(step) = script.steps.get(unit.script_step) else {
            unit.frame_ticks = 0xff;
            return 0;
        };
        unit.frame = step.frame;
        unit.frame_ticks = step.ticks;
        unit.script_step += 1;
        let low = if step.pulse {
            0x80
        } else {
            u16::from(step.frame)
        };
        u16::from(step.ticks) << 8 | low
    }

    /// Advances the serial number of a unit's type: the unit takes the
    /// current number and the type counts on, wrapping from `99` to `1`.
    pub(crate) fn assign_serial(&mut self, slot: usize) {
        let Some(kind) = self.units.get(slot).map(|unit| unit.kind.index()) else {
            return;
        };
        let Some(serial) = self.serials.get_mut(kind) else {
            return;
        };
        let current = *serial;
        *serial = if current.wrapping_add(1) > 99 {
            1
        } else {
            current + 1
        };
        if let Some(unit) = self.units.get_mut(slot) {
            unit.serial = current;
        }
    }
}

/// Returns the walk position of X and Y.
pub(crate) fn walk(unit: &Unit) -> [i32; 2] {
    [i32::from(unit.walk[0]), i32::from(unit.walk[1])]
}
