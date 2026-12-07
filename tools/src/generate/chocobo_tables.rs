//! Writes the chocobo race tables that only the executable holds.
//!
//! The command reads the model instance lists, sprite texture lists, camera
//! presets, animated objects, sound triggers, runner stat ranges, ticket and
//! prize tables, rival name and runner tints, the screen sprites, texture lists
//! and layout tables of the HUD and the ticket and result screens, and
//! writes them as typed Rust
//! statics to the chocobo crate's `data` module. The types live in the
//! crate's `tables` module.

use super::image::ExecutableImage;

use anyhow::{ensure, Context, Result};
use clap::Args;
use std::{fmt::Write, path::PathBuf};

/// Selects the executable and the output file.
#[derive(Args)]
pub struct Options {
    /// Game executable.
    #[arg(long)]
    exe: PathBuf,
    /// Output Rust file.
    #[arg(long, default_value = "crates/lifestream-minigame-chocobo/src/data.rs")]
    output: PathBuf,
}

/// Model kind table: animation count `u16`, then 12 name pointers (HRC
/// first) in archive names, 48 bytes per kind.
const MODEL_KIND_COUNTS: u32 = 0x0096_ebe0;
/// Archive name pointers of the model kinds.
const MODEL_KIND_NAMES: u32 = 0x0096_f334;
/// Bytes per model kind record.
const MODEL_KIND_STRIDE: u32 = 0x30;

/// Course-specific table addresses and counts.
struct CourseTables {
    /// Item name prefix, `LONG` or `SHORT`.
    prefix: &'static str,
    /// Course name used in doc comments.
    name: &'static str,
    /// Model instance list: kind `u32`, blend flag `u32`.
    instances: (u32, usize),
    /// Sprite texture name pointers (split-texture graphics mode).
    sprite_textures: (u32, usize),
    /// Sprite texture index per sprite, `u32`.
    sprite_texture_index: (u32, usize),
    /// Camera presets, 20 bytes.
    camera_presets: (u32, usize),
    /// Animated objects, 16 bytes.
    objects: (u32, usize),
    /// Sound triggers, 16 bytes.
    sound_triggers: (u32, usize),
}

/// Tables of the long and the short course.
const COURSES: [CourseTables; 2] = [
    CourseTables {
        prefix: "LONG",
        name: "long",
        instances: (0x0096_fa80, 31),
        sprite_textures: (0x0096_fec0, 36),
        sprite_texture_index: (0x0096_ff50, 255),
        camera_presets: (0x0097_a120, 19),
        objects: (0x0097_2a78, 15),
        sound_triggers: (0x0096_e5e8, 21),
    },
    CourseTables {
        prefix: "SHORT",
        name: "short",
        instances: (0x0096_fb78, 35),
        sprite_textures: (0x0096_fcf0, 7),
        sprite_texture_index: (0x0097_0350, 90),
        camera_presets: (0x0097_a2a0, 16),
        objects: (0x0097_2b68, 19),
        sound_triggers: (0x0096_e758, 18),
    },
];

/// Sprites of the long course drawn with mirrored texture coordinates.
const LONG_MIRRORED_SPRITES: (u32, usize) = (0x0097_1d08, 0x35);
/// Dash and run speed base and range per class, four `i16`.
const CLASS_STATS: (u32, usize) = (0x0097_a3e0, 4);
/// Ticket prices per class and ticket count, four `u32` per class.
const TICKET_PRICES: (u32, usize) = (0x0097_a440, 4);
/// Prize candidate lists of the classes C, B, A and S: count `u32` and
/// four-byte entries.
const PRIZE_LISTS: [u32; 4] = [0x0097_c9a8, 0x0097_c968, 0x0097_c910, 0x0097_c8b0];
/// Prize item per prize slot, `u32`.
const PRIZE_ITEMS: (u32, usize) = (0x0097_bb60, 24);
/// Runner pair to ticket cell table: four `i16` per pair.
const TICKET_CELLS: (u32, usize) = (0x0097_b470, 15);
/// Name of the rival runner, eight bytes.
const RIVAL_NAME: u32 = 0x0097_c8a8;
/// Model tint per runner, four `i8`.
const RUNNER_TINTS: (u32, usize) = (0x0096_e0f0, 6);
/// Model tint per player chocobo color, four `i8`.
const PLAYER_TINTS: (u32, usize) = (0x0096_e108, 8);
/// Animation length per runner animation id, `i32`.
const ANIMATION_LENGTHS: (u32, usize) = (0x0096_ebc0, 7);

