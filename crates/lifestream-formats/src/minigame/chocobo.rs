//! Parses the chocobo race courses from `chocobo.wat`.
//!
//! The file holds two courses: the long course at offset `0` and the short
//! course at offset `0x9e078`. Bank 3 byte 7 selects the course. Each course
//! is a list of sections. The first section starts with a `u16` record
//! count. Each later section starts with a tag (`L` or `S` prefix and the
//! section name) and, except for `GUIDE`, a `u16` record count.
//!
//! # Sections
//!
//! | Section | Tag | Record |
//! | --- | --- | --- |
//! | Waypoints | none | [`Waypoint`], 24 bytes |
//! | Waypoint lanes | `GUIDE` | [`WaypointLanes`], 8 bytes |
//! | Visibility starts | `MAPPOINTE` | `u16` entry index per waypoint |
//! | Visibility entries | `MAPTABLE` | `u32` primitive reference |
//! | Sky triangles | `DOMEG3` | [`ShadedTriangle`], 36 bytes |
//! | Triangles | `DG3` | [`ShadedTriangle`], 28 bytes |
//! | Quads | `DG4` | [`ShadedQuad`], 40 bytes |
//! | Sprites | `SPRITE` | [`CourseSprite`], 22 bytes |
//!
//! # Coordinate space
//!
//! Positions use course units on PSX axes with Y pointing down.

use anyhow::{bail, ensure, Context, Result};
use binrw::{binread, BinRead, BinReaderExt};
use std::io::{Cursor, Seek, SeekFrom};

/// File offset of the short course.
const SHORT_COURSE_OFFSET: u64 = 0x9e078;

/// Visibility entry that ends the entry list.
const VISIBILITY_END: u32 = 0xffff_ffff;

/// Visibility entry bit that marks the first entry of a waypoint group.
const VISIBILITY_GROUP_START: u32 = 0x8000_0000;

/// PSX primitive code of an opaque shaded triangle; triangles with any
/// other code draw semi-transparent.
const OPAQUE_TRIANGLE: u8 = 0x30;

/// PSX primitive code of an opaque shaded quad; quads with any other code
/// draw semi-transparent.
const OPAQUE_QUAD: u8 = 0x38;

/// Selects a chocobo race course.
///
/// Bank 3 byte 7 selects it: `0` long course, other values short course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboCourseId {
    /// Long course.
    Long,
    /// Short course.
    Short,
}

/// Holds both chocobo race courses.
#[derive(Debug, Clone)]
pub struct ChocoboData {
    /// Long course, selected by course byte `0`.
    pub long: ChocoboCourse,
    /// Short course, selected by other course bytes.
    pub short: ChocoboCourse,
}

/// Holds the sections of a course.
#[derive(Debug, Clone)]
pub struct ChocoboCourse {
    /// Waypoints in course order. The race ends at the last waypoints.
    pub waypoints: Vec<Waypoint>,
    /// Lane preferences and speed modifiers, one record per waypoint.
    pub lanes: Vec<WaypointLanes>,
    /// Index into [`Self::groups`] of the first group drawn for each
    /// waypoint. Waypoints with the same start share a group.
    pub group_starts: Vec<usize>,
    /// Primitive lists in course order. A camera window of `n` waypoints
    /// draws `n` groups from the group start of its first waypoint.
    pub groups: Vec<Vec<CoursePrimitive>>,
    /// Sky triangles that the module draws whole when a waypoint flag asks for them.
    pub sky: Vec<ShadedTriangle>,
    /// Course triangles referenced by [`CoursePrimitive::Triangle`].
    pub triangles: Vec<ShadedTriangle>,
    /// Course quads referenced by [`CoursePrimitive::Quad`].
    pub quads: Vec<ShadedQuad>,
    /// Billboards referenced by [`CoursePrimitive::Sprite`].
    pub sprites: Vec<CourseSprite>,
}

