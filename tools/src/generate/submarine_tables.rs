//! Writes the submarine tables that only the executable holds.
//!
//! The submarine module builds most of its tables at start from immediate
//! operands: the tuning values, the camera presets, the mission enemies and
//! paths and the HUD sprite records. The command runs the two
//! initialisation functions on the [`Machine`] and reads the tables from the
//! resulting memory, together with the map strings, models and square root
//! tables of the data section. It writes them as typed Rust statics to the
//! submarine crate's `data` module; the types live in the crate's `tables`
//! module. The HUD records come from the executable of each language.

use super::{
    image::ExecutableImage,
    submarine_hud::{HudExecutable, ENGLISH, FRENCH, GERMAN, SPANISH},
    x86::{argument, CallResult, Machine},
};

use anyhow::{ensure, Context, Result};
use clap::Args;
use std::{fmt::Write, path::PathBuf};

/// Selects the executable and the output file.
#[derive(Args)]
pub struct Options {
    /// Game executable.
    #[arg(long)]
    exe: PathBuf,
    /// Game executable of the French release.
    #[arg(long)]
    fr_exe: PathBuf,
    /// Game executable of the German release.
    #[arg(long)]
    de_exe: PathBuf,
    /// Game executable of the Spanish release.
    #[arg(long)]
    es_exe: PathBuf,
    /// Output Rust file.
    #[arg(
        long,
        default_value = "crates/lifestream-minigame-submarine/src/data.rs"
    )]
    output: PathBuf,
}

/// Module initialisation that fills the tuning, mission and path tables.
const INIT_FUNCTION: u32 = 0x0077_f56d;
/// Graphics mode the tables assume.
const GRAPHICS_MODE: u32 = 2;

/// Mission header of the data section.
const HEADER: u32 = 0x0098_84f8;
/// Working path array whose arrival distance and speed stay in place.
const PATH_PARAMETERS: u32 = 0x0098_8cf8;
/// Map string of each mission; enemies and path follow at fixed offsets.
const MISSIONS: [u32; 6] = [
    0x0099_6f10,
    0x0099_4708,
    0x0099_1f00,
    0x0098_f6f8,
    0x0098_cef0,
    0x0098_a6e8,
];
/// Offset of the enemy records from the map string.
const ENEMY_OFFSET: u32 = 0x105c;
/// Offset of the path nodes from the map string.
const PATH_OFFSET: u32 = 0x1808;
/// Model records: vertex, triangle and color pointers and triangle count.
const MODELS: (u32, usize) = (0x0098_9cf8, 4);
/// Square root table by normalised value `0..=0xff`.
const SQRT_TABLE: u32 = 0x0098_9cd8;
/// Reciprocal square root table by normalised value `0..=0xff`.
const RSQRT_TABLE: u32 = 0x0098_9e58;

/// Camera presets, `0x38` bytes each.
const CAMERA_PRESETS: (u32, usize) = (0x0098_7220, 5);
/// Speed per speed step, `i32`.
const SPEEDS: (u32, usize) = (0x0098_70b0, 19);
/// Tilt tables by tilt counter `-16..=16`: pitch, yaw, roll, camera roll.
const TILTS: [(&str, u32); 4] = [
    ("PITCH_TILTS", 0x0098_7100),
    ("YAW_TILTS", 0x0098_7148),
    ("ROLL_TILTS", 0x0098_7190),
    ("BANK_TILTS", 0x0098_71d8),
];
/// Mine model: six vertices of four `i16`, eight triangles and colors.
const MINE_MODEL: (u32, u32, u32) = (0x0098_7408, 0x0098_7438, 0x0098_7458);
/// Torpedo state colors, four `u32` per state.
const TORPEDO_COLORS: (u32, usize) = (0x0098_7478, 20);
/// Torpedo trail colors from the torpedo to the trail end.
const TRAIL_COLORS: (u32, usize) = (0x0098_74c8, 6);