/// Screen sprite record tables of graphics mode 2 (72-byte records): item
/// name, doc comment, address and count.
const HUD_SPRITES: [(&str, &str, u32, usize); 12] = [
    (
        "TICKET_PANELS",
        "Panels of the ticket screen",
        0x0097_c1a8,
        10,
    ),
    (
        "TICKET_LABELS",
        "Labels of the ticket screen",
        0x0097_a4f8,
        11,
    ),
    (
        "PAGE_NUMBERS",
        "Runner number of the ticket screen runner page, by runner",
        0x0097_ab28,
        6,
    ),
    (
        "BACKGROUNDS",
        "Background tiles of the ticket and result screens",
        0x0097_b4e8,
        2,
    ),
    (
        "PRIZE_ICONS",
        "Tier icons beside the prize names, by prize tier",
        0x0097_bbc0,
        3,
    ),
    (
        "WINNER_BUBBLES",
        "Runner number bubbles of the result screen, by runner",
        0x0097_b800,
        6,
    ),
    (
        "RESULT_LABELS",
        "Labels of the result screen",
        0x0097_a810,
        11,
    ),
    (
        "RESULT_PANELS",
        "Panels of the result screen",
        0x0097_bc98,
        9,
    ),
    (
        "DIGITS",
        "Number digits: the first record holds `0..=6`, the second `7..=9`",
        0x0097_b578,
        2,
    ),
    (
        "RANK_NUMBERS",
        "Runner numbers of the result list, by runner",
        0x0097_b650,
        6,
    ),
    (
        "PHOTO_FINISH",
        "Crowns of the first and the second runner",
        0x0096_e8d8,
        2,
    ),
    (
        "CONTROL_MODES",
        "Automatic and manual control indicators",
        0x0096_e968,
        2,
    ),
];
/// Bytes per screen sprite record.
const HUD_SPRITE_STRIDE: u32 = 0x48;
/// Texture name pointers of the class textures (classes C, B, A and S), 10 each.
const CLASS_TEXTURES: [u32; 4] = [0x0097_1f28, 0x0097_1f00, 0x0097_1ed8, 0x0097_1f50];
/// Texture name pointers of the `class_z` textures.
const CLASS_Z_TEXTURES: (u32, usize) = (0x0097_1f78, 4);
/// Texture name pointers of the `kao` textures.
const KAO_TEXTURES: (u32, usize) = (0x0097_1f88, 11);
/// Portrait row Y per HUD slot, `i32`.
const PORTRAIT_ROWS: (u32, usize) = (0x0096_eb18, 6);
/// Bubble texture U per runner, `f32`.
const BUBBLE_U: (u32, usize) = (0x0096_eb30, 6);
/// Portrait texture U per face, `f32`.
const PORTRAIT_U: (u32, usize) = (0x0096_eb48, 7);
/// Bubble and portrait texture extents, two `f32` each.
const BUBBLE_UV_SIZE: u32 = 0x0096_eb68;
/// Portrait texture extent, two `f32`.
const PORTRAIT_UV_SIZE: u32 = 0x0096_eb70;
/// Face per runner animation (`5` entries) followed by the face per finish
/// rank (`7` entries, rank `0..=6`), `i32`.
const FACES: (u32, usize) = (0x0096_e8a8, 12);
/// Minimap dot colors per runner, four bytes.
const DOT_COLORS: (u32, usize) = (0x0096_e878, 6);
/// Minimap dot colors of the player chocobo per color, four bytes.
const PLAYER_DOT_COLORS: (u32, usize) = (0x0096_e890, 5);
/// Result list row Y per rank, `i32`.
const RESULT_ROWS: (u32, usize) = (0x0097_a4e0, 6);
/// Minimap polygon primitive; the first vertex follows the color word.
const MINIMAP_PRIMITIVE: u32 = 0x0096_e13c;
/// Stamina gauge polygon primitive; the first vertex follows the color word.
const GAUGE_PRIMITIVE: u32 = 0x0096_e164;

