//! Parses the Speed Square ride data from `xbinadr.bin` and `xbin.bin`.
//!
//! `xbin.bin` is a copy of a PSX memory region. `xbinadr.bin` lists 17 PSX
//! addresses into it; the first address is the image base. Each address minus
//! the base is the byte offset of a table entry.
//!
//! # Table entries
//!
//! | Entry | Content |
//! | --- | --- |
//! | 1 | Model records |
//! | 2, 3 | Rail segments that start and end per step |
//! | 4, 5, 6 | Rail points, rail offsets and rail point counts |
//! | 7 | Track rotation per track point |
//! | 8, 9 | World triangles that appear and disappear per step |
//! | 10 | Triangles of all models |
//! | 11, 12, 13 | Path points, path start points and path point counts |
//! | 14, 15 | Spawn records and spawn counts per step |
//!
//! Entry 0 is an `AKAO` sequence that the PC version does not play; entry 16
//! marks the image end.
//!
//! # Coordinate space
//!
//! Positions use PSX world units with Y pointing down. Angles use `0x1000`
//! units per turn.

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::{io::Cursor, mem};

/// Number of addresses in `xbinadr.bin`.
const ADDRESS_COUNT: usize = 17;
/// Number of model records.
const MODEL_COUNT: usize = 100;
/// Number of rails.
const RAIL_COUNT: usize = 2;
/// Bytes per spawn record.
const SPAWN_RECORD_SIZE: usize = 96;
/// Group end marker of the step lists.
const GROUP_END: i16 = -1;

/// Entry of the model records.
const MODELS_ENTRY: usize = 1;
/// Entry of the rail segments that start per step.
const RAIL_ADD_ENTRY: usize = 2;
/// Entry of the rail segments that end per step.
const RAIL_REMOVE_ENTRY: usize = 3;
/// Entry of the rail points.
const RAIL_POINTS_ENTRY: usize = 4;
/// Entry of the rail byte offsets into the rail points.
const RAIL_OFFSETS_ENTRY: usize = 5;
/// Entry of the rail point counts.
const RAIL_LENGTHS_ENTRY: usize = 6;
/// Entry of the track rotations.
const ROTATIONS_ENTRY: usize = 7;
/// Entry of the world triangles that appear per step.
const WORLD_ADD_ENTRY: usize = 8;
/// Entry of the world triangles that disappear per step.
const WORLD_REMOVE_ENTRY: usize = 9;
/// Entry of the triangles.
const TRIANGLES_ENTRY: usize = 10;
/// Entry of the path points.
const PATH_POINTS_ENTRY: usize = 11;
/// Entry of the path byte offsets into the path points.
const PATH_STARTS_ENTRY: usize = 12;
/// Entry of the path point counts.
const PATH_LENGTHS_ENTRY: usize = 13;
/// Entry of the spawn records.
const SPAWNS_ENTRY: usize = 14;
/// Entry of the spawn counts per step.
const SPAWN_COUNTS_ENTRY: usize = 15;

/// Holds the ride data of Speed Square.
#[derive(Debug, Clone)]
pub struct CoasterData {
    /// Models; the first models form the static world.
    pub models: Vec<CoasterModel>,
    /// Triangles of all models in model order.
    pub triangles: Vec<CoasterTriangle>,
    /// Points of the two rails.
    pub rails: [Vec<[i16; 3]>; RAIL_COUNT],
    /// Track rotation per track point: X, Y and Z.
    pub rotations: Vec<[i16; 3]>,
    /// Triangle ids that appear per step.
    pub world_add: Vec<Vec<u16>>,
    /// Triangle ids that disappear per step.
    pub world_remove: Vec<Vec<u16>>,
    /// Rail segment track points that start per step.
    pub rail_add: Vec<Vec<u16>>,
    /// Rail segment track points that end per step.
    pub rail_remove: Vec<Vec<u16>>,
    /// Paths of the actors.
    pub paths: Vec<Vec<[i16; 3]>>,
    /// Spawn count per step.
    pub spawn_counts: Vec<u8>,
    /// Spawn records in spawn order.
    pub spawns: Vec<SpawnRecord>,
}

