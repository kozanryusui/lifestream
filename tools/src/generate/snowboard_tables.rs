//! Writes the snowboard tables that only the executable holds.
//!
//! The command reads the ground segments, course definitions, tracking and
//! camera tables, the rider skeletons, poses and animation scripts, the
//! texture slots, the HUD font, labels, menus and sprites, and writes them
//! as typed Rust statics to the snowboard crate's `data` module. The types
//! live in the crate's `tables` module.

use super::image::ExecutableImage;

use anyhow::{bail, ensure, Context, Result};
use clap::Args;
use std::{fmt::Write, path::PathBuf};

/// Selects the executable and the output file.
#[derive(Args)]
pub struct Options {
    /// Game executable.
    #[arg(long)]
    exe: PathBuf,
    /// Output Rust file.
    #[arg(
        long,
        default_value = "crates/lifestream-minigame-snowboard/src/data.rs"
    )]
    output: PathBuf,
}

/// Course tables of a run: item prefix, doc name, segment table, course
/// definitions with count, first step table and exit step table.
struct RunTables {
    /// Item name prefix.
    prefix: &'static str,
    /// Run name used in doc comments.
    name: &'static str,
    /// Segment table.
    segments: u32,
    /// Course definition table.
    courses: u32,
    /// Course definition count.
    course_count: usize,
    /// First global step index per course definition, `i16`.
    first_steps: u32,
}

/// Tables of the story and the Gold Saucer run.
const RUNS: [RunTables; 2] = [
    RunTables {
        prefix: "STORY",
        name: "story",
        segments: 0x0092_6500,
        courses: 0x0093_9ce0,
        course_count: 7,
        first_steps: 0x0092_6298,
    },
    RunTables {
        prefix: "GOLD",
        name: "Gold Saucer",
        segments: 0x0093_a280,
        courses: 0x0094_9f00,
        course_count: 5,
        first_steps: 0x0092_62a8,
    },
];

/// Bytes per segment.
const SEGMENT_STRIDE: u32 = 0x374;
/// Bytes per course definition.
const COURSE_STRIDE: u32 = 0x20;
/// Story exit step per course definition, `i16`.
const STORY_EXIT_STEPS: u32 = 0x0092_62b8;
/// Story exit route byte per course definition.
const STORY_EXIT_ROUTES: (u32, usize) = (0x0092_6380, 8);
/// Tracking action per segment type and threshold bucket.
const TRACKING_ACTIONS: (u32, usize) = (0x0092_63e0, 4);
/// Tree vertices of a step without scenery, `i16`.
const TREE_VERTICES: (u32, usize) = (0x0092_63d0, 6);
/// Exit camera vertex per triangle pair, `i16`.
const EXIT_VERTICES: (u32, usize) = (0x0092_6370, 6);
/// Checked surface colors: two `u32` per course definition.
const CHECKER_COLORS: (u32, usize) = (0x0092_6398, 7);
/// Intro camera values and their final values, eight `i16` each.
const INTRO_CAMERA: u32 = 0x0092_62c8;
/// Par time per Gold Saucer course `1..=3` in seconds, `i16` (entry 0 unused).
const PAR_TIMES: (u32, usize) = (0x0092_6466, 4);
/// Ghost model objects per ghost kind: object, attachment.
const GHOST_MODELS: (u32, usize) = (0x0092_6388, 8);

/// Rider tables: model set records (script pointer and five `u32`).
const MODEL_SETS: u32 = 0x0095_6340;
/// Bone counts per rider, `i16`.
const BONE_COUNTS: u32 = 0x0095_8188;
/// Bone record pointer per rider.
const BONE_RECORDS: u32 = 0x0095_8190;
/// Part counts per rider, `i16`.
const PART_COUNTS: u32 = 0x0095_8328;
/// Part list pointer per rider.
const PART_RECORDS: u32 = 0x0095_8330;
/// Pose angle table pointer per rider.
const POSE_TABLES: u32 = 0x0096_2460;
/// Pose stride per rider in `u32` words.
const POSE_STRIDES: u32 = 0x0096_2470;
/// Root offset table pointer per rider.
const ROOT_TABLES: u32 = 0x0096_2480;
/// Poses per rider.
const POSE_COUNT: u32 = 0xd1;
/// Rider names in doc comments, by rider index.
const RIDERS: [&str; 3] = ["Cloud", "Tifa", "Cid"];