/// Reads the tables and writes the data module.
pub fn run(options: Options) -> Result<()> {
    let image = ExecutableImage::read(&options.exe)?;
    let mut out = String::new();
    writeln!(
        out,
        "//! Holds the chocobo race tables that only the executable holds.\n//!\n//! `cargo run -p tools -- gen chocobo-tables` writes this file. The types\n//! live in [`crate::tables`].\n\nuse crate::tables::{{\n    CameraPreset, ClassStats, CourseObject, HudSprite, ModelInstance, PrizeCandidate,\n    SoundTrigger, TicketCell,\n}};\n"
    )?;
    for course in &COURSES {
        write_course(&image, course, &mut out)?;
    }
    let mirrored = (0..LONG_MIRRORED_SPRITES.1)
        .map(|index| image.i32(LONG_MIRRORED_SPRITES.0 + 4 * index as u32))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Sprites of the long course drawn with mirrored texture coordinates.\npub(crate) static LONG_MIRRORED_SPRITES: [u16; {}] = {:?};\n",
        mirrored.len(),
        mirrored
    )?;
    write_shared(&image, &mut out)?;
    write_hud(&image, &mut out)?;
    std::fs::write(&options.output, out)
        .with_context(|| format!("{}", options.output.display()))?;
    println!("wrote {}", options.output.display());
    Ok(())
}

/// Writes the tables of a course.
fn write_course(image: &ExecutableImage, course: &CourseTables, out: &mut String) -> Result<()> {
    let prefix = course.prefix;
    let name = course.name;
    writeln!(
        out,
        "/// Model instances of the {name} course: chocobos `0..=5`, jockeys `6..=15`, then animated course objects.\npub(crate) static {prefix}_INSTANCES: [ModelInstance; {}] = [",
        course.instances.1
    )?;
    for index in 0..course.instances.1 {
        let record = course.instances.0 + 8 * index as u32;
        let kind = image.u32(record)?;
        let additive = image.u32(record + 4)? == 1;
        let kind_record = MODEL_KIND_COUNTS + kind * MODEL_KIND_STRIDE;
        let animation_count = u32::from(image.u16(kind_record)?);
        let names_record = MODEL_KIND_NAMES + kind * MODEL_KIND_STRIDE;
        let skeleton = archive_name(&image.string_pointer(names_record)?)?;
        let animations = (1..=animation_count)
            .map(|slot| archive_name(&image.string_pointer(names_record + 4 * slot)?))
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "    ModelInstance {{\n        skeleton: {skeleton:?},\n        animations: &{animations:?},\n        additive: {additive},\n    }},"
        )?;
    }
    writeln!(out, "];\n")?;

    let textures = (0..course.sprite_textures.1)
        .map(|index| {
            archive_name(&image.string_pointer(course.sprite_textures.0 + 4 * index as u32)?)
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Sprite textures of the {name} course.\npub(crate) static {prefix}_SPRITE_TEXTURES: [&str; {}] = {textures:?};\n",
        textures.len()
    )?;
    let indices = (0..course.sprite_texture_index.1)
        .map(|index| {
            let value = image.u32(course.sprite_texture_index.0 + 4 * index as u32)?;
            ensure!(
                (value as usize) < textures.len(),
                "sprite {index} uses texture {value}"
            );
            Ok(value as u8)
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Index into [`{prefix}_SPRITE_TEXTURES`] per sprite of the {name} course.\npub(crate) static {prefix}_SPRITE_TEXTURE_INDEX: [u8; {}] = {indices:?};\n",
        indices.len()
    )?;

    writeln!(
        out,
        "/// Camera presets of the {name} course, selected by the waypoint camera preset of a watched race.\npub(crate) static {prefix}_CAMERA_PRESETS: [CameraPreset; {}] = [",
        course.camera_presets.1
    )?;
    for index in 0..course.camera_presets.1 {
        let record = course.camera_presets.0 + 20 * index as u32;
        let bytes = image.bytes(record, 20)?;
        let values = (0..9)
            .map(|word| image.i16(record + 2 + 2 * word))
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "    CameraPreset {{\n        mode: {},\n        parameter: {},\n        values: {values:?},\n    }},",
            bytes.first().copied().unwrap_or(0),
            bytes.get(1).copied().unwrap_or(0)
        )?;
    }
    writeln!(out, "];\n")?;

    writeln!(
        out,
        "/// Animated objects of the {name} course.\npub(crate) static {prefix}_OBJECTS: [CourseObject; {}] = [",
        course.objects.1
    )?;
    for index in 0..course.objects.1 {
        let record = course.objects.0 + 16 * index as u32;
        let bytes = image.bytes(record, 16)?;
        let position = [
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 4)?,
        ];
        let flags = image.u16(record + 6)?;
        let step = image.i16(record + 8)?;
        let frame = image.i16(record + 10)?;
        let rotation = [
            bytes.get(12).copied().unwrap_or(0),
            bytes.get(13).copied().unwrap_or(0),
            bytes.get(14).copied().unwrap_or(0),
        ];
        let instance = bytes.get(15).copied().unwrap_or(0);
        writeln!(
            out,
            "    CourseObject {{\n        position: {position:?},\n        looped: {},\n        step: {step},\n        frame: {frame},\n        rotation: {rotation:?},\n        instance: {instance},\n    }},",
            flags & 2 != 0
        )?;
    }
    writeln!(out, "];\n")?;

    writeln!(
        out,
        "/// Sound triggers of the {name} course: sound command and six arguments.\npub(crate) static {prefix}_SOUND_TRIGGERS: [SoundTrigger; {}] = [",
        course.sound_triggers.1
    )?;
    for index in 0..course.sound_triggers.1 {
        let record = course.sound_triggers.0 + 16 * index as u32;
        let command = image.u16(record)?;
        let arguments = (0..6)
            .map(|argument| image.u16(record + 2 + 2 * argument))
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "    SoundTrigger {{\n        command: {command:#x},\n        arguments: {arguments:?},\n    }},"
        )?;
    }
    writeln!(out, "];\n")?;

    Ok(())
}