/// Holds a model: a triangle range and a bounding box.
#[derive(Debug, Clone)]
pub struct CoasterModel {
    /// First triangle in [`CoasterData::triangles`].
    pub first_triangle: usize,
    /// Number of triangles from [`Self::first_triangle`] in the triangle table.
    pub triangle_count: usize,
    /// Bounding box maximum X, Y and Z.
    pub max: [i16; 3],
    /// Bounding box minimum X, Y and Z.
    pub min: [i16; 3],
}

/// Holds an untextured Gouraud-shaded triangle.
#[derive(Debug, Clone)]
pub struct CoasterTriangle {
    /// Vertex positions.
    pub vertices: [[i16; 3]; 3],
    /// Vertex colors: red, green and blue.
    pub colors: [[u8; 3]; 3],
    /// Whether the triangle draws additively.
    pub additive: bool,
}

/// Selects the behaviour of a ride actor.
///
/// The spawn records hold the path, fall, tilt, burst, gun, rock fall, smoke
/// rise, path wait, start, stop and speed types; the ride spawns the others.
/// Type `6` has no behaviour and no record uses it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ActorKind {
    /// Type `0x00`: follows its path and turns.
    #[default]
    PathTurn = 0x00,
    /// Type `0x01`: follows its path facing forward.
    PathFacing = 0x01,
    /// Type `0x02`: follows its path with a drifting pitch.
    PathDrift = 0x02,
    /// Type `0x03`: sky above the camera.
    Sky = 0x03,
    /// Type `0x04`: falls after a step.
    Fall = 0x04,
    /// Type `0x05`: follows its path with a start rotation.
    PathSpin = 0x05,
    /// Type `0x07`: tilts after a step.
    Tilt = 0x07,
    /// Type `0x08`: rises and bursts into rocks.
    Burst = 0x08,
    /// Type `0x09`: rock of a burst.
    Rock = 0x09,
    /// Type `0x0a`: gun ahead of the camera.
    Gun = 0x0a,
    /// Type `0x0b`: rock fall source.
    RockFall = 0x0b,
    /// Type `0x0c`: falling rock.
    FallingRock = 0x0c,
    /// Type `0x0d`: tilts after a step; same as [`ActorKind::Tilt`].
    TiltAlt = 0x0d,
    /// Type `0x0e`: rises with smoke.
    SmokeRise = 0x0e,
    /// Type `0x0f`: smoke cloud.
    Smoke = 0x0f,
    /// Type `0x10`: smoke column.
    SmokeColumn = 0x10,
    /// Type `0x11`: waits for a step, then follows its path.
    PathWait = 0x11,
    /// Type `0xc9`: spark emitter.
    SparkEmitter = 0xc9,
    /// Type `0xca`: spark.
    Spark = 0xca,
    /// Type `0xcb`: shard.
    Shard = 0xcb,
    /// Type `0xe6`: invisible target.
    Hidden = 0xe6,
    /// Type `0xfa`: score check.
    ScoreCheck = 0xfa,
    /// Type `0xfc`: ride start.
    Start = 0xfc,
    /// Type `0xfd`: ride end.
    End = 0xfd,
    /// Type `0xfe`: timed stop.
    Stop = 0xfe,
    /// Type `0xff`: speed change.
    Speed = 0xff,
}

impl ActorKind {
    /// Lists the actor types.
    const ALL: [Self; 26] = [
        Self::PathTurn,
        Self::PathFacing,
        Self::PathDrift,
        Self::Sky,
        Self::Fall,
        Self::PathSpin,
        Self::Tilt,
        Self::Burst,
        Self::Rock,
        Self::Gun,
        Self::RockFall,
        Self::FallingRock,
        Self::TiltAlt,
        Self::SmokeRise,
        Self::Smoke,
        Self::SmokeColumn,
        Self::PathWait,
        Self::SparkEmitter,
        Self::Spark,
        Self::Shard,
        Self::Hidden,
        Self::ScoreCheck,
        Self::Start,
        Self::End,
        Self::Stop,
        Self::Speed,
    ];
}

impl TryFrom<i16> for ActorKind {
    type Error = anyhow::Error;