/// Sonar sweep frames, six `u16`.
const SWEEP_FRAMES: u32 = 0x00e9_9590;
/// Sheet that each HUD stream handle of [`HudExecutable::sheets`] draws.
const SHEET_NAMES: [&str; 25] = [
    "Hud",
    "Hud",
    "Hud",
    "Hud",
    "Hud",
    "HudOpaque",
    "HudOpaque",
    "HudOpaque",
    "HudOpaque",
    "HudOpaque",
    "HudLate",
    "HudLate",
    "HudLate",
    "HudLate",
    "HudLate",
    "Text",
    "Text",
    "Text",
    "Text",
    "Text",
    "TextOpaque",
    "TextOpaque",
    "TextOpaque",
    "TextOpaque",
    "TextOpaque",
];

/// HUD sprite groups: constant name, doc, record count and whether the record
/// carries corner colors. The first records are in [`HudExecutable::groups`];
/// the last nine groups are the text groups and the warnings.
const SPRITES: &[(&str, &str, usize, bool)] = &[
    ("FRAME", "Static frame pieces.", 8, false),
    (
        "FRAME_LOWER",
        "Static frame pieces of the lower half.",
        8,
        false,
    ),
    (
        "PITCH_LAMP",
        "Pitch lamp; its palette lights while the submarine pitches.",
        1,
        false,
    ),
    ("PITCH_SCALE", "Pitch scale bars.", 2, false),
    ("PITCH_NEEDLE", "Pitch needle.", 1, false),
    ("SPEED_NEEDLE", "Speed needle.", 1, false),
    (
        "SPEED_SIGN",
        "Speed sign: forward, reverse or stop.",
        1,
        false,
    ),
    (
        "SPEED_DIGITS",
        "Speed digits: hundreds, tens and ones.",
        3,
        false,
    ),
    ("DEPTH_NEEDLE", "Depth needle.", 1, false),
    ("DEPTH_DIGITS", "Depth digits: thousands to ones.", 4, false),
    (
        "COMPASS",
        "Compass strip: main part, wrapped part and marker.",
        3,
        false,
    ),
    ("HULL_LABEL", "Hull label.", 1, false),
    ("SONAR_LABEL", "Sonar label.", 1, false),
    ("SONAR_SCREEN", "Sonar screen background.", 1, false),
    ("SONAR_SWEEP", "Sonar sweep line.", 1, true),
    ("RADAR_LABEL", "Radar label.", 1, false),
    ("RADAR_SCREEN", "Radar screen background.", 1, false),
    ("RADAR_SWEEP", "Radar sweep line.", 1, true),
    ("RADAR_FRAME", "Radar frame.", 1, false),
    (
        "LAMPS",
        "Blinking lamps: three pairs of base and light.",
        2,
        false,
    ),
    (
        "LAMPS_SECOND",
        "Blinking lamps of the second pair.",
        2,
        false,
    ),
    ("LAMPS_THIRD", "Blinking lamps of the third pair.", 2, false),
    ("TUBES", "Torpedo tube labels and states.", 8, false),
    (
        "TIMER",
        "Timer frame and digits: minutes, seconds tens and ones.",
        6,
        false,
    ),
    ("BANNER", "Mission start banner.", 1, false),
    ("PAUSE_MENU", "Pause menu labels.", 5, false),
    (
        "PAUSE_CURSOR",
        "Pause menu cursor and option labels.",
        3,
        false,
    ),
    ("PAUSE_TEXT", "Pause text without options.", 5, false),
    ("SUCCESS_TEXT", "Mission success text.", 15, false),
    ("FAILURE_TEXT", "Mission failure text.", 17, false),
    ("TIME_UP_TEXT", "Time up text.", 9, false),
    ("TALLY_TEXT", "Enemy tally text.", 11, false),
    ("SCORE_TEXT", "Score text.", 10, false),
    (
        "WARNINGS",
        "Warnings: collision, mine, lock-on and torpedo.",
        4,
        false,
    ),
];

/// Number of groups at the end of [`SPRITES`] with record indices that differ per language.
const TEXT_GROUPS: usize = 9;