/// Holds a waypoint: a cross section of the course with its triggers.
#[binread]
#[derive(Debug, Clone)]
#[br(little)]
pub struct Waypoint {
    /// Left edge point.
    pub left: [i16; 3],
    /// Sound trigger: index into the course sound table. It fires only when
    /// the player rides. The record stores the index plus one, `0` for none.
    #[br(map = one_based)]
    pub sound: Option<usize>,
    /// Right edge point.
    pub right: [i16; 3],
    /// Object animation that the waypoint starts.
    #[br(map = ObjectTrigger::decode)]
    pub object_trigger: Option<ObjectTrigger>,
    /// Camera preset index of the watched race. The record stores the index
    /// plus one, `0` for none.
    #[br(map = |raw: i8| one_based(i16::from(raw)))]
    pub camera_preset: Option<usize>,
    /// Animated object drawn while this waypoint is in the camera window.
    /// The record stores the index plus one, `0` for none.
    #[br(map = |raw: i8| one_based(i16::from(raw)))]
    pub object: Option<usize>,
    /// Camera window length in waypoints.
    pub camera_window: u8,
    /// Course polygon visibility and slowing terrain.
    #[br(map = |raw: u8| WaypointTerrain::from(raw))]
    pub terrain: WaypointTerrain,
    /// Light color R, G, B of the record.
    #[br(temp)]
    light_color: [u8; 3],
    /// Flag byte: bit `0x01` draws the sky, bit `0x02` applies the light.
    #[br(temp)]
    flags: u8,
    /// Whether the course draws the sky triangles at this waypoint.
    #[br(calc = flags & 0x01 != 0)]
    pub sky: bool,
    /// Light color R, G, B that the waypoint applies.
    #[br(calc = (flags & 0x02 != 0).then_some(light_color))]
    pub light: Option<[u8; 3]>,
}

/// Starts the animation of a course object in a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectTrigger {
    /// Index of the object state the trigger starts. The trigger stores
    /// `1..=0x80` for forward and `0x81..` (index `+ 0x80`) for backward
    /// animations, so the index counts one higher than [`Waypoint::object`].
    pub state: usize,
    /// Whether the animation runs backward.
    pub backward: bool,
}

impl ObjectTrigger {
    /// Decodes the trigger word; `0` and negative words start nothing.
    fn decode(raw: i16) -> Option<Self> {
        match raw {
            1..=0x80 => Some(Self {
                state: raw as usize,
                backward: false,
            }),
            0x81.. => Some(Self {
                state: (raw - 0x80) as usize,
                backward: true,
            }),
            _ => None,
        }
    }
}

/// Holds the terrain byte of a waypoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaypointTerrain {
    /// Hides the course polygons of the waypoint group (raw bit `0x80`).
    pub hides_polygons: bool,
    /// Running types that the terrain slows; a runner slows when its running
    /// type shares a bit with this mask.
    pub slowed_types: u8,
}

impl From<u8> for WaypointTerrain {
    /// Splits the terrain byte into the visibility bit and the slowing mask.
    fn from(raw: u8) -> Self {
        Self {
            hides_polygons: raw & 0x80 != 0,
            slowed_types: raw & 0x7f,
        }
    }
}

/// Converts a stored index plus one into the index; `0` and negative values are none.
fn one_based(raw: i16) -> Option<usize> {
    usize::try_from(raw).ok()?.checked_sub(1)
}

/// Holds the lane preferences of a waypoint per intelligence class.
#[derive(Debug, Clone, Copy, BinRead)]
#[br(little)]
pub struct WaypointLanes {
    /// Preferred lane per intelligence class, `0..=255` from the right edge to the left edge.
    pub lane: [u8; 4],
    /// Speed modifier per intelligence class in 1/1024 of the speed.
    pub speed: [i8; 4],
}

/// Names a primitive that a visibility group draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoursePrimitive {
    /// Index into [`ChocoboCourse::triangles`].
    Triangle(u16),
    /// Index into [`ChocoboCourse::quads`].
    Quad(u16),
    /// Index into [`ChocoboCourse::sprites`].
    Sprite(u16),
}

/// Holds a Gouraud-shaded triangle.
#[derive(Debug, Clone)]
pub struct ShadedTriangle {
    /// Corner positions.
    pub positions: [[i16; 3]; 3],
    /// Corner colors R, G, B.
    pub colors: [[u8; 3]; 3],
    /// True for opaque triangles; false for semi-transparent ones.
    pub opaque: bool,
}

/// Holds a Gouraud-shaded quad with PSX corner order (0, 1, 2, 3 form the
/// triangles 0-1-2 and 1-3-2).
#[derive(Debug, Clone)]
pub struct ShadedQuad {
    /// Corner positions.
    pub positions: [[i16; 3]; 4],
    /// Corner colors R, G, B.
    pub colors: [[u8; 3]; 4],
    /// True for opaque quads; false for semi-transparent ones.
    pub opaque: bool,
}

/// Holds a billboard on the course.
#[derive(Debug, Clone, Copy, BinRead)]
#[br(little)]
pub struct CourseSprite {
    /// Base point of the billboard.
    pub position: [i16; 3],
    /// Width in course units at the projection reference depth. The PSX
    /// texture page and palette words before it are not read by the PC module.
    #[br(pad_before = 4)]
    pub width: i16,
    /// Height in quarter course units above the base point. The PSX texture
    /// coordinates after it are not read by the PC module.
    #[br(pad_after = 8)]
    pub height: i16,
}