    /// Decodes the type word of a spawn record.
    fn try_from(raw: i16) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| i16::from(*kind as u8) == raw)
            .with_context(|| format!("coaster actor type {raw:#x} has no behaviour"))
    }
}

/// Holds a spawn record.
#[derive(Debug, Clone)]
pub struct SpawnRecord {
    /// Actor type.
    pub kind: ActorKind,
    /// Index into [`CoasterData::models`] of the spawned actor.
    pub model: i16,
    /// Index into [`CoasterData::paths`] of the path that the actor follows.
    pub path: i32,
    /// Path speed in 1/65536 points per tick.
    pub path_speed: i32,
    /// Type parameters.
    pub parameters: [i32; 20],
}

#[derive(BinRead)]
#[br(little)]
struct ModelRecord {
    /// Triangle count.
    triangles: i16,
    /// Quad count; zero in every model.
    _quads: i16,
    /// Bounding box maximum.
    max: [i16; 3],
    /// Padding.
    _pad: i16,
    /// Bounding box minimum.
    min: [i16; 3],
    /// Unused word.
    _unused: i16,
}

#[derive(BinRead)]
#[br(little)]
struct TriangleRecord {
    /// Vertices with a padding word each.
    vertices: [[i16; 4]; 3],
    /// Colors with the primitive code in the last byte of each.
    colors: [[u8; 4]; 3],
}

/// Spawn record.
#[derive(BinRead)]
#[br(little)]
struct SpawnRecordRaw {
    /// Actor type.
    kind: i16,
    /// Padding.
    _pad0: i16,
    model: i16,
    /// Padding.
    _pad1: i16,
    path: i32,
    path_speed: i32,
    /// Type parameters.
    parameters: [i32; 20],
}

impl From<TriangleRecord> for CoasterTriangle {
    /// Drops the padding words and reads the additive flag from the first
    /// primitive code.
    fn from(record: TriangleRecord) -> Self {
        Self {
            vertices: record.vertices.map(|[x, y, z, _]| [x, y, z]),
            colors: record.colors.map(|[r, g, b, _]| [r, g, b]),
            additive: record.colors[0][3] & 2 != 0,
        }
    }
}