/// Returns the call result of a callee during emulation.
fn handle_call(executable: &HudExecutable, target: u32, machine: &Machine) -> Result<CallResult> {
    Ok(if target == executable.copy {
        CallResult::Copy {
            length: argument(machine, 0),
            target: argument(machine, 1),
            source: argument(machine, 2),
        }
    } else if target == executable.graphics_mode {
        CallResult::Return(GRAPHICS_MODE)
    } else if target == executable.stack_probe {
        CallResult::StackProbe
    } else {
        CallResult::Return(0)
    })
}

/// Runs the initialisation functions and returns the memory.
fn emulate(image: &ExecutableImage) -> Result<Machine<'_>> {
    let mut machine = Machine::new(image);
    machine
        .run(INIT_FUNCTION, &|target, machine| {
            handle_call(&ENGLISH, target, machine)
        })
        .context("module initialisation")?;
    run_hud(&mut machine, &ENGLISH)?;
    Ok(machine)
}

/// Runs the HUD initialisation of an executable.
fn run_hud(machine: &mut Machine, executable: &HudExecutable) -> Result<()> {
    // Stream handles read as their own address so that each sprite record
    // names its sheet.
    for address in executable.sheets {
        machine.write(address, address, 4);
    }
    machine
        .run(executable.function, &|target, machine| {
            handle_call(executable, target, machine)
        })
        .context("HUD initialisation")
}

/// Writes the submarine tables.
pub fn run(options: Options) -> Result<()> {
    let image = ExecutableImage::read(&options.exe)?;
    let machine = emulate(&image)?;
    let mut out = String::new();
    writeln!(
        out,
        "//! Holds the submarine tables that only the executable holds.\n//!\n//! `cargo run -p tools -- gen submarine-tables` writes this file. The types\n//! live in [`crate::tables`].\n\nuse crate::tables::{{\n    CameraPreset, EnemyStart, HudLanguage, HudSprite, Mission, MissionHeader, Model, PathNode,\n    PathParameters, PlayerStart, SpriteSheet,\n}};\n"
    )?;
    write_header(&image, &mut out)?;
    write_missions(&machine, &mut out)?;
    write_models(&image, &machine, &mut out)?;
    write_tuning(&machine, &mut out)?;
    write_groups(&mut out)?;
    write_hud(&machine, &ENGLISH, &mut out)?;
    for (path, executable) in [
        (&options.fr_exe, &FRENCH),
        (&options.de_exe, &GERMAN),
        (&options.es_exe, &SPANISH),
    ] {
        let image = ExecutableImage::read(path)?;
        let mut machine = Machine::new(&image);
        run_hud(&mut machine, executable)?;
        write_hud(&machine, executable, &mut out)?;
    }
    write_hull(&machine, &mut out)?;
    std::fs::write(&options.output, out)
        .with_context(|| format!("{}", options.output.display()))?;
    println!("wrote {}", options.output.display());
    Ok(())
}

/// Returns the `i32` values at `address`.
fn i32s(machine: &Machine, address: u32, count: usize) -> Vec<i32> {
    (0..count as u32)
        .map(|index| machine.i32(address + 4 * index))
        .collect()
}

/// Returns the `i16` values at `address`.
fn i16s(machine: &Machine, address: u32, count: usize) -> Vec<i16> {
    (0..count as u32)
        .map(|index| machine.i16(address + 2 * index))
        .collect()
}

/// Writes the player start literal of the record at `address`.
fn player_start(machine: &Machine, address: u32) -> String {
    let values = i32s(machine, address, 10);
    format!(
        "PlayerStart {{ position: [{}, {}, {}], hull: {}, angles: [{}, {}, {}], speed_scale: {}, camera: {}, model: {} }}",
        values[0],
        values[1],
        values[2],
        values[4],
        machine.i16(address + 0x14),
        machine.i16(address + 0x16),
        machine.i16(address + 0x18),
        values[7],
        values[8],
        values[9],
    )
}