/// Camera mode per rider state, `i8`.
const CAMERA_MODES: (u32, usize) = (0x0092_6448, 32);
/// Shadow height per rider state, `i16`.
const SHADOW_HEIGHTS: (u32, usize) = (0x0095_6490, 32);
/// Stumble state per rider state, speed and impact angle, nine bytes per state.
const STUMBLE_STATES: (u32, usize) = (0x0095_64d8, 32 * 9);
/// Board sound per rider state, `i16`.
const BOARD_SOUNDS: (u32, usize) = (0x0095_65f8, 32);
/// Pad masks of the script wait command, `u16`.
const PAD_MASKS: (u32, usize) = (0x0095_6400, 8);

/// Texture slot records, `0x4c` bytes.
const TEXTURE_SLOTS: (u32, usize) = (0x0096_24a0, 16);
/// Balloon texture coordinates by corner, two `f32`.
const BALLOON_UVS: (u32, usize) = (0x0096_2960, 4);
/// Balloon tint per draw parameter, `u32` `0xAARRGGBB`.
const BALLOON_COLORS: (u32, usize) = (0x0096_2980, 5);
/// Spray frames: four corners of two `f32` each, four frames.
const SPRAY_FRAMES: [u32; 4] = [0x0096_29c0, 0x0096_29e0, 0x0096_2a00, 0x0096_2a20];

/// Font glyph records: `u16` texel origin, then `u16` width and height.
const GLYPHS: u32 = 0x0095_6a58;
/// First and last glyph code.
const GLYPH_CODES: (u8, u8) = (0x10, 0x5a);
/// Menu layouts, `0x14` bytes each.
const MENUS: (u32, usize) = (0x0095_6928, 6);
/// Sky tile texture coordinates of the two tile halves, eight `f32` each.
const SKY_UVS: [u32; 2] = [0x0095_69a0, 0x0095_69c0];
/// Sky bands of the Gold Saucer and the story run.
const SKY_BANDS: [(&str, u32, usize); 2] = [("GOLD", 0x0095_6ed8, 3), ("STORY", 0x0095_6ee4, 2)];
/// HUD sprites, `0x24` bytes each.
const HUD_SPRITES: (u32, usize) = (0x0095_66e0, 12);
/// Stream variables of the HUD sprites: `estamp0` and `estamp1`.
const HUD_STREAMS: [u32; 2] = [0x00dd_86ac, 0x00dd_86a8];
/// Labels: item name, doc comment and string address.
const LABELS: [(&str, &str, u32); 6] = [
    ("TIME_LABEL", "Label before the race time", 0x0095_6d9c),
    (
        "TIME_TEMPLATE",
        "Race time template; digits replace the `0` codes",
        0x0095_68a0,
    ),
    (
        "TIME_PRACTICE",
        "Race time shown outside a timed course",
        0x0095_68b0,
    ),
    ("RECORD_TEMPLATE", "Record time template", 0x0095_68c0),
    ("RECORD_EMPTY", "Record time without a record", 0x0095_68d0),
    ("CURSOR", "Menu cursor", 0x0095_6e44),
];
/// Balloon points per balloon type, `i16`.
const BALLOON_POINTS: (u32, usize) = (0x0096_3040, 5);

/// Reads the tables and writes the data module.
pub fn run(options: Options) -> Result<()> {
    let image = ExecutableImage::read(&options.exe)?;
    let mut out = String::new();
    writeln!(
        out,
        "//! Holds the snowboard tables that only the executable holds.\n//!\n//! `cargo run -p tools -- gen snowboard-tables` writes this file. The types\n//! live in [`crate::tables`].\n\nuse crate::tables::{{\n    Behaviour, Bone, CameraYaw, Condition, Course, CourseStep, Glyph, HitResult, HudSprite, Menu,\n    Part, Placement, Rider, RiderState, Segment, SkyBand, Spawn, Spawner, StepCheck, StepEvent,\n    Template, TextureSlot, WallResponse,\n}};\n\nuse lifestream_formats::TextureDepth;\n"
    )?;
    for run in &RUNS {
        write_run(&image, run, &mut out)?;
    }
    write_course_tables(&image, &mut out)?;
    for rider in 0..RIDERS.len() {
        write_rider(&image, rider, &mut out)?;
    }
    write_rider_tables(&image, &mut out)?;
    write_textures(&image, &mut out)?;
    write_hud(&image, &mut out)?;
    super::snowboard_objects::write(&image, &mut out)?;
    std::fs::write(&options.output, out)
        .with_context(|| format!("{}", options.output.display()))?;
    println!("wrote {}", options.output.display());
    Ok(())
}