impl CoasterData {
    /// Parses the ride data from the bytes of `xbinadr.bin` and `xbin.bin`.
    pub fn parse(address_table: &[u8], image: &[u8]) -> Result<Self> {
        let entries = entry_offsets(address_table, image.len())?;
        let entry = |index: usize| entry_bytes(image, &entries, index);

        let triangles = records::<TriangleRecord>(entry(TRIANGLES_ENTRY)?, 36)?
            .into_iter()
            .map(CoasterTriangle::from)
            .collect::<Vec<_>>();
        let mut models = Vec::with_capacity(MODEL_COUNT);
        let mut first_triangle = 0;
        for record in records::<ModelRecord>(entry(MODELS_ENTRY)?, 20)? {
            let triangle_count = usize::try_from(record.triangles)?;
            ensure!(
                first_triangle + triangle_count <= triangles.len(),
                "model triangles exceed the triangle table"
            );
            models.push(CoasterModel {
                first_triangle,
                triangle_count,
                max: record.max,
                min: record.min,
            });
            first_triangle += triangle_count;
        }
        ensure!(
            models.len() == MODEL_COUNT,
            "{} model records",
            models.len()
        );

        let offsets = u32_values(entry(RAIL_OFFSETS_ENTRY)?)?;
        let lengths = u32_values(entry(RAIL_LENGTHS_ENTRY)?)?;
        let rail_points = entry(RAIL_POINTS_ENTRY)?;
        let mut rails: [Vec<[i16; 3]>; RAIL_COUNT] = Default::default();
        for (index, rail) in rails.iter_mut().enumerate() {
            let offset = usize::try_from(*offsets.get(index).context("rail offset")?)?;
            let length = usize::try_from(*lengths.get(index).context("rail length")?)?;
            let bytes = rail_points
                .get(offset..offset + length * 8)
                .with_context(|| format!("rail {index} out of range"))?;
            *rail = points(bytes)?;
        }

        let path_points = entry(PATH_POINTS_ENTRY)?;
        let starts = u32_values(entry(PATH_STARTS_ENTRY)?)?;
        let counts = u32_values(entry(PATH_LENGTHS_ENTRY)?)?;
        let paths = starts
            .iter()
            .zip(&counts)
            .map(|(start, count)| {
                let start = usize::try_from(*start)?;
                let count = usize::try_from(*count)?;
                let bytes = path_points
                    .get(start..start + count * 8)
                    .with_context(|| format!("path at byte {start} out of range"))?;
                points(bytes)
            })
            .collect::<Result<Vec<_>>>()?;

        let spawns = records::<SpawnRecordRaw>(entry(SPAWNS_ENTRY)?, SPAWN_RECORD_SIZE)?
            .into_iter()
            .map(|record| {
                Ok(SpawnRecord {
                    kind: ActorKind::try_from(record.kind)?,
                    model: record.model,
                    path: record.path,
                    path_speed: record.path_speed,
                    parameters: record.parameters,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(Self {
            models,
            triangles,
            rails,
            rotations: points(entry(ROTATIONS_ENTRY)?)?,
            world_add: groups(entry(WORLD_ADD_ENTRY)?)?,
            world_remove: groups(entry(WORLD_REMOVE_ENTRY)?)?,
            rail_add: groups(entry(RAIL_ADD_ENTRY)?)?,
            rail_remove: groups(entry(RAIL_REMOVE_ENTRY)?)?,
            paths,
            spawn_counts: entry(SPAWN_COUNTS_ENTRY)?.to_vec(),
            spawns,
        })
    }
}

/// Converts the PSX addresses of `xbinadr.bin` into checked byte offsets.
fn entry_offsets(address_table: &[u8], image_len: usize) -> Result<Vec<usize>> {
    ensure!(
        address_table.len() == ADDRESS_COUNT * 4,
        "xbinadr.bin holds {} bytes instead of {}",
        address_table.len(),
        ADDRESS_COUNT * 4
    );
    let mut cursor = Cursor::new(address_table);
    let addresses: [u32; ADDRESS_COUNT] = cursor.read_le()?;
    let base = addresses[0];
    addresses
        .iter()
        .map(|address| {
            let offset = address
                .checked_sub(base)
                .context("address below the image base")?;
            let offset = usize::try_from(offset)?;
            ensure!(offset <= image_len, "address {address:#x} outside xbin.bin");
            Ok(offset)
        })
        .collect()
}

/// Returns the bytes of an entry up to the next entry or the image end.
fn entry_bytes<'a>(image: &'a [u8], entries: &[usize], entry: usize) -> Result<&'a [u8]> {
    let start = *entries.get(entry).context("missing table entry")?;
    let end = entries
        .get(entry + 1)
        .copied()
        .filter(|end| *end >= start)
        .unwrap_or(image.len());
    image
        .get(start..end)
        .with_context(|| format!("table entry {entry} out of range"))
}

/// Reads fixed-size records that fill an entry; a trailing partial record is
/// ignored.
fn records<T>(bytes: &[u8], size: usize) -> Result<Vec<T>>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    let mut cursor = Cursor::new(bytes);
    (0..bytes.len() / size)
        .map(|_| Ok(T::read_le(&mut cursor)?))
        .collect()
}

/// Reads `u32` values.
fn u32_values(bytes: &[u8]) -> Result<Vec<u32>> {
    records::<u32>(bytes, 4)
}

/// Reads points of 8 bytes: X, Y, Z and a padding word.
fn points(bytes: &[u8]) -> Result<Vec<[i16; 3]>> {
    Ok(records::<[i16; 4]>(bytes, 8)?
        .into_iter()
        .map(|[x, y, z, _]| [x, y, z])
        .collect())
}

/// Splits an `i16` list into the groups that end with `-1`.
fn groups(bytes: &[u8]) -> Result<Vec<Vec<u16>>> {
    let mut groups = Vec::new();
    let mut group = Vec::new();
    for value in records::<i16>(bytes, 2)? {
        if value == GROUP_END {
            groups.push(mem::take(&mut group));
        } else {
            group.push(u16::try_from(value).context("negative list entry")?);
        }
    }
    Ok(groups)
}
