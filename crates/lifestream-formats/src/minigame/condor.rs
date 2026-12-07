//! Parses the Fort Condor tables from `data.bin`, `camera.bin`, `id.bin`
//! and `vert.bin`.
//!
//! `data.bin` starts with `u16` byte offsets of its sections:
//!
//! | Offset | Section |
//! | --- | --- |
//! | `+0x00` | Unit types, [`UnitType`], 32 bytes each |
//! | `+0x04` | Path offsets, one `u16` per path |
//! | `+0x06` | Animation offsets, 8 `u16` per unit type |
//! | `+0x08` | Start units, [`SpawnRecord`] list |
//! | `+0x0a..=+0x16` | Wave lists of battles `0..=6` |
//! | `+0x18` | Damage table, 20 by 20 percentages |
//! | `+0x1c` | Repair amount (a value, not an offset) |
//!
//! `vert.bin` holds the walkmesh triangles, `0x4c` bytes each; the first
//! `u16` of `id.bin` is their count. `camera.bin` holds the camera matrix,
//! translation and focal length.
//!
//! # Coordinate space
//!
//! Map positions are pixels of the 512 by 1024 battlefield image with Y
//! pointing down. Walk positions are map positions minus `(0x100, 0x200)`.
//! Records store Y counted up from the bottom in 16 pixel units; the
//! accessors return map pixels.

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::Cursor;

/// Unit type records.
pub const UNIT_TYPE_COUNT: usize = 30;
/// Rows and columns of the damage table.
pub const DAMAGE_TYPES: usize = 20;
/// Animations per unit type.
pub const ANIMATIONS_PER_TYPE: usize = 8;
/// Battles with a wave list.
pub const BATTLE_COUNT: usize = 7;
/// Bytes of a walkmesh triangle.
const TRIANGLE_SIZE: usize = 0x4c;
/// Bytes of a unit type record.
const UNIT_TYPE_SIZE: usize = 0x20;
/// Map height in pixels; records store Y counted up from it.
const MAP_HEIGHT: i16 = 0x400;
/// Type byte that ends a spawn list.
const LIST_END: u8 = 0xff;
/// Low byte that marks a missing animation or the end of a path.
const NONE_BYTE: u16 = 0xff;
/// Animation word that ends a script.
const SCRIPT_END: u16 = 0xffff;
/// Animation word that restarts a script.
const SCRIPT_LOOP: u16 = 0xfffe;

/// Identifies a unit type; the value indexes [`CondorData::unit_types`].
///
/// Names come from the unit name sheet `emes01.tex`. Type records without a
/// variant hold placeholder names (`ダミー`) and no data or code refers to them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum UnitKind {
    /// Type `0x00`: the fort itself.
    #[default]
    Fort = 0x00,
    /// Type `0x01`: Fighter.
    Fighter = 0x01,
    /// Type `0x02`: Attacker.
    Attacker = 0x02,
    /// Type `0x03`: Defender.
    Defender = 0x03,
    /// Type `0x04`: Shooter.
    Shooter = 0x04,
    /// Type `0x05`: Stoner, throws a stone.
    Stoner = 0x05,
    /// Type `0x06`: Tristoner, throws a stone and two side stones.
    Tristoner = 0x06,
    /// Type `0x07`: Catapult.
    Catapult = 0x07,
    /// Type `0x08`: Fire Catapult, throws a fireball.
    FireCatapult = 0x08,
    /// Type `0x0b`: bomb that a Worker places.
    Bomb = 0x0b,
    /// Type `0x0c`: Repairer.
    Repairer = 0x0c,
    /// Type `0x0d`: Worker, places bombs.
    Worker = 0x0d,
    /// Type `0x10`: Commander; its defeat wins the battle.
    Commander = 0x10,
    /// Type `0x11`: Wyvern, prefers Defenders.
    Wyvern = 0x11,
    /// Type `0x12`: Beast, prefers Shooters.
    Beast = 0x12,
    /// Type `0x13`: Barbarian, shoots and prefers Attackers.
    Barbarian = 0x13,
    /// Type `0x18`: stone or fireball in flight.
    Shot = 0x18,
    /// Type `0x1a`: placement cursor marker.
    CursorMarker = 0x1a,
    /// Type `0x1b`: range and facing marker.
    RangeMarker = 0x1b,
}

impl UnitKind {
    /// Lists the kinds in type order.
    pub const ALL: [Self; 19] = [
        Self::Fort,
        Self::Fighter,
        Self::Attacker,
        Self::Defender,
        Self::Shooter,
        Self::Stoner,
        Self::Tristoner,
        Self::Catapult,
        Self::FireCatapult,
        Self::Bomb,
        Self::Repairer,
        Self::Worker,
        Self::Commander,
        Self::Wyvern,
        Self::Beast,
        Self::Barbarian,
        Self::Shot,
        Self::CursorMarker,
        Self::RangeMarker,
    ];