/// Reads `count` values of `size` bytes starting at `address`.
fn values<T>(
    image: &ExecutableImage,
    address: u32,
    count: usize,
    size: u32,
    read: impl Fn(&ExecutableImage, u32) -> Result<T>,
) -> Result<Vec<T>> {
    (0..count)
        .map(|index| read(image, address + size * index as u32))
        .collect()
}

/// Writes the segments, course definitions and first steps of a run.
fn write_run(image: &ExecutableImage, run: &RunTables, out: &mut String) -> Result<()> {
    let prefix = run.prefix;
    let name = run.name;
    // The course steps reference segments by index; the highest index sets
    // the segment count.
    let mut segment_count = 0;
    let mut courses = String::new();
    for course in 0..run.course_count {
        let record = run.courses + COURSE_STRIDE * course as u32;
        let count = usize::try_from(image.i16(record)?)?;
        let header = image.bytes(record, 8)?;
        let ids = image.u32(record + 8)?;
        let flags = image.u32(record + 0xc)?;
        let draw = image.u32(record + 0x10)?;
        let scenery = image.u32(record + 0x14)?;
        let headings = image.u32(record + 0x18)?;
        let origins = image.u32(record + 0x1c)?;
        writeln!(
            courses,
            "    Course {{\n        locked: {},\n        parent: {},\n        branches: [{}, {}],\n        steps: &[",
            header.get(2).copied().unwrap_or(0),
            header.get(3).copied().unwrap_or(0) as i8,
            header.get(4).copied().unwrap_or(0) as i8,
            header.get(5).copied().unwrap_or(0) as i8,
        )?;
        for step in 0..count as u32 {
            let segment = image.bytes(ids + step, 1)?.first().copied().unwrap_or(0);
            segment_count = segment_count.max(usize::from(segment) + 1);
            writeln!(
                courses,
                "            CourseStep {{\n                segment: {segment},\n                flags: {:#x},\n                draw: {},\n                scenery: {:#x},\n                heading: {},\n                origin: [{}, {}, {}],\n            }},",
                image.bytes(flags + step, 1)?.first().copied().unwrap_or(0),
                image.bytes(draw + step, 1)?.first().copied().unwrap_or(0),
                image.u32(scenery + 4 * step)?,
                image.i16(headings + 2 * step)?,
                image.i32(origins + 12 * step)?,
                image.i32(origins + 12 * step + 4)?,
                image.i32(origins + 12 * step + 8)?,
            )?;
        }
        writeln!(courses, "        ],\n    }},")?;
    }

    writeln!(
        out,
        "/// Ground segments of the {name} run.\npub(crate) static {prefix}_SEGMENTS: [Segment; {segment_count}] = ["
    )?;
    for segment in 0..segment_count as u32 {
        let record = run.segments + SEGMENT_STRIDE * segment;
        let vertices = values(image, record + 8, 49, 8, |image, address| {
            Ok([
                image.i16(address)?,
                image.i16(address + 2)?,
                image.i16(address + 4)?,
                image.i16(address + 6)?,
            ])
        })?;
        let colors = values(image, record + 0x190, 49, 4, |image, address| {
            image.u32(address)
        })?;
        let triangles = values(image, record + 0x254, 72, 4, |image, address| {
            let bytes = image.bytes(address, 4)?;
            Ok([
                bytes.first().copied().unwrap_or(0),
                bytes.get(1).copied().unwrap_or(0),
                bytes.get(2).copied().unwrap_or(0),
                bytes.get(3).copied().unwrap_or(0),
            ])
        })?;
        for triangle in &triangles {
            ensure!(
                triangle.iter().take(3).all(|index| *index < 49),
                "segment {segment} has a triangle vertex out of range"
            );
        }
        writeln!(
            out,
            "    Segment {{\n        kind: {},\n        camera: {},\n        curve: {},\n        arc: {},\n        vertices: {vertices:?},\n        colors: {colors:?},\n        triangles: {triangles:?},\n    }},",
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 4)?,
            image.i16(record + 6)?,
        )?;
    }
    writeln!(out, "];\n")?;

    writeln!(
        out,
        "/// Course definitions of the {name} run.\npub(crate) static {prefix}_COURSES: [Course; {}] = [\n{courses}];\n",
        run.course_count
    )?;

    let first_steps = values(
        image,
        run.first_steps,
        run.course_count,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// First global step index per course definition of the {name} run.\npub(crate) static {prefix}_FIRST_STEPS: [i16; {}] = {first_steps:?};\n",
        first_steps.len()
    )?;
    Ok(())
}