/// Writes the mission header and the path parameters.
fn write_header(image: &ExecutableImage, out: &mut String) -> Result<()> {
    // The header lies in the data section; the initialisation does not
    // change it.
    let machine = Machine::new(image);
    let values = i32s(&machine, HEADER, 10);
    writeln!(
        out,
        "/// Mission header of every mission.\npub(crate) static HEADER: MissionHeader = MissionHeader {{\n    time_limit: {},\n    height_offset: {},\n    floor: {},\n    mine_count: {},\n    player_torpedo_speed: {},\n    enemy_torpedo_speed: {},\n    player: {},\n}};\n",
        values[0],
        values[1],
        values[2],
        values[3],
        values[6],
        values[9],
        player_start(&machine, HEADER + 0x2c),
    )?;
    writeln!(
        out,
        "/// Arrival distance and speed per path node slot.\npub(crate) static PATH_PARAMETERS: [PathParameters; 128] = ["
    )?;
    for node in 0..128u32 {
        let record = PATH_PARAMETERS + node * 0x20;
        writeln!(
            out,
            "    PathParameters {{ radius: {}, speed: {} }},",
            machine.i32(record + 0x10),
            machine.i32(record + 0x14)
        )?;
    }
    writeln!(out, "];\n")?;
    Ok(())
}

/// Writes the six missions.
fn write_missions(machine: &Machine, out: &mut String) -> Result<()> {
    writeln!(
        out,
        "/// Missions: `0` story, `1..=5` Gold Saucer and debug missions.\npub(crate) static MISSIONS: [Mission; 6] = ["
    )?;
    for map in MISSIONS {
        writeln!(out, "    Mission {{\n        heights: [")?;
        for row in 0..64u32 {
            let digits: Vec<String> = (0..64u32)
                .map(|column| {
                    let byte = machine.byte(map + row * 64 + column);
                    byte.wrapping_sub(b'0').to_string()
                })
                .collect();
            writeln!(out, "            [{}],", digits.join(", "))?;
        }
        writeln!(out, "        ],\n        enemies: [")?;
        for slot in 0..12u32 {
            let record = map + ENEMY_OFFSET + slot * 0x30;
            let values = i32s(machine, record, 12);
            // The start flags hold only the active bit `1`.
            ensure!(
                matches!(values[9], 0 | 1),
                "enemy start flags {:#x} hold more than the active bit",
                values[9]
            );
            writeln!(
                out,
                "            EnemyStart {{ position: [{}, {}, {}], hull: {}, angles: [{}, {}, {}], speed: {}, target_speed: {}, active: {}, model: {}, node: {} }},",
                values[0],
                values[1],
                values[2],
                values[4],
                machine.i16(record + 0x14),
                machine.i16(record + 0x16),
                machine.i16(record + 0x18),
                values[7],
                values[8],
                values[9] == 1,
                values[10],
                values[11],
            )?;
        }
        writeln!(out, "        ],\n        path: [")?;
        for node in 0..128u32 {
            let values = i32s(machine, map + PATH_OFFSET + node * 0x20, 7);
            writeln!(
                out,
                "            PathNode {{ position: [{}, {}, {}], next: {} }},",
                values[0], values[1], values[2], values[6]
            )?;
        }
        writeln!(out, "        ],\n    }},")?;
    }
    writeln!(out, "];\n")?;
    Ok(())
}