/// Raw triangle record of the `DG3` section: a PSX packet whose padding
/// words hold the colors of corners 1 and 2.
#[derive(BinRead)]
#[br(little)]
struct TriangleRecord {
    /// Corner 0 position.
    p0: [i16; 3],
    /// Corner 1 red and green.
    c1_rg: [u8; 2],
    /// Corner 1 position.
    p1: [i16; 3],
    /// Corner 1 blue.
    c1_b: u8,
    /// Corner 2 blue.
    c2_b: u8,
    /// Corner 2 position.
    p2: [i16; 3],
    /// Corner 2 red and green.
    c2_rg: [u8; 2],
    /// Corner 0 color.
    c0: [u8; 3],
    /// PSX primitive code.
    code: u8,
}

/// Raw quad record of the `DG4` section.
#[derive(BinRead)]
#[br(little)]
struct QuadRecord {
    /// Corner 0 position.
    #[br(pad_after = 2)]
    p0: [i16; 3],
    /// Corner 1 position.
    #[br(pad_after = 1)]
    p1: [i16; 3],
    /// Corner 1 blue.
    c1_b: u8,
    /// Corner 2 position.
    p2: [i16; 3],
    /// Corner 1 red and green.
    c1_rg: [u8; 2],
    /// Corner 3 position.
    p3: [i16; 3],
    /// Corner 2 red and green.
    c2_rg: [u8; 2],
    /// Corner 3 color.
    c3: [u8; 3],
    /// Corner 2 blue.
    c2_b: u8,
    /// Corner 0 color.
    c0: [u8; 3],
    /// PSX primitive code.
    code: u8,
}

/// Raw sky triangle record of the `DOMEG3` section.
#[derive(BinRead)]
#[br(little)]
struct SkyRecord {
    /// Corner 0 position.
    #[br(pad_after = 2)]
    p0: [i16; 3],
    /// Corner 1 position.
    #[br(pad_after = 2)]
    p1: [i16; 3],
    /// Corner 2 position.
    #[br(pad_after = 2)]
    p2: [i16; 3],
    /// Corner 0 color.
    c0: [u8; 3],
    /// PSX primitive code.
    code: u8,
    /// Corner 1 color.
    #[br(pad_after = 1)]
    c1: [u8; 3],
    /// Corner 2 color.
    #[br(pad_after = 1)]
    c2: [u8; 3],
}

impl ChocoboData {
    /// Parses both courses from the bytes of `chocobo.wat`.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut reader = Cursor::new(bytes);
        let long = ChocoboCourse::parse(&mut reader, b'L').context("long course")?;
        reader.seek(SeekFrom::Start(SHORT_COURSE_OFFSET))?;
        let short = ChocoboCourse::parse(&mut reader, b'S').context("short course")?;
        Ok(Self { long, short })
    }

    /// Returns the selected course.
    pub fn course(&self, id: &ChocoboCourseId) -> &ChocoboCourse {
        match id {
            ChocoboCourseId::Long => &self.long,
            ChocoboCourseId::Short => &self.short,
        }
    }
}

impl ChocoboCourse {
    /// Parses a course whose section tags start with `prefix`.
    fn parse(reader: &mut Cursor<&[u8]>, prefix: u8) -> Result<Self> {
        let waypoint_count = usize::from(reader.read_le::<u16>()?);
        let waypoints = read_records::<Waypoint>(reader, waypoint_count)?;
        // The lane section tag has no count: it holds one record per waypoint.
        tag(reader, prefix, b"GUIDE")?;
        let lanes = read_records::<WaypointLanes>(reader, waypoint_count)?;
        let start_count = section(reader, prefix, b"MAPPOINTE")?;
        let starts = read_records::<u16>(reader, start_count)?;
        let entry_count = section(reader, prefix, b"MAPTABLE")?;
        let entries = read_records::<u32>(reader, entry_count)?;
        let sky_count = section(reader, prefix, b"DOMEG3")?;
        let sky = read_records::<SkyRecord>(reader, sky_count)?
            .iter()
            .map(ShadedTriangle::from)
            .collect();
        let triangle_count = section(reader, prefix, b"DG3")?;
        let triangles = read_records::<TriangleRecord>(reader, triangle_count)?
            .iter()
            .map(ShadedTriangle::from)
            .collect::<Vec<_>>();
        let quad_count = section(reader, prefix, b"DG4")?;
        let quads = read_records::<QuadRecord>(reader, quad_count)?
            .iter()
            .map(ShadedQuad::from)
            .collect::<Vec<_>>();
        let sprite_count = section(reader, prefix, b"SPRITE")?;
        let sprites = read_records::<CourseSprite>(reader, sprite_count)?;
        let (groups, entry_groups) = visibility_groups(&entries)?;
        ensure!(
            starts.len() >= waypoints.len(),
            "{} visibility starts for {} waypoints",
            starts.len(),
            waypoints.len()
        );
        let group_starts = starts
            .iter()
            .take(waypoints.len())
            .map(|start| {
                entry_groups
                    .get(usize::from(*start))
                    .copied()
                    .flatten()
                    .with_context(|| format!("visibility start {start} is not a group start"))
            })
            .collect::<Result<Vec<_>>>()?;
        for primitive in groups.iter().flatten() {
            let (index, count, kind) = match primitive {
                CoursePrimitive::Triangle(index) => (index, triangles.len(), "triangle"),
                CoursePrimitive::Quad(index) => (index, quads.len(), "quad"),
                CoursePrimitive::Sprite(index) => (index, sprites.len(), "sprite"),
            };
            ensure!(
                usize::from(*index) < count,
                "{kind} {index} outside {count} records"
            );
        }
        Ok(Self {
            waypoints,
            lanes,
            group_starts,
            groups,
            sky,
            triangles,
            quads,
            sprites,
        })
    }
}