/// Writes the tracking, scenery, camera and result tables of the courses.
fn write_course_tables(image: &ExecutableImage, out: &mut String) -> Result<()> {
    let exits = values(
        image,
        STORY_EXIT_STEPS,
        RUNS[0].course_count,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Exit step per story course definition.\npub(crate) static STORY_EXIT_STEPS: [i16; {}] = {exits:?};\n",
        exits.len()
    )?;
    let routes = image.bytes(STORY_EXIT_ROUTES.0, STORY_EXIT_ROUTES.1)?;
    writeln!(
        out,
        "/// Exit route byte per story course definition.\npub(crate) static STORY_EXIT_ROUTES: [u8; {}] = {routes:?};\n",
        routes.len()
    )?;
    let actions = (0..TRACKING_ACTIONS.1)
        .map(|kind| image.bytes(TRACKING_ACTIONS.0 + 16 * kind as u32, 16))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Tracking action per segment type and threshold bucket `xb + zb * 4`.\npub(crate) static TRACKING_ACTIONS: [[u8; 16]; {}] = {actions:?};\n",
        actions.len()
    )?;
    let trees = values(
        image,
        TREE_VERTICES.0,
        TREE_VERTICES.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Segment vertices of the six trees of a step without scenery.\npub(crate) static TREE_VERTICES: [usize; {}] = {trees:?};\n",
        trees.len()
    )?;
    let exits = values(
        image,
        EXIT_VERTICES.0,
        EXIT_VERTICES.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Exit camera vertex per triangle pair modulo 6.\npub(crate) static EXIT_VERTICES: [usize; {}] = {exits:?};\n",
        exits.len()
    )?;
    let checker = values(
        image,
        CHECKER_COLORS.0,
        CHECKER_COLORS.1,
        8,
        |image, address| Ok([image.u32(address)?, image.u32(address + 4)?]),
    )?;
    writeln!(
        out,
        "/// Checked surface colors `0xAABBGGRR` per course definition.\npub(crate) static CHECKER_COLORS: [[u32; 2]; {}] = [{}];\n",
        checker.len(),
        checker
            .iter()
            .map(|[a, b]| format!("[{a:#010x}, {b:#010x}]"))
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    let camera = values(image, INTRO_CAMERA, 16, 2, |image, address| {
        image.i16(address)
    })?;
    writeln!(
        out,
        "/// Intro camera start values: pitch, yaw, roll, unused, eye X, Y, Z, unused.\npub(crate) static INTRO_CAMERA_START: [i16; 8] = {:?};\n\n/// Camera values after the intro, in the order of [`INTRO_CAMERA_START`].\npub(crate) static INTRO_CAMERA_END: [i16; 8] = {:?};\n",
        camera.get(..8).context("intro camera")?,
        camera.get(8..).context("intro camera")?
    )?;
    let par = values(image, PAR_TIMES.0, PAR_TIMES.1, 2, |image, address| {
        image.i16(address)
    })?;
    writeln!(
        out,
        "/// Par time in seconds per Gold Saucer course `1..=3`; entry 0 is unused.\npub(crate) static PAR_TIMES: [i16; {}] = {par:?};\n",
        par.len()
    )?;
    let ghosts = values(
        image,
        GHOST_MODELS.0,
        GHOST_MODELS.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Ghost models: object and attachment of ghost kinds 1 and 2, then the four attachment frames of kind 3.\npub(crate) static GHOST_MODELS: [i16; {}] = {ghosts:?};\n",
        ghosts.len()
    )?;
    let points = values(
        image,
        BALLOON_POINTS.0,
        BALLOON_POINTS.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Points per balloon type.\npub(crate) static BALLOON_POINTS: [i16; {}] = {points:?};\n",
        points.len()
    )?;
    Ok(())
}