/// Writes the models and the square root tables.
fn write_models(image: &ExecutableImage, emulated: &Machine, out: &mut String) -> Result<()> {
    let machine = Machine::new(image);
    let mut items = Vec::new();
    for index in 0..MODELS.1 as u32 {
        let record = MODELS.0 + index * 16;
        let vertices = machine.read(record, 4);
        let triangles = machine.read(record + 4, 4);
        let colors = machine.read(record + 8, 4);
        let count = machine.read(record + 12, 4);
        let faces: Vec<[u8; 3]> = (0..count)
            .map(|face| {
                let word = machine.read(triangles + 4 * face, 4);
                [word as u8, (word >> 8) as u8, (word >> 16) as u8]
            })
            .collect();
        let vertex_count = faces
            .iter()
            .flat_map(|face| face.iter())
            .map(|vertex| u32::from(*vertex) + 1)
            .max()
            .unwrap_or(0);
        let points: Vec<String> = (0..vertex_count)
            .map(|vertex| {
                let at = vertices + 8 * vertex;
                format!(
                    "[{}, {}, {}]",
                    machine.i16(at),
                    machine.i16(at + 2),
                    machine.i16(at + 4)
                )
            })
            .collect();
        let shades: Vec<String> = (0..count)
            .map(|face| {
                let at = colors + 12 * face;
                format!(
                    "[{:#08x}, {:#08x}, {:#08x}]",
                    machine.read(at, 4) & 0xff_ffff,
                    machine.read(at + 4, 4) & 0xff_ffff,
                    machine.read(at + 8, 4) & 0xff_ffff
                )
            })
            .collect();
        let faces: Vec<String> = faces
            .iter()
            .map(|face| format!("[{}, {}, {}]", face[0], face[1], face[2]))
            .collect();
        items.push(format!(
            "    Model {{\n        vertices: &[{}],\n        triangles: &[{}],\n        colors: &[{}],\n    }},",
            points.join(", "),
            faces.join(", "),
            shades.join(", ")
        ));
    }
    writeln!(
        out,
        "/// Submarine models by model index.\npub(crate) static MODELS: [Model; {}] = [\n{}\n];\n",
        MODELS.1,
        items.join("\n")
    )?;
    for (name, address, doc) in [
        (
            "SQRT_TABLE",
            SQRT_TABLE,
            "Square roots of `0x40..=0xff` in Q12, by value minus `0x40`.",
        ),
        (
            "RSQRT_TABLE",
            RSQRT_TABLE,
            "Reciprocal square roots of `0x40..=0xff` in Q12, by value minus `0x40`.",
        ),
    ] {
        writeln!(
            out,
            "/// {doc}\npub(crate) static {name}: [u16; 256] = {:?};\n",
            (0..0x100u32)
                .map(|index| emulated.read(address + 2 * index, 2) as u16)
                .collect::<Vec<_>>()
        )?;
    }
    Ok(())
}