    /// Returns the type index into [`CondorData::unit_types`] and the tables per type.
    pub fn index(&self) -> usize {
        *self as usize
    }

    /// Reports whether the kind fights for the enemy side.
    pub fn is_enemy(&self) -> bool {
        matches!(
            self,
            Self::Commander | Self::Wyvern | Self::Beast | Self::Barbarian
        )
    }
}

impl TryFrom<u8> for UnitKind {
    type Error = anyhow::Error;

    /// Decodes a type byte of a spawn record.
    fn try_from(raw: u8) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.index() == usize::from(raw))
            .with_context(|| format!("Fort Condor unit type {raw:#04x} has no use"))
    }
}

/// Selects the behaviour of a unit type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, BinRead)]
#[br(repr = u8)]
pub enum UnitClass {
    /// Class 0: the fort; no behaviour.
    #[default]
    Fort = 0,
    /// Class 1: walks to its orders and fights in melee.
    Melee = 1,
    /// Class 2: shoots in range, else fights as [`UnitClass::Melee`].
    Gunner = 2,
    /// Class 3: stationary thrower of the Stoner types and of shots.
    Stoner = 3,
    /// Class 4: stationary thrower of the Catapult types; behaves as [`UnitClass::Stoner`].
    Catapult = 4,
    /// Class 5: repairs the fort and units, else fights as [`UnitClass::Melee`].
    Repairer = 5,
    /// Class 6: places bombs, else fights as [`UnitClass::Melee`].
    Worker = 6,
    /// Class 7: enemy that walks its path.
    Enemy = 7,
    /// Class 8: bomb; no behaviour.
    Bomb = 8,
}

impl UnitClass {
    /// Reports whether the class throws from a fixed place.
    pub fn throws(&self) -> bool {
        matches!(self, Self::Stoner | Self::Catapult)
    }
}

/// Selects how an enemy picks its target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, BinRead)]
#[br(repr = u8)]
pub enum TargetMode {
    /// Mode 0: never picks a target.
    #[default]
    NoTarget = 0,
    /// Mode 1: the nearest unit in sight.
    Nearest = 1,
    /// Mode 2: the most damaged unit in sight, else the nearest.
    Weakest = 2,
    /// Mode 3: the most damaged unit of the preferred type, else as [`TargetMode::Weakest`].
    Preferred = 3,
    /// Mode 4: engages; the last enemy alive retreats and stops targeting.
    LastStandRetreat = 4,
}

/// Holds the tables of `data.bin`.
#[derive(Debug, Clone)]
pub struct CondorData {
    /// Unit types by type id.
    pub unit_types: Vec<UnitType>,
    /// Damage percentage by attacker type (row) and target type (column).
    pub damage: [[u8; DAMAGE_TYPES]; DAMAGE_TYPES],
    /// Paths by path id; enemies follow them node by node.
    pub paths: Vec<Vec<PathNode>>,
    /// Animation scripts by unit type and animation id.
    pub animations: Vec<[Option<Animation>; ANIMATIONS_PER_TYPE]>,
    /// Player units of the battle setup without preparation.
    pub start_units: Vec<SpawnRecord>,
    /// Enemy waves by battle, in spawn order.
    pub waves: [Vec<SpawnRecord>; BATTLE_COUNT],
    /// HP a repair adds.
    pub repair_amount: u16,
}

/// Holds a unit type record.
#[derive(Debug, Clone, BinRead)]
#[br(little)]
pub struct UnitType {
    /// Price in gil.
    pub price: u16,
    /// Starting HP of a unit of this type.
    pub hp: u8,
    /// Attack value; damage is a percentage of it.
    #[br(pad_before = 2)]
    pub attack: u8,
    /// Behaviour class.
    pub class: UnitClass,
    /// Range in 16 pixel units.
    pub range: u8,
    /// Size in 16 pixel units.
    #[br(pad_before = 2)]
    pub size: u8,
    /// Value the module copies into the unit without reading it again.
    pub unknown: u8,
    /// Action period in ticks.
    pub period: u8,
    /// Contact box width in pixels.
    pub width: u8,
    /// Contact box depth in pixels.
    pub depth: u8,
    /// Wait after an attack in ticks.
    pub attack_wait: u8,
    /// Wait while idle in ticks.
    pub idle_wait: u8,
}