/// Reads a Q12 3x3 matrix.
fn matrix(image: &ExecutableImage, address: u32) -> Result<Vec<i16>> {
    values(image, address, 9, 2, |image, address| image.i16(address))
}

/// Writes the skeleton, poses, parts and scripts of a rider.
fn write_rider(image: &ExecutableImage, rider: usize, out: &mut String) -> Result<()> {
    let name = RIDERS.get(rider).copied().unwrap_or("rider");
    let upper = name.to_uppercase();
    let index = rider as u32;
    let bone_count = usize::try_from(image.i16(BONE_COUNTS + 2 * index)?)?;
    let bones = image.u32(BONE_RECORDS + 4 * index)?;
    writeln!(
        out,
        "/// Bones of {name}.\nstatic {upper}_BONES: [Bone; {bone_count}] = ["
    )?;
    for bone in 0..bone_count as u32 {
        let record = bones + 0x14 * bone;
        writeln!(
            out,
            "    Bone {{\n        offset_frame: {:?},\n        pre: {:?},\n        post: {:?},\n        position_parent: {},\n        rotation_parent: {},\n        length: {},\n        no_offset: {},\n    }},",
            matrix(image, image.u32(record)?)?,
            matrix(image, image.u32(record + 4)?)?,
            matrix(image, image.u32(record + 8)?)?,
            image.i16(record + 0xc)?,
            image.i16(record + 0xe)?,
            image.i16(record + 0x10)?,
            image.i16(record + 0x12)?,
        )?;
    }
    writeln!(out, "];\n")?;

    let poses = image.u32(POSE_TABLES + 4 * index)?;
    let stride = image.u32(POSE_STRIDES + 4 * index)? * 4;
    ensure!(
        stride as usize >= bone_count * 6,
        "{name} pose stride {stride} is shorter than {bone_count} bones"
    );
    let mut angles = Vec::new();
    for pose in 0..POSE_COUNT {
        for bone in 0..bone_count as u32 {
            let address = poses + stride * pose + 6 * bone;
            angles.push([
                image.i16(address)?,
                image.i16(address + 2)?,
                image.i16(address + 4)?,
            ]);
        }
    }
    writeln!(
        out,
        "/// Pose angles of {name}: {bone_count} bones per pose.\nstatic {upper}_POSES: [[i16; 3]; {}] = {angles:?};\n",
        angles.len()
    )?;

    let roots = image.u32(ROOT_TABLES + 4 * index)?;
    let offsets = values(image, roots, POSE_COUNT as usize, 12, |image, address| {
        Ok([
            image.f32(address)?,
            image.f32(address + 4)?,
            image.f32(address + 8)?,
        ])
    })?;
    writeln!(
        out,
        "/// Root offsets per pose of {name}.\nstatic {upper}_ROOTS: [[f32; 3]; {}] = {offsets:?};\n",
        offsets.len()
    )?;

    let part_count = usize::try_from(image.i16(PART_COUNTS + 2 * index)?)?;
    let parts = image.u32(PART_RECORDS + 4 * index)?;
    writeln!(
        out,
        "/// Model parts of {name}.\nstatic {upper}_PARTS: [Part; {part_count}] = ["
    )?;
    for part in 0..part_count as u32 {
        let record = parts + 8 * part;
        writeln!(
            out,
            "    Part {{\n        object: {},\n        kind: {},\n        rotation_bone: {},\n        position_bone: {},\n    }},",
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 4)?,
            image.i16(record + 6)?,
        )?;
    }
    writeln!(out, "];\n")?;

    let set = MODEL_SETS + 0x18 * index;
    let scripts = image.u32(set)?;
    writeln!(
        out,
        "/// Animation scripts of {name}, by rider state.\nstatic {upper}_SCRIPTS: [[[u8; 4]; 64]; 32] = ["
    )?;
    for state in 0..32 {
        let commands = (0..64)
            .map(|command| {
                let bytes = image.bytes(scripts + 0x100 * state + 4 * command, 4)?;
                Ok([
                    bytes.first().copied().unwrap_or(0),
                    bytes.get(1).copied().unwrap_or(0),
                    bytes.get(2).copied().unwrap_or(0),
                    bytes.get(3).copied().unwrap_or(0),
                ])
            })
            .collect::<Result<Vec<_>>>()?;
        writeln!(out, "    {commands:?},")?;
    }
    writeln!(out, "];\n")?;
    let state_poses = values(image, set + 4, 5, 4, |image, address| image.u32(address))?;
    writeln!(
        out,
        "/// Skeleton, poses, parts and scripts of {name}.\npub(crate) static {upper}: Rider = Rider {{\n    bones: &{upper}_BONES,\n    poses: &{upper}_POSES,\n    roots: &{upper}_ROOTS,\n    parts: &{upper}_PARTS,\n    scripts: &{upper}_SCRIPTS,\n    state_poses: {state_poses:?},\n}};\n"
    )?;
    Ok(())
}