/// Writes the tuning values, camera presets, mine model and torpedo colors.
fn write_tuning(machine: &Machine, out: &mut String) -> Result<()> {
    let scalars: [(&str, &str, &str, u32); 11] = [
        ("FRONT_LIMIT", "i32", "Smallest dot product with the view axis, in Q12, of an enemy in front of the submarine.", 0x0098_7018),
        ("FACING_LIMIT", "i32", "Smallest dot product, in Q12, of an enemy that faces the submarine.", 0x0098_701c),
        ("TUBE_RELOAD", "i32", "Torpedo tube reload time in ticks.", 0x0098_7028),
        ("SHAKE_KICK", "i32", "Shake amplitude added per hit.", 0x0098_7040),
        ("SHAKE_DECAY", "i32", "Shake amplitude change per tick.", 0x0098_7044),
        ("INITIAL_FOCAL_LENGTH", "i32", "Focal length in pixels before the first camera preset.", 0x0098_7078),
        ("INITIAL_SPEED_STEP", "i32", "Speed step at start, an index into [`SPEEDS`].", 0x0098_73d8),
        ("TRAIL_PERIOD", "i32", "Ticks between two torpedo trail samples.", 0x0098_74e8),
        ("SHAKE_SPEED_X", "i16", "Horizontal shake phase step per tick in angle units.", 0x0098_7048),
        ("SHAKE_SPEED_Y", "i16", "Vertical shake phase step per tick in angle units.", 0x0098_704c),
        ("UP_AXIS", "i32x3", "Up axis in Q12: the cross product reference of target headings.", 0x0098_7090),
    ];
    for (name, kind, doc, address) in scalars {
        let (ty, value) = match kind {
            "i16" => ("i16".to_string(), machine.i16(address).to_string()),
            "i16x2" => (
                "[i16; 2]".to_string(),
                format!("{:?}", i16s(machine, address, 2)),
            ),
            "i32x3" => (
                "[i32; 3]".to_string(),
                format!("{:?}", i32s(machine, address, 3)),
            ),
            _ => ("i32".to_string(), machine.i32(address).to_string()),
        };
        writeln!(out, "/// {doc}\npub(crate) const {name}: {ty} = {value};\n")?;
    }
    writeln!(
        out,
        "/// Second and third heading references in Q12 when the target lies on the up axis.\npub(crate) const FALLBACK_AXES: [[i32; 3]; 2] = [{:?}, {:?}];\n",
        i32s(machine, 0x0098_70a0, 3),
        i32s(machine, 0x0098_7080, 3)
    )?;
    writeln!(
        out,
        "/// Speed per speed step in Q12 world units per tick before the speed scale.\npub(crate) const SPEEDS: [i32; {}] = {:?};\n",
        SPEEDS.1,
        i32s(machine, SPEEDS.0, SPEEDS.1)
    )?;
    for (name, address) in TILTS {
        writeln!(
            out,
            "/// Tilt in angle units per tilt counter `-16..=16`.\npub(crate) const {name}: [i16; 33] = {:?};\n",
            i16s(machine, address, 33)
        )?;
    }
    writeln!(
        out,
        "/// Camera presets: chase, close chase, high, cockpit and rear.\npub(crate) static CAMERA_PRESETS: [CameraPreset; {}] = [",
        CAMERA_PRESETS.1
    )?;
    for preset in 0..CAMERA_PRESETS.1 as u32 {
        let values = i32s(machine, CAMERA_PRESETS.0 + preset * 0x38, 13);
        writeln!(
            out,
            "    CameraPreset {{ angles: [{}, {}, {}], distance: {}, focal_length: {}, follow_tilt: {}, rear: {}, tube_side: {}, tube_up: {}, lock_range: {}, pulse_width: {}, pulse_speed: {} }},",
            values[0], values[1], values[2], values[4], values[5], values[6], values[7], values[8], values[9], values[10], values[11], values[12]
        )?;
    }
    writeln!(out, "];\n")?;
    let (vertices, triangles, colors) = MINE_MODEL;
    let points: Vec<String> = (0..6u32)
        .map(|vertex| format!("{:?}", i16s(machine, vertices + 8 * vertex, 3)))
        .collect();
    let faces: Vec<String> = (0..8u32)
        .map(|face| {
            let word = machine.read(triangles + 4 * face, 4);
            format!(
                "[{}, {}, {}]",
                word as u8,
                (word >> 8) as u8,
                (word >> 16) as u8
            )
        })
        .collect();
    writeln!(
        out,
        "/// Mine vertices in world units.\npub(crate) const MINE_VERTICES: [[i16; 3]; 6] = [{}];\n\n/// Mine triangles as vertex indices.\npub(crate) const MINE_TRIANGLES: [[u8; 3]; 8] = [{}];\n\n/// Mine triangle colors `0x00BBGGRR`.\npub(crate) const MINE_COLORS: [u32; 8] = {:?};\n",
        points.join(", "),
        faces.join(", "),
        (0..8u32)
            .map(|face| machine.read(colors + 4 * face, 4))
            .collect::<Vec<_>>()
    )?;
    for (name, (address, count), doc) in [
        ("TORPEDO_COLORS", TORPEDO_COLORS, "Torpedo head colors `0xAARRGGBB`, four per state: running, homing, sinking, hit and expired."),
        ("TRAIL_COLORS", TRAIL_COLORS, "Torpedo trail colors `0xAARRGGBB` from the head backwards."),
    ] {
        writeln!(
            out,
            "/// {doc}\npub(crate) const {name}: [u32; {count}] = [{}];\n",
            (0..count as u32)
                .map(|index| format!("{:#010x}", machine.read(address + 4 * index, 4)))
                .collect::<Vec<_>>()
                .join(", ")
        )?;
    }
    Ok(())
}

/// Writes the group constants whose record indices all languages share.
fn write_groups(out: &mut String) -> Result<()> {
    let mut index = 0;
    for (name, doc, count, _) in &SPRITES[..SPRITES.len() - TEXT_GROUPS] {
        writeln!(
            out,
            "/// {doc} First index into [`HudLanguage::sprites`](crate::tables::HudLanguage::sprites).\npub(crate) const {name}: usize = {index};\n",
        )?;
        index += count;
    }
    Ok(())
}

