//! Parses the bike minigame course tables from `aaaa.adr` and `baaa.bin`.
//!
//! `baaa.bin` is a copy of a PSX memory region. `aaaa.adr` lists 36 PSX
//! addresses into it; the first address is the image base. Each address minus
//! the base is the byte offset of a table entry. Entry 0 is an `AKAO` sequence
//! that the PC version does not play.
//!
//! # Table entries
//!
//! | Entry | Story course | Entry | G-Bike course |
//! | --- | --- | --- | --- |
//! | 4 | Scenery patterns | 18 | Scenery patterns |
//! | 5..=14 | Scenery lanes 0..=9 | 19..=28 | Scenery lanes 0..=9 |
//! | 15 | Road segments | 29 | Road segments |
//! | 16 | Road style patterns | 30 | Road style patterns |
//! | 17 | Course events | 31 | Course events |
//!
//! Entries 32, 33 and 34 hold the path point counts, the path byte offsets
//! into entry 34 and the path points that both courses share.
//!
//! # Coordinate space
//!
//! Positions, offsets and road widths use PSX world units with Y pointing
//! down. Angles use `0x1000` units per turn.

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::Cursor;

/// Number of addresses in `aaaa.adr`.
const ADDRESS_COUNT: usize = 36;

/// Number of scenery lanes of a course.
pub const SCENERY_LANE_COUNT: usize = 10;

/// Number of paths of both courses.
const PATH_COUNT: usize = 10;

/// Segment length that marks the last segment of a road script.
const FINAL_SEGMENT_LENGTH: u16 = 999;

/// Event distance that ends a course event list.
const EVENT_LIST_END: i32 = 0xffff;

/// Table entries of a course.
struct CourseEntries {
    /// Entry of the scenery pattern table.
    scenery_patterns: usize,
    /// First entry of the ten scenery lane scripts.
    first_lane: usize,
    /// Entry of the road segment script.
    segments: usize,
    /// Entry of the road style pattern table.
    style_patterns: usize,
    /// Entry of the course event list.
    events: usize,
}

/// Entries of the story course.
const STORY_ENTRIES: CourseEntries = CourseEntries {
    scenery_patterns: 4,
    first_lane: 5,
    segments: 15,
    style_patterns: 16,
    events: 17,
};

/// Entries of the G-Bike course.
const G_BIKE_ENTRIES: CourseEntries = CourseEntries {
    scenery_patterns: 18,
    first_lane: 19,
    segments: 29,
    style_patterns: 30,
    events: 31,
};

/// Entry of the path point counts.
const PATH_COUNT_ENTRY: usize = 32;
/// Entry of the path byte offsets.
const PATH_OFFSET_ENTRY: usize = 33;
/// Entry of the path points.
const PATH_POINT_ENTRY: usize = 34;

/// Selects a bike course.
///
/// The mode byte selects it: `0` story, other values G-Bike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BikeMode {
    /// Midgar highway chase before the Motorball battle.
    Story,
    /// Gold Saucer G-Bike attraction.
    GBike,
}

/// Holds both bike courses and their paths.
#[derive(Debug, Clone)]
pub struct BikeData {
    /// Midgar highway course, selected by mode byte `0`.
    pub story: BikeCourse,
    /// Gold Saucer G-Bike course, selected by mode byte `1`.
    pub g_bike: BikeCourse,
    /// Paths that camera and actor scripts follow, indexed by path id.
    pub paths: Vec<BikePath>,
}

/// Holds the tables of a course.
#[derive(Debug, Clone)]
pub struct BikeCourse {
    /// Road segments in course order. The last segment has length `999`.
    pub segments: Vec<RoadSegment>,
    /// Road style id lists indexed by [`RoadSegment::style_pattern`].
    pub style_patterns: Vec<Vec<u8>>,
    /// Scenery step lists indexed by [`SceneryRecord::pattern`]. Each step
    /// holds a model id; `None` places no model.
    pub scenery_patterns: Vec<Vec<Option<u8>>>,
    /// Scenery records of the ten lanes in lane order.
    pub scenery_lanes: [Vec<SceneryRecord>; SCENERY_LANE_COUNT],
    /// Course events in distance order.
    pub events: Vec<CourseEvent>,
}

/// Turn direction of a road segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoadTurn {
    /// Type 0: the yaw stays constant.
    Straight,
    /// Type 1: the yaw increases by the segment yaw rate per slice.
    YawIncrease,
    /// Type 2: the yaw decreases by the segment yaw rate per slice.
    YawDecrease,
}