/// Names the rider states in state order, as `RiderState` variants.
const RIDER_STATES: [&str; 32] = [
    "Still",
    "Ride",
    "Crouch",
    "Jump",
    "JumpRight",
    "JumpLeft",
    "LipJump",
    "Land",
    "Stumble",
    "StumbleMirrored",
    "Crash",
    "Fall",
    "CrashBack",
    "RecoverBack",
    "WallCrash",
    "Recover",
    "Start",
    "CarveLeft",
    "CarveRight",
    "GetUpFirst",
    "GetUpSecond",
    "GetUpThird",
    "Brake",
    "SpinLeft",
    "SpinRight",
    "GetUpSlow",
    "FinishPose",
    "ResultBest",
    "FinishTurn",
    "ResultPoor",
    "ResultGood",
    "ResultWorst",
];

/// Returns the `RiderState` variant of a state byte.
pub(super) fn rider_state(raw: u8) -> Result<String> {
    RIDER_STATES
        .get(usize::from(raw))
        .map(|name| format!("RiderState::{name}"))
        .with_context(|| format!("rider state {raw:#x} has no handler"))
}

/// Writes the per-state rider tables.
fn write_rider_tables(image: &ExecutableImage, out: &mut String) -> Result<()> {
    let modes = image
        .bytes(CAMERA_MODES.0, CAMERA_MODES.1)?
        .iter()
        .map(|mode| match mode {
            0 => Ok("CameraYaw::Keep"),
            1 => Ok("CameraYaw::FollowMotion"),
            2 => Ok("CameraYaw::FollowSlope"),
            other => bail!("camera yaw mode {other} is unknown"),
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Camera yaw mode per rider state.\npub(crate) static CAMERA_MODES: [CameraYaw; {}] = [\n{}];\n",
        modes.len(),
        modes
            .iter()
            .map(|mode| format!("    {mode},\n"))
            .collect::<String>()
    )?;
    let thresholds = values(
        image,
        SHADOW_HEIGHTS.0,
        SHADOW_HEIGHTS.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Height above the ground in world units above which a rider state shows the board shadow, `0` for never.\npub(crate) static SHADOW_HEIGHTS: [i16; {}] = {thresholds:?};\n",
        thresholds.len()
    )?;
    let stumbles = image.bytes(STUMBLE_STATES.0, STUMBLE_STATES.1)?;
    let mut rows = String::new();
    for row in stumbles.chunks(9) {
        let responses = row
            .iter()
            .map(|value| match value {
                0xff => Ok("WallResponse::Ignore".to_string()),
                0xfe => Ok("WallResponse::Slow".to_string()),
                state => Ok(format!("WallResponse::State({})", rider_state(*state)?)),
            })
            .collect::<Result<Vec<_>>>()?;
        writeln!(rows, "    [{}],", responses.join(", "))?;
    }
    writeln!(
        out,
        "/// Wall response per rider state, indexed by speed class plus three times the impact class.\npub(crate) static STUMBLE_STATES: [[WallResponse; 9]; {}] = [\n{rows}];\n",
        stumbles.len() / 9
    )?;
    let sounds = values(
        image,
        BOARD_SOUNDS.0,
        BOARD_SOUNDS.1,
        2,
        |image, address| image.i16(address),
    )?;
    writeln!(
        out,
        "/// Board loop sound per rider state, `0` for silence.\npub(crate) static BOARD_SOUNDS: [i16; {}] = {sounds:?};\n",
        sounds.len()
    )?;
    let masks = values(image, PAD_MASKS.0, PAD_MASKS.1, 2, |image, address| {
        image.u16(address)
    })?;
    writeln!(
        out,
        "/// Pad masks of the animation script wait command.\npub(crate) static PAD_MASKS: [u16; {}] = [{}];\n",
        masks.len(),
        masks
            .iter()
            .map(|mask| format!("{mask:#x}"))
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    Ok(())
}

/// Writes the texture slots and the sprite coordinate tables.
fn write_textures(image: &ExecutableImage, out: &mut String) -> Result<()> {
    writeln!(
        out,
        "/// Texture slots of the course models.\npub(crate) static TEXTURE_SLOTS: [TextureSlot; {}] = [",
        TEXTURE_SLOTS.1
    )?;
    for slot in 0..TEXTURE_SLOTS.1 as u32 {
        let record = TEXTURE_SLOTS.0 + 0x4c * slot;
        let name = image.string_pointer(record + 0x2c)?.replace(".tim", ".tex");
        let depth = image.u32(record + 4)?;
        ensure!(depth <= 2, "texture slot {slot} has depth {depth}");
        // VRAM words hold 4 texels at depth 0, 2 at depth 1 and 1 at depth 2.
        let shift = 2 - depth;
        let depth_name = ["Indexed4", "Indexed8", "Direct15"]
            .get(depth as usize)
            .context("texture slot depth has no name")?;
        let x = image.u32(record + 0x10)?;
        let y = image.u32(record + 0x14)?;
        let width = image.u32(record + 0x18)?;
        let height = image.u32(record + 0x1c)?;
        let page_x = (x >> 6) & 0xf;
        let page_y = (y >> 8) & 1;
        writeln!(
            out,
            "    TextureSlot {{\n        name: {name:?},\n        depth: TextureDepth::{depth_name},\n        page_x: {page_x},\n        page_y: {page_y},\n        origin: [{}, {}],\n        size: [{}, {}],\n        blend: {},\n    }},",
            (x - page_x * 0x40) << shift,
            y - page_y * 0x100,
            width << shift,
            height,
            image.u32(record + 0x34)?,
        )?;
    }
    writeln!(out, "];\n")?;
    let balloon = values(image, BALLOON_UVS.0, BALLOON_UVS.1, 8, |image, address| {
        Ok([image.f32(address)?, image.f32(address + 4)?])
    })?;
    writeln!(
        out,
        "/// Balloon texture coordinates by corner: bit 1 selects the right edge, bit 0 the bottom edge.\npub(crate) static BALLOON_UVS: [[f32; 2]; {}] = {balloon:?};\n",
        balloon.len()
    )?;
    let colors = values(
        image,
        BALLOON_COLORS.0,
        BALLOON_COLORS.1,
        4,
        |image, address| image.u32(address),
    )?;
    writeln!(
        out,
        "/// Balloon tint `0xAARRGGBB` per low nibble of the draw parameter.\npub(crate) static BALLOON_COLORS: [u32; {}] = [{}];\n",
        colors.len(),
        colors
            .iter()
            .map(|color| format!("{color:#010x}"))
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    let frames = SPRAY_FRAMES
        .iter()
        .map(|address| values(image, *address, 8, 4, |image, address| image.f32(address)))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Spray frame texture coordinates: four corners of U, V.\npub(crate) static SPRAY_FRAMES: [[f32; 8]; {}] = {frames:?};\n",
        frames.len()
    )?;
    Ok(())
}

/// Reads a NUL-terminated byte string.
pub(super) fn byte_string(image: &ExecutableImage, address: u32) -> Result<Vec<u8>> {
    Ok(image.c_string(address)?.chars().map(|c| c as u8).collect())
}

/// Formats a byte string as a Rust byte string literal.
pub(super) fn byte_literal(bytes: &[u8]) -> String {
    let mut literal = String::from("b\"");
    for byte in bytes {
        match byte {
            b'"' => literal.push_str("\\\""),
            b'\\' => literal.push_str("\\\\"),
            0x20..=0x7e => literal.push(char::from(*byte)),
            _ => literal.push_str(&format!("\\x{byte:02x}")),
        }
    }
    literal.push('"');
    literal
}

/// Writes the font, labels, menus, sky and HUD sprite tables.
fn write_hud(image: &ExecutableImage, out: &mut String) -> Result<()> {
    let (first, last) = GLYPH_CODES;
    writeln!(
        out,
        "/// First font code of [`GLYPHS`].\npub(crate) const FIRST_GLYPH: u8 = {first:#x};\n\n/// Font glyphs of codes `FIRST_GLYPH..`; codes `0x28..=0x2b` center on the pen.\npub(crate) static GLYPHS: [Glyph; {}] = [",
        usize::from(last - first) + 1
    )?;
    for code in first..=last {
        let record = GLYPHS + (u32::from(code) * 2 - 0x20) * 4;
        let origin = image.u16(record)?;
        writeln!(
            out,
            "    Glyph {{\n        origin: [{}, {}],\n        size: [{}, {}],\n    }},",
            origin & 0xff,
            origin >> 8,
            image.u16(record + 4)?,
            image.u16(record + 6)?,
        )?;
    }
    writeln!(out, "];\n")?;

    for (item, doc, address) in LABELS {
        let bytes = byte_string(image, address)?;
        writeln!(
            out,
            "/// {doc}.\npub(crate) static {item}: &[u8] = {};\n",
            byte_literal(&bytes)
        )?;
    }
    writeln!(
        out,
        "/// Menus: pause, timed pause, options, ghost, surface and result.\npub(crate) static MENUS: [Menu; {}] = [",
        MENUS.1
    )?;
    for menu in 0..MENUS.1 as u32 {
        let record = MENUS.0 + 0x14 * menu;
        writeln!(
            out,
            "    Menu {{\n        x: {},\n        y: {},\n        frame: [{}, {}, {}, {}],\n    }},",
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 6)?,
            image.i16(record + 8)?,
            image.i16(record + 0xa)?,
            image.i16(record + 0xc)?,
        )?;
    }
    writeln!(out, "];\n")?;

    let sky = SKY_UVS
        .iter()
        .map(|address| values(image, *address, 8, 4, |image, address| image.f32(address)))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Sky tile texture coordinates of the left and the right tile half: four corners of U, V.\npub(crate) static SKY_UVS: [[f32; 8]; 2] = {sky:?};\n"
    )?;
    for (prefix, address, count) in SKY_BANDS {
        writeln!(
            out,
            "/// Sky gradient bands of the {} run.\npub(crate) static {prefix}_SKY_BANDS: [SkyBand; {count}] = [",
            if prefix == "GOLD" { "Gold Saucer" } else { "story" }
        )?;
        for band in 0..count as u32 {
            let record = address + 12 * band;
            let top = image.bytes(record + 4, 3)?;
            let bottom = image.bytes(record + 8, 3)?;
            writeln!(
                out,
                "    SkyBand {{\n        offset: {},\n        height: {},\n        top: {top:?},\n        bottom: {bottom:?},\n    }},",
                image.i16(record)?,
                image.i16(record + 2)?,
            )?;
        }
        writeln!(out, "];\n")?;
    }

    writeln!(
        out,
        "/// HUD sprites: result ranks `0..=7` and the record stamps `8..=11`.\npub(crate) static HUD_SPRITES: [HudSprite; {}] = [",
        HUD_SPRITES.1
    )?;
    for sprite in 0..HUD_SPRITES.1 as u32 {
        let record = HUD_SPRITES.0 + 0x24 * sprite;
        let stream_pointer = image.u32(record + 0x20)?;
        let stream = HUD_STREAMS
            .iter()
            .position(|pointer| *pointer == stream_pointer)
            .with_context(|| format!("HUD sprite {sprite} uses stream {stream_pointer:#x}"))?;
        writeln!(
            out,
            "    HudSprite {{\n        rect: [{}, {}, {}, {}],\n        uv: [{:?}, {:?}, {:?}, {:?}],\n        stream: {stream},\n    }},",
            image.i32(record)?,
            image.i32(record + 4)?,
            image.i32(record + 8)?,
            image.i32(record + 0xc)?,
            image.f32(record + 0x10)?,
            image.f32(record + 0x14)?,
            image.f32(record + 0x18)?,
            image.f32(record + 0x1c)?,
        )?;
    }
    writeln!(out, "];\n")?;
    Ok(())
}