/// Writes the HUD records and the text groups of an executable.
fn write_hud(machine: &Machine, executable: &HudExecutable, out: &mut String) -> Result<()> {
    let shared = SPRITES.len() - TEXT_GROUPS;
    let mut records = Vec::new();
    let mut texts = Vec::new();
    for (group, ((_, _, count, colored), first)) in
        SPRITES.iter().zip(executable.groups).enumerate()
    {
        // The warnings keep their count in every language.
        let count = group
            .checked_sub(shared)
            .and_then(|text| executable.text_counts.get(text))
            .copied()
            .unwrap_or(*count);
        if group >= shared {
            texts.push((records.len(), count));
        }
        let stride = if *colored { 0x34 } else { 0x24 };
        for index in 0..count as u32 {
            let record = first + index * stride;
            let (colors, stream) = if *colored {
                (
                    [0, 1, 2, 3].map(|corner| machine.read(record + 0x10 + 4 * corner, 4)),
                    record + 0x24,
                )
            } else {
                ([0x80ff_ffff; 4], record + 0x14)
            };
            let handle = machine.read(stream, 4);
            let sheet = executable
                .sheets
                .iter()
                .zip(SHEET_NAMES)
                .find(|(address, _)| **address == handle)
                .map(|(_, sheet)| sheet)
                .with_context(|| format!("sprite {record:#x} has no known stream"))?;
            records.push(format!(
                "    HudSprite {{ position: [{}, {}], size: [{}, {}], uv: [{}, {}], palette: {}, colors: [{}], sheet: SpriteSheet::{sheet} }},",
                machine.i16(record),
                machine.i16(record + 2),
                machine.i16(record + 4),
                machine.i16(record + 6),
                machine.i16(record + 8),
                machine.i16(record + 10),
                machine.i16(record + 12),
                colors
                    .iter()
                    .map(|color| format!("{color:#010x}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
    }
    let group = |index: usize| texts.get(index).copied().unwrap_or((0, 0));
    let tally = group(6).0;
    let score = group(7).0;
    writeln!(
        out,
        "/// {}\npub(crate) static {}: HudLanguage = HudLanguage {{\n    sprites: &[\n{}\n    ],\n    pause_menu: {:?},\n    pause_cursor: {},\n    pause_text: {:?},\n    success_text: {:?},\n    failure_text: {:?},\n    time_up_text: {:?},\n    tally_text: {:?},\n    score_text: {:?},\n    warnings: {},\n    sunk_digits: {:?},\n    enemy_digits: {:?},\n    first_score_digit: {},\n}};\n",
        executable.doc,
        executable.name,
        records.join("\n"),
        group(0),
        group(1).0,
        group(2),
        group(3),
        group(4),
        group(5),
        group(6),
        group(7),
        group(8).0,
        executable.sunk_digits.map(|digit| tally + digit),
        executable.enemy_digits.map(|digit| tally + digit),
        score + executable.first_score_digit,
    )?;
    Ok(())
}

/// Writes the sonar sweep frames and the hull bar, which every language shares.
fn write_hull(machine: &Machine, out: &mut String) -> Result<()> {
    writeln!(
        out,
        "/// Sonar sweep frames: texture coordinate U in the low byte, V in the high byte.\npub(crate) const SWEEP_FRAMES: [u16; 6] = {:?};\n",
        (0..6u32)
            .map(|index| machine.read(SWEEP_FRAMES + 2 * index, 2) as u16)
            .collect::<Vec<_>>()
    )?;
    let bar = 0x00e9_8b28;
    writeln!(
        out,
        "/// Hull bar: position, size, corner colors `0xAARRGGBB` and depth.\npub(crate) const HULL_BAR: ([i32; 2], [i32; 2], [u32; 4], f32) = ([{}, {}], [{}, {}], [{}], {:?});\n",
        machine.i32(bar),
        machine.i32(bar + 4),
        machine.i32(bar + 8),
        machine.i32(bar + 12),
        (0..4u32)
            .map(|corner| format!("{:#010x}", machine.read(bar + 0x10 + 4 * corner, 4)))
            .collect::<Vec<_>>()
            .join(", "),
        f32::from_bits(machine.read(bar + 0x24, 4))
    )?;
    Ok(())
}