/// Describes a road segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadSegment {
    /// Turn direction.
    pub turn: RoadTurn,
    /// Curve parameter `c`. The yaw rate per slice is
    /// `2 * atan2(2048, sqrt12(c * c * 0x1000 - 0x400))` in `0x1000` units per turn.
    pub curve: u8,
    /// Segment length in slices; at least `1`.
    pub length: u16,
    /// Roll at the segment end, in `0x1000` units per turn.
    pub roll: i16,
    /// Pitch at the segment end, in `0x1000` units per turn.
    pub pitch: i16,
    /// Road width in world units.
    pub width: u16,
    /// Index into [`BikeCourse::style_patterns`]; checked during parsing.
    pub style_pattern: usize,
}

/// Places scenery along a lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneryRecord {
    /// Index into [`BikeCourse::scenery_patterns`]; checked during parsing.
    pub pattern: usize,
    /// Number of pattern repetitions; `0` behaves as `1`.
    pub repeat: u16,
    /// Lateral offset from the road center in world units.
    pub offset_x: i16,
    /// Height above the reference point in world units (PSX Y up is negative).
    pub height: i16,
    /// Measures the height from the lane anchor instead of the road.
    pub height_from_anchor: bool,
    /// Steps without a model store the road position as the lane anchor.
    pub stores_anchor: bool,
    /// Yaw added to the road yaw, in `0x1000` units per turn.
    pub yaw: i16,
}

/// Triggers a course action at a road distance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseEvent {
    /// Road distance in slices. The event runs when the slice counter minus
    /// `0x2d` exceeds this value.
    pub distance: i32,
    /// Action to run.
    pub action: CourseAction,
}

/// Backdrop layer that a course event shows or hides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropLayer {
    /// Model `0xae` (`bgfar`).
    Far,
    /// Model `0xa5` (`bgfar2`).
    Middle,
    /// Model `0xa3` (`bgfar3`).
    Near,
    /// Model `0xa7` (`sky`).
    Sky,
}

/// HUD message that a course event selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudMessage {
    /// No message.
    None,
    /// Message 1, shown at the G-Bike start.
    Start,
    /// Message 2, shown at the G-Bike finish.
    Finish,
    /// Message 3, shown after the G-Bike start.
    Go,
}

/// Action of a course event, by event code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CourseAction {
    /// Code 5: camera fly-by at course position `+0x29e0`.
    CameraFlyByFar,
    /// Code 6: camera returns to the chase mode.
    CameraChase,
    /// Code 8: enemy spawns stop and all enemies retreat.
    EnemiesRetreat,
    /// Codes 10..=13, 16, 17, 25 and 26: shows or hides a backdrop layer.
    Backdrop {
        /// Layer that changes.
        layer: BackdropLayer,
        /// Whether the layer is visible afterwards.
        visible: bool,
    },
    /// Code 14: the boss bike enters.
    BossEnters,
    /// Code 18: camera intro along path 5.
    CameraIntro,
    /// Code 19: camera fly-by at course position `+0x14f0`.
    CameraFlyByNear,
    /// Code 20: story end sequence.
    StoryFinish,
    /// Code 21: G-Bike end sequence; only the first occurrence acts.
    GBikeFinish,
    /// Codes 22, 23 and 24: selects a HUD message.
    Hud(HudMessage),
    /// Code 28: Cloud steers to the right lane under script control.
    CloudToRightLane,
    /// Any other code; the module ignores it.
    Ignored(u32),
}

/// Holds the points of a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BikePath {
    /// Points as X, Y and Z offsets in world units. Path followers sample one
    /// point per `0x10000` path time units and interpolate between points.
    pub points: Vec<[i16; 3]>,
}

/// Raw road segment record.
#[derive(BinRead)]
#[br(little)]
struct SegmentRecord {
    /// Turn type.
    turn: u8,
    /// Curve parameter.
    curve: u8,
    /// Length in slices.
    length: u16,
    /// Target roll.
    roll: i16,
    /// Target pitch.
    pitch: i16,
    /// Road width.
    width: u16,
    /// Style pattern id.
    style_pattern: i16,
}

/// Raw scenery lane record.
#[derive(BinRead)]
#[br(little)]
struct LaneRecord {
    /// Scenery pattern id.
    pattern: i16,
    /// Repetitions.
    repeat: i16,
    /// Lateral offset.
    offset_x: i16,
    height: i16,
    /// Flag bits.
    flags: i16,
    /// Extra yaw.
    yaw: i16,
}