/// Writes the tables that both courses share.
fn write_shared(image: &ExecutableImage, out: &mut String) -> Result<()> {
    writeln!(
        out,
        "/// Dash and run speed ranges of the other runners per race class.\npub(crate) static CLASS_STATS: [ClassStats; {}] = [",
        CLASS_STATS.1
    )?;
    for class in 0..CLASS_STATS.1 {
        let record = CLASS_STATS.0 + 8 * class as u32;
        writeln!(
            out,
            "    ClassStats {{\n        dash_base: {},\n        dash_range: {},\n        run_base: {},\n        run_range: {},\n    }},",
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 4)?,
            image.i16(record + 6)?
        )?;
    }
    writeln!(out, "];\n")?;

    let prices = (0..TICKET_PRICES.1)
        .map(|class| {
            (0..4)
                .map(|count| image.u32(TICKET_PRICES.0 + 16 * class as u32 + 4 * count))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Ticket price per race class and ticket count `0..=3`.\npub(crate) static TICKET_PRICES: [[u32; 4]; {}] = {prices:?};\n",
        prices.len()
    )?;

    writeln!(
        out,
        "/// Prize candidates of the race classes C, B, A and S.\npub(crate) static PRIZE_LISTS: [&[PrizeCandidate]; 4] = ["
    )?;
    for list in PRIZE_LISTS {
        let count = image.u32(list)?;
        writeln!(out, "    &[")?;
        for index in 0..count {
            let entry = image.bytes(list + 4 + 4 * index, 4)?;
            writeln!(
                out,
                "        PrizeCandidate {{\n            slot: {},\n            later_discs_only: {},\n            top: {},\n        }},",
                entry.first().copied().unwrap_or(0),
                entry.get(1).copied().unwrap_or(0) != 0,
                entry.get(3).copied().unwrap_or(0) != 0
            )?;
        }
        writeln!(out, "    ],")?;
    }
    writeln!(out, "];\n")?;

    let items = (0..PRIZE_ITEMS.1)
        .map(|slot| Ok(image.u32(PRIZE_ITEMS.0 + 4 * slot as u32)? as u8))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Prize item written to bank 3 byte 28 per prize slot.\npub(crate) static PRIZE_ITEMS: [u8; {}] = {items:?};\n",
        items.len()
    )?;

    writeln!(
        out,
        "/// Ticket cells of the runner pairs, first runner below the second.\npub(crate) static TICKET_CELLS: [TicketCell; {}] = [",
        TICKET_CELLS.1
    )?;
    for pair in 0..TICKET_CELLS.1 {
        let record = TICKET_CELLS.0 + 8 * pair as u32;
        writeln!(
            out,
            "    TicketCell {{\n        first: {},\n        second: {},\n        column: {},\n        row: {},\n    }},",
            image.i16(record)?,
            image.i16(record + 2)?,
            image.i16(record + 4)?,
            image.i16(record + 6)?
        )?;
    }
    writeln!(out, "];\n")?;

    let rival = image.bytes(RIVAL_NAME, 8)?;
    writeln!(
        out,
        "/// Name of the rival runner in field text encoding, padded with `0xFF`.\npub(crate) static RIVAL_NAME: [u8; 8] = {rival:?};\n"
    )?;

    for (name, doc, table) in [
        (
            "RUNNER_TINTS",
            "Model tint per runner of the other runners",
            RUNNER_TINTS,
        ),
        (
            "PLAYER_TINTS",
            "Model tint per player chocobo color",
            PLAYER_TINTS,
        ),
    ] {
        let tints = (0..table.1)
            .map(|index| {
                let bytes = image.bytes(table.0 + 4 * index as u32, 3)?;
                Ok(bytes.iter().map(|byte| *byte as i8).collect::<Vec<_>>())
            })
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "/// {doc}: signed red, green and blue offsets in 1/128 of full intensity.\npub(crate) static {name}: [[i8; 3]; {}] = {tints:?};\n",
            tints.len()
        )?;
    }

    let lengths = (0..ANIMATION_LENGTHS.1)
        .map(|id| Ok(image.i32(ANIMATION_LENGTHS.0 + 4 * id as u32)? as u8))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Animation length in frames per runner animation id.\npub(crate) static ANIMATION_LENGTHS: [u8; {}] = {lengths:?};",
        lengths.len()
    )?;
    Ok(())
}