/// Reads a section tag and its record count.
fn section(reader: &mut Cursor<&[u8]>, prefix: u8, name: &[u8]) -> Result<usize> {
    tag(reader, prefix, name)?;
    Ok(usize::from(reader.read_le::<u16>()?))
}

/// Reads a section tag and fails if it differs from `prefix` and `name`.
fn tag(reader: &mut Cursor<&[u8]>, prefix: u8, name: &[u8]) -> Result<()> {
    let mut tag = vec![0; name.len() + 1];
    std::io::Read::read_exact(reader, &mut tag)?;
    ensure!(
        tag.first() == Some(&prefix) && tag.get(1..) == Some(name),
        "expected section {}{} at {:#x}, found {:?}",
        prefix as char,
        String::from_utf8_lossy(name),
        reader.position() - tag.len() as u64,
        String::from_utf8_lossy(&tag)
    );
    Ok(())
}

/// Reads `count` records of a type.
fn read_records<T>(reader: &mut Cursor<&[u8]>, count: usize) -> Result<Vec<T>>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    (0..count)
        .map(|index| {
            reader
                .read_le::<T>()
                .with_context(|| format!("record {index}"))
        })
        .collect()
}

/// Splits the visibility entries into groups.
///
/// Returns the groups and, per entry index, the group that starts there.
fn visibility_groups(entries: &[u32]) -> Result<(Vec<Vec<CoursePrimitive>>, Vec<Option<usize>>)> {
    let mut groups: Vec<Vec<CoursePrimitive>> = Vec::new();
    let mut entry_groups = vec![None; entries.len()];
    for (index, entry) in entries.iter().enumerate() {
        if *entry == VISIBILITY_END {
            break;
        }
        if entry & VISIBILITY_GROUP_START != 0 {
            entry_groups[index] = Some(groups.len());
            groups.push(Vec::new());
        }
        let Some(group) = groups.last_mut() else {
            bail!("visibility entry {index} precedes the first group");
        };
        // Bits 16..24 select the primitive type and bits 0..16 its index.
        let primitive_index = (entry & 0xffff) as u16;
        let primitive = match (entry >> 16) & 0xff {
            0x00 => CoursePrimitive::Triangle(primitive_index),
            0x01 => CoursePrimitive::Quad(primitive_index),
            0x21 => CoursePrimitive::Sprite(primitive_index),
            kind => bail!("visibility entry {index} has unknown type {kind:#x}"),
        };
        group.push(primitive);
    }
    Ok((groups, entry_groups))
}

impl From<&TriangleRecord> for ShadedTriangle {
    fn from(record: &TriangleRecord) -> Self {
        Self {
            positions: [record.p0, record.p1, record.p2],
            colors: [
                record.c0,
                [record.c1_rg[0], record.c1_rg[1], record.c1_b],
                [record.c2_rg[0], record.c2_rg[1], record.c2_b],
            ],
            opaque: record.code == OPAQUE_TRIANGLE,
        }
    }
}

impl From<&QuadRecord> for ShadedQuad {
    fn from(record: &QuadRecord) -> Self {
        Self {
            positions: [record.p0, record.p1, record.p2, record.p3],
            colors: [
                record.c0,
                [record.c1_rg[0], record.c1_rg[1], record.c1_b],
                [record.c2_rg[0], record.c2_rg[1], record.c2_b],
                record.c3,
            ],
            opaque: record.code == OPAQUE_QUAD,
        }
    }
}

impl From<&SkyRecord> for ShadedTriangle {
    fn from(record: &SkyRecord) -> Self {
        Self {
            positions: [record.p0, record.p1, record.p2],
            colors: [record.c0, record.c1, record.c2],
            opaque: record.code == OPAQUE_TRIANGLE,
        }
    }
}