/// Raw course event record.
#[derive(BinRead)]
#[br(little)]
struct EventRecord {
    /// Road distance.
    distance: i32,
    /// Event code.
    code: u32,
}

impl BikeData {
    /// Returns the course of a mode.
    pub fn course(&self, mode: &BikeMode) -> &BikeCourse {
        match mode {
            BikeMode::Story => &self.story,
            BikeMode::GBike => &self.g_bike,
        }
    }

    /// Parses the course tables from the bytes of `aaaa.adr` and `baaa.bin`.
    pub fn parse(address_table: &[u8], image: &[u8]) -> Result<Self> {
        let entries = entry_offsets(address_table, image.len())?;
        let story = BikeCourse::parse(image, &entries, &STORY_ENTRIES).context("story course")?;
        let g_bike =
            BikeCourse::parse(image, &entries, &G_BIKE_ENTRIES).context("G-Bike course")?;
        let paths = parse_paths(image, &entries)?;
        Ok(Self {
            story,
            g_bike,
            paths,
        })
    }
}

/// Converts the PSX addresses of `aaaa.adr` into checked byte offsets.
fn entry_offsets(address_table: &[u8], image_len: usize) -> Result<Vec<usize>> {
    ensure!(
        address_table.len() == ADDRESS_COUNT * 4,
        "aaaa.adr holds {} bytes instead of {}",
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
            ensure!(offset < image_len, "address {address:#x} outside baaa.bin");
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

impl BikeCourse {
    /// Parses the tables of a course.
    fn parse(image: &[u8], entries: &[usize], course: &CourseEntries) -> Result<Self> {
        let style_patterns =
            parse_style_patterns(entry_bytes(image, entries, course.style_patterns)?)?;
        let segments = parse_segments(
            entry_bytes(image, entries, course.segments)?,
            style_patterns.len(),
        )?;
        let scenery_patterns =
            parse_scenery_patterns(entry_bytes(image, entries, course.scenery_patterns)?)?;
        let mut scenery_lanes: [Vec<SceneryRecord>; SCENERY_LANE_COUNT] = Default::default();
        for (lane, records) in scenery_lanes.iter_mut().enumerate() {
            *records = parse_lane(
                entry_bytes(image, entries, course.first_lane + lane)?,
                scenery_patterns.len(),
            )
            .with_context(|| format!("scenery lane {lane}"))?;
        }
        let events = parse_events(entry_bytes(image, entries, course.events)?)?;
        Ok(Self {
            segments,
            style_patterns,
            scenery_patterns,
            scenery_lanes,
            events,
        })
    }
}

/// Parses a road style table: count, lengths and byte offsets of the patterns.
fn parse_style_patterns(table: &[u8]) -> Result<Vec<Vec<u8>>> {
    let count = usize::from(*table.first().context("empty style table")?);
    (0..count)
        .map(|pattern| {
            let length = usize::from(*table.get(1 + pattern).context("style length")?);
            let offset = usize::from(*table.get(1 + count + pattern * 2).context("style offset")?);
            ensure!(length > 0, "style pattern {pattern} is empty");
            let styles = table
                .get(offset..offset + length)
                .with_context(|| format!("style pattern {pattern} out of range"))?;
            Ok(styles.to_vec())
        })
        .collect()
}

/// Parses road segments up to and including the first final segment.
fn parse_segments(data: &[u8], style_count: usize) -> Result<Vec<RoadSegment>> {
    let mut cursor = Cursor::new(data);
    let mut segments = Vec::new();
    for _ in 0..data.len() / 12 {
        let record: SegmentRecord = cursor.read_le()?;
        let turn = match record.turn {
            0 => RoadTurn::Straight,
            1 => RoadTurn::YawIncrease,
            2 => RoadTurn::YawDecrease,
            other => bail!("road segment turn type {other}"),
        };
        let style_pattern = usize::try_from(record.style_pattern)?;
        ensure!(
            style_pattern < style_count,
            "road segment style pattern {style_pattern} out of range"
        );
        ensure!(record.length > 0, "road segment without slices");
        let last = record.length == FINAL_SEGMENT_LENGTH;
        segments.push(RoadSegment {
            turn,
            curve: record.curve,
            length: record.length,
            roll: record.roll,
            pitch: record.pitch,
            width: record.width,
            style_pattern,
        });
        if last {
            return Ok(segments);
        }
    }
    bail!("road script has no final segment")
}

/// Parses a scenery pattern table: count, step counts and `u16` offsets.
fn parse_scenery_patterns(table: &[u8]) -> Result<Vec<Vec<Option<u8>>>> {
    let count = usize::from(*table.first().context("empty scenery table")?);
    (0..count)
        .map(|pattern| {
            let steps = usize::from(*table.get(1 + pattern).context("scenery step count")?);
            let at = 1 + count + pattern * 2;
            let offset = usize::from(u16::from_le_bytes([
                *table.get(at).context("scenery offset")?,
                *table.get(at + 1).context("scenery offset")?,
            ]));
            let bytes = table
                .get(offset..offset + steps * 3)
                .with_context(|| format!("scenery pattern {pattern} out of range"))?;
            Ok(bytes
                .chunks_exact(3)
                .map(|step| (step[0] != 0).then_some(step[0]))
                .collect())
        })
        .collect()
}

/// Parses every record of a scenery lane.
fn parse_lane(data: &[u8], pattern_count: usize) -> Result<Vec<SceneryRecord>> {
    let mut cursor = Cursor::new(data);
    (0..data.len() / 12)
        .map(|_| {
            let record: LaneRecord = cursor.read_le()?;
            let pattern = usize::try_from(record.pattern)?;
            ensure!(
                pattern < pattern_count,
                "scenery pattern {pattern} out of range"
            );
            Ok(SceneryRecord {
                pattern,
                repeat: u16::try_from(record.repeat).context("negative scenery repeat")?,
                offset_x: record.offset_x,
                height: record.height,
                height_from_anchor: record.flags & 1 != 0,
                stores_anchor: record.flags & 2 != 0,
                yaw: record.yaw,
            })
        })
        .collect()
}

/// Parses course events up to the list end marker.
fn parse_events(data: &[u8]) -> Result<Vec<CourseEvent>> {
    let mut cursor = Cursor::new(data);
    let mut events = Vec::new();
    for _ in 0..data.len() / 8 {
        let record: EventRecord = cursor.read_le()?;
        if record.distance == EVENT_LIST_END {
            return Ok(events);
        }
        events.push(CourseEvent {
            distance: record.distance,
            action: CourseAction::from_code(record.code),
        });
    }
    bail!("course event list has no end marker")
}

impl CourseAction {
    /// Maps an event code to its action.
    fn from_code(code: u32) -> Self {
        let backdrop = |layer, visible| Self::Backdrop { layer, visible };
        match code {
            5 => Self::CameraFlyByFar,
            6 => Self::CameraChase,
            8 => Self::EnemiesRetreat,
            10 => backdrop(BackdropLayer::Far, true),
            11 => backdrop(BackdropLayer::Far, false),
            12 => backdrop(BackdropLayer::Middle, true),
            13 => backdrop(BackdropLayer::Middle, false),
            14 => Self::BossEnters,
            16 => backdrop(BackdropLayer::Near, true),
            17 => backdrop(BackdropLayer::Near, false),
            18 => Self::CameraIntro,
            19 => Self::CameraFlyByNear,
            20 => Self::StoryFinish,
            21 => Self::GBikeFinish,
            22 => Self::Hud(HudMessage::Start),
            23 => Self::Hud(HudMessage::Go),
            24 => Self::Hud(HudMessage::None),
            25 => backdrop(BackdropLayer::Sky, true),
            26 => backdrop(BackdropLayer::Sky, false),
            28 => Self::CloudToRightLane,
            other => Self::Ignored(other),
        }
    }
}

/// Parses the paths of both courses.
fn parse_paths(image: &[u8], entries: &[usize]) -> Result<Vec<BikePath>> {
    let counts = entry_bytes(image, entries, PATH_COUNT_ENTRY)?;
    let offsets = entry_bytes(image, entries, PATH_OFFSET_ENTRY)?;
    let points = entry_bytes(image, entries, PATH_POINT_ENTRY)?;
    let mut counts = Cursor::new(counts);
    let mut offsets = Cursor::new(offsets);
    (0..PATH_COUNT)
        .map(|path| {
            let count = usize::try_from(counts.read_le::<u32>()?)?;
            let offset = usize::try_from(offsets.read_le::<u32>()?)?;
            ensure!(count > 1, "path {path} has fewer than two points");
            let bytes = points
                .get(offset..offset + count * 8)
                .with_context(|| format!("path {path} out of range"))?;
            Ok(BikePath {
                points: bytes
                    .chunks_exact(8)
                    .map(|point| {
                        let value = |at: usize| i16::from_le_bytes([point[at], point[at + 1]]);
                        [value(0), value(2), value(4)]
                    })
                    .collect(),
            })
        })
        .collect()
}