/// Writes the screen sprites, texture lists and layout tables of the HUD,
/// the ticket screen and the result screen.
fn write_hud(image: &ExecutableImage, out: &mut String) -> Result<()> {
    for (name, doc, address, count) in HUD_SPRITES {
        writeln!(
            out,
            "\n/// {doc}.\npub(crate) static {name}: [HudSprite; {count}] = ["
        )?;
        for index in 0..count {
            let record = address + HUD_SPRITE_STRIDE * index as u32;
            // Every table record is untinted (`0x80` per channel) and uses
            // palette 0; the draw code sets other values at run time.
            ensure!(
                image.bytes(record + 4, 3)? == [0x80, 0x80, 0x80],
                "{name} record {index} has a tint"
            );
            ensure!(
                image.u32(record + 0x30)? == 0,
                "{name} record {index} selects a palette"
            );
            writeln!(
                out,
                "    HudSprite {{\n        stream: {},\n        position: [{}, {}],\n        size: [{}, {}],\n        uv: [{:?}, {:?}],\n        uv_size: [{:?}, {:?}],\n        depth: {:?},\n    }},",
                image.u32(record)?,
                image.u16(record + 0x14)?,
                image.u16(record + 0x16)?,
                image.u32(record + 0x28)?,
                image.u32(record + 0x2c)?,
                image.f32(record + 0x0c)?,
                image.f32(record + 0x10)?,
                image.f32(record + 0x34)?,
                image.f32(record + 0x38)?,
                image.f32(record + 0x24)?,
            )?;
        }
        writeln!(out, "];")?;
    }

    let names = |(address, count): (u32, usize)| {
        (0..count)
            .map(|index| archive_name(&image.string_pointer(address + 4 * index as u32)?))
            .collect::<Result<Vec<_>>>()
    };
    let class = CLASS_TEXTURES
        .iter()
        .map(|address| names((*address, 10)))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "\n/// Class textures of the classes C, B, A and S: screen streams `0..=9`.\npub(crate) static CLASS_TEXTURES: [[&str; 10]; 4] = {class:?};"
    )?;
    writeln!(
        out,
        "\n/// `class_z` textures: screen streams `10..=13`.\npub(crate) static CLASS_Z_TEXTURES: [&str; {}] = {:?};",
        CLASS_Z_TEXTURES.1,
        names(CLASS_Z_TEXTURES)?
    )?;
    writeln!(
        out,
        "\n/// `kao` textures: portraits, bubbles, minimaps, control indicators and gauges.\npub(crate) static KAO_TEXTURES: [&str; {}] = {:?};",
        KAO_TEXTURES.1,
        names(KAO_TEXTURES)?
    )?;

    let words = |(address, count): (u32, usize)| {
        (0..count)
            .map(|index| image.i32(address + 4 * index as u32))
            .collect::<Result<Vec<_>>>()
    };
    let floats = |(address, count): (u32, usize)| {
        (0..count)
            .map(|index| image.f32(address + 4 * index as u32))
            .collect::<Result<Vec<_>>>()
    };
    writeln!(
        out,
        "\n/// Portrait row Y per HUD slot in HUD pixels; watched races add `0x8c`.\npub(crate) static PORTRAIT_ROWS: [u16; {}] = {:?};",
        PORTRAIT_ROWS.1,
        words(PORTRAIT_ROWS)?
    )?;
    writeln!(
        out,
        "\n/// Bubble texture U per runner as a fraction of the texture width.\npub(crate) static BUBBLE_U: [f32; {}] = {:?};",
        BUBBLE_U.1,
        floats(BUBBLE_U)?
    )?;
    writeln!(
        out,
        "\n/// Bubble texture extent as fractions of the texture size.\npub(crate) static BUBBLE_UV_SIZE: [f32; 2] = {:?};",
        floats((BUBBLE_UV_SIZE, 2))?
    )?;
    writeln!(
        out,
        "\n/// Portrait texture U per face as a fraction of the texture width.\npub(crate) static PORTRAIT_U: [f32; {}] = {:?};",
        PORTRAIT_U.1,
        floats(PORTRAIT_U)?
    )?;
    writeln!(
        out,
        "\n/// Portrait texture extent as fractions of the texture size.\npub(crate) static PORTRAIT_UV_SIZE: [f32; 2] = {:?};",
        floats((PORTRAIT_UV_SIZE, 2))?
    )?;
    writeln!(
        out,
        "\n/// Face per runner animation `0..=4`, then per finish rank `0..=6` from index `5`.\npub(crate) static FACES: [u8; {}] = {:?};",
        FACES.1,
        words(FACES)?
    )?;
    for (name, doc, table) in [
        ("DOT_COLORS", "Minimap dot color per runner", DOT_COLORS),
        (
            "PLAYER_DOT_COLORS",
            "Minimap dot color of the ridden chocobo per chocobo color",
            PLAYER_DOT_COLORS,
        ),
    ] {
        let colors = (0..table.1)
            .map(|index| {
                image
                    .bytes(table.0 + 4 * index as u32, 3)
                    .map(<[u8]>::to_vec)
            })
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "\n/// {doc}: red, green and blue.\npub(crate) static {name}: [[u8; 3]; {}] = {colors:?};",
            colors.len()
        )?;
    }
    writeln!(
        out,
        "\n/// Result list row Y per finish rank `1..=6` in HUD pixels.\npub(crate) static RESULT_ROWS: [u16; {}] = {:?};",
        RESULT_ROWS.1,
        words(RESULT_ROWS)?
    )?;
    for (name, doc, primitive) in [
        (
            "MINIMAP_POSITION",
            "Minimap top-left corner",
            MINIMAP_PRIMITIVE,
        ),
        (
            "GAUGE_POSITION",
            "Stamina gauge top-left corner",
            GAUGE_PRIMITIVE,
        ),
    ] {
        writeln!(
            out,
            "\n/// {doc} in HUD pixels.\npub(crate) static {name}: [u16; 2] = [{}, {}];",
            image.i16(primitive + 4)?,
            image.i16(primitive + 6)?
        )?;
    }
    Ok(())
}

/// Converts an executable resource name to its archive member name.
///
/// The executable names `.TIM` textures and `.anm` animations; the archive
/// holds `.tex` and `.a` members with lowercase names.
fn archive_name(name: &str) -> Result<String> {
    let lower = name.to_ascii_lowercase();
    let (stem, extension) = lower
        .rsplit_once('.')
        .with_context(|| format!("resource name {name} has no extension"))?;
    let extension = match extension {
        "tim" => "tex",
        "anm" => "a",
        other => other,
    };
    Ok(format!("{stem}.{extension}"))
}