/// Holds a start or wave record.
#[derive(Debug, Clone, BinRead)]
#[br(little)]
pub struct SpawnRecord {
    /// Kind of the unit that the record spawns.
    #[br(try_map = |raw: u8| UnitKind::try_from(raw))]
    pub unit_type: UnitKind,
    /// X in 16 pixel units.
    pub x: u8,
    /// Y in 16 pixel units counted up from the map bottom.
    pub y: u8,
    /// Path id.
    pub path: u8,
    /// Spawn time in seconds of the battle clock.
    pub time: u16,
    /// Enemy target mode; player start records use [`TargetMode::NoTarget`].
    pub target_mode: TargetMode,
    /// Padding.
    _pad: u8,
}

impl SpawnRecord {
    /// Returns the map position in pixels.
    pub fn position(&self) -> [i16; 2] {
        [
            i16::from(self.x) << 4,
            MAP_HEIGHT - (i16::from(self.y) << 4),
        ]
    }
}

/// Holds a path node.
#[derive(Debug, Clone, Copy)]
pub struct PathNode {
    /// Map position in pixels.
    pub position: [i16; 2],
}

/// Holds an animation script.
#[derive(Debug, Clone)]
pub struct Animation {
    /// Steps in order; an empty script holds frame `0`.
    pub steps: Vec<AnimationStep>,
    /// Whether the script restarts after the last step; otherwise it holds.
    pub looping: bool,
}

/// Holds an animation step.
#[derive(Debug, Clone, Copy)]
pub struct AnimationStep {
    /// Model frame index of the unit type; `0` when [`Self::pulse`] is set.
    pub frame: u8,
    /// Whether the step pulses the unit flash instead of showing a frame.
    pub pulse: bool,
    /// Duration in ticks.
    pub ticks: u8,
}

/// Holds the walkmesh of `vert.bin`.
#[derive(Debug, Clone)]
pub struct CondorWalkmesh {
    /// Triangles; their indices are the neighbor references.
    pub triangles: Vec<WalkTriangle>,
}

/// Holds a walkmesh triangle.
#[derive(Debug, Clone, BinRead)]
#[br(little)]
pub struct WalkTriangle {
    /// Neighbor triangle across each edge; `-1` at the border.
    #[br(pad_before = 0x20)]
    pub neighbors: [i16; 3],
    /// Corners in walk coordinates: X and Y, 8 bytes apart.
    #[br(pad_before = 2, map = |corners: [[i16; 4]; 3]| corners.map(|[x, y, _, _]| [x, y]))]
    pub corners: [[i16; 2]; 3],
    /// Bounds: minimum X, maximum X, minimum Y and maximum Y in walk
    /// coordinates plus `0x4000`.
    pub bounds: [i16; 4],
    /// Model tilt about X and Z (`0x1000` per turn) of units on the triangle.
    pub tilt: [i16; 2],
}

/// Holds the camera of `camera.bin`.
#[derive(Debug, Clone, BinRead)]
#[br(little)]
pub struct CondorCamera {
    /// Rotation matrix in Q12, row order.
    pub rotation: [i16; 9],
    /// Camera translation X, Y and Z, stored after the rotation matrix.
    #[br(pad_before = 2)]
    pub translation: [i32; 3],
    /// Focal length in pixels.
    #[br(pad_before = 4)]
    pub focal_length: i16,
}

/// Raw offsets of the `data.bin` header.
#[derive(BinRead)]
#[br(little)]
struct Header {
    unit_types: u16,
    /// Not read.
    _unused: u16,
    /// Path offsets.
    paths: u16,
    /// Animation offsets.
    animations: u16,
    start_units: u16,
    /// Wave lists.
    waves: [u16; BATTLE_COUNT],
    /// Damage table.
    damage: u16,
    /// Not read.
    _unused2: u16,
    repair_amount: u16,
}

impl CondorData {
    /// Parses the bytes of `data.bin`.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let header: Header = Cursor::new(bytes).read_le()?;
        let unit_types = (0..UNIT_TYPE_COUNT)
            .map(|index| {
                let offset = usize::from(header.unit_types) + index * UNIT_TYPE_SIZE;
                read_at::<UnitType>(bytes, offset)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut damage = [[0; DAMAGE_TYPES]; DAMAGE_TYPES];
        for (row, values) in damage.iter_mut().enumerate() {
            let start = usize::from(header.damage) + row * DAMAGE_TYPES;
            let source = bytes
                .get(start..start + DAMAGE_TYPES)
                .context("damage table out of range")?;
            values.copy_from_slice(source);
        }
        let paths = offset_table(bytes, usize::from(header.paths))?
            .into_iter()
            .map(|offset| path(bytes, offset))
            .collect::<Result<Vec<_>>>()?;
        let animations = (0..UNIT_TYPE_COUNT)
            .map(|unit_type| {
                let mut scripts: [Option<Animation>; ANIMATIONS_PER_TYPE] = Default::default();
                for (index, script) in scripts.iter_mut().enumerate() {
                    let at = usize::from(header.animations)
                        + (unit_type * ANIMATIONS_PER_TYPE + index) * 2;
                    let offset = read_at::<u16>(bytes, at)?;
                    if offset & 0xff != NONE_BYTE {
                        *script = Some(animation(bytes, usize::from(offset))?);
                    }
                }
                Ok(scripts)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut waves: [Vec<SpawnRecord>; BATTLE_COUNT] = Default::default();
        for (wave, offset) in waves.iter_mut().zip(header.waves) {
            *wave = spawn_list(bytes, usize::from(offset))?;
        }
        Ok(Self {
            unit_types,
            damage,
            paths,
            animations,
            start_units: spawn_list(bytes, usize::from(header.start_units))?,
            waves,
            repair_amount: header.repair_amount,
        })
    }
}

impl CondorWalkmesh {
    /// Parses the first `count` triangles of `vert.bin`, with the count from
    /// the first `u16` of `id.bin`.
    pub fn parse(id: &[u8], vert: &[u8]) -> Result<Self> {
        let count = usize::from(read_at::<u16>(id, 0)?);
        ensure!(
            count * TRIANGLE_SIZE <= vert.len(),
            "{count} triangles exceed vert.bin"
        );
        let triangles = (0..count)
            .map(|index| read_at::<WalkTriangle>(vert, index * TRIANGLE_SIZE))
            .collect::<Result<Vec<_>>>()?;
        for (index, triangle) in triangles.iter().enumerate() {
            for neighbor in triangle.neighbors {
                ensure!(
                    neighbor == -1 || usize::try_from(neighbor).is_ok_and(|n| n < count),
                    "triangle {index} names neighbor {neighbor}"
                );
            }
        }
        Ok(Self { triangles })
    }
}

impl CondorCamera {
    /// Parses the bytes of `camera.bin`.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        read_at(bytes, 0)
    }
}

/// Reads a record at a byte offset.
fn read_at<T>(bytes: &[u8], offset: usize) -> Result<T>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    let tail = bytes
        .get(offset..)
        .with_context(|| format!("offset {offset:#x} out of range"))?;
    Ok(Cursor::new(tail).read_le()?)
}

/// Reads an offset table that ends where its first target begins.
fn offset_table(bytes: &[u8], start: usize) -> Result<Vec<usize>> {
    let mut offsets = Vec::new();
    let mut at = start;
    let mut end = bytes.len();
    while at < end {
        let offset = usize::from(read_at::<u16>(bytes, at)?);
        ensure!(
            offset > at && offset < bytes.len(),
            "path offset {offset:#x}"
        );
        end = end.min(offset);
        offsets.push(offset);
        at += 2;
    }
    Ok(offsets)
}

/// Reads path nodes up to the end node.
fn path(bytes: &[u8], mut at: usize) -> Result<Vec<PathNode>> {
    let mut nodes = Vec::new();
    loop {
        let word = read_at::<u16>(bytes, at)?;
        if word & 0xff == NONE_BYTE {
            return Ok(nodes);
        }
        nodes.push(PathNode {
            position: [
                ((word & 0xff) << 4) as i16,
                MAP_HEIGHT - ((word >> 8) << 4) as i16,
            ],
        });
        at += 2;
    }
}

/// Reads an animation script up to its end or loop word.
fn animation(bytes: &[u8], mut at: usize) -> Result<Animation> {
    let mut steps = Vec::new();
    loop {
        let word = read_at::<u16>(bytes, at)?;
        if word == SCRIPT_END || word == SCRIPT_LOOP {
            return Ok(Animation {
                steps,
                looping: word == SCRIPT_LOOP,
            });
        }
        let low = (word & 0xff) as u8;
        let pulse = low & 0x80 != 0;
        steps.push(AnimationStep {
            frame: if pulse { 0 } else { low },
            pulse,
            ticks: (word >> 8) as u8,
        });
        at += 2;
    }
}

/// Reads spawn records up to the end record.
fn spawn_list(bytes: &[u8], mut at: usize) -> Result<Vec<SpawnRecord>> {
    let mut records = Vec::new();
    loop {
        // The last list of the file ends with a single end byte.
        if read_at::<u8>(bytes, at)? == LIST_END {
            return Ok(records);
        }
        records.push(read_at::<SpawnRecord>(bytes, at)?);
        at += 8;
    }
}
