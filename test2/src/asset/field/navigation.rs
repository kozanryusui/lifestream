//! Writes and reads `navigation.toml`, the map data of field section 7.
//!
//! | Key | Value |
//! | --- | --- |
//! | `map_name` | Native map name, up to 9 ASCII bytes; written only when it differs from the folder name |
//! | `control_direction` | Control direction, 0 to 255 |
//! | `focus_height` | Default camera focus height, in field units |
//! | `camera_bounds` | Camera range `[left, top, right, bottom]`, in field units |
//! | `diagonal_restriction` | `top_left_to_bottom_right` or `bottom_left_to_top_right`; written only when set |
//! | `unused_parallax` | Three unused bytes of layers 1 to 3; written only when one is not 0 |
//! | `layer2`, `layer3` | Parallax: `width` and `height` (pixels), `scroll` (sub-tile units, 16 per tile), `multiplier` (signed 8.8 fixed point) |
//! | `arrow_tables` | `false` when the section has no exit helper and arrow tables; only field `nivl_2` |
//! | `exit_helper_visible` | Visibility of the exit helper of each of the 12 exit slots |
//! | `exit[]` | Used exit slots: `slot`, `line_start`, `line_end`, `destination`, `position`, `triangle`, `facing` |
//! | `trigger[]` | Used trigger slots: `slot`, `line_start`, `line_end`, `register`, `bit`, `behavior`, `sound` |
//! | `arrow[]` | Enabled arrow slots: `slot`, `position`, `kind` (`red` or `green`) |
//!
//! Lines and positions use field units. `destination` is the name of the
//! target field in `fields/maplist.toml`, or a field ID when the list has no
//! name for it. `facing` is the raw orientation byte. `register` (0 to 63)
//! and `bit` select the background-state bit that the trigger changes; `sound` is the
//! sound effect ID `0x36`, `0x7a`, or `0x12a`, written only when set.
//!
//! Slots without a record are unused: exits store destination `0x7FFF`,
//! triggers register `0xFF`, and arrows kind 0, with all other words 0.

use crate::asset::field::models::quoted;
use crate::asset::names::{comment, sound_file};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::common::geometry::VectorI16;
use lifestream_formats::fld::map::{
    Arrow, ArrowPosition, ArrowTail, ArrowType, BackgroundTriggerSound, CameraRange, Exit, Trigger,
    TriggerBehavior,
};
use lifestream_formats::fld::{CameraDiagonalRestriction, MapSection};
use std::fmt::Write;
use toml_edit::Table;

/// Destination field ID of an unused exit slot.
const UNUSED_EXIT: u16 = 0x7FFF;

/// Register index of an unused trigger slot.
const UNUSED_TRIGGER: u8 = 0xFF;

/// Number of slots of each table.
const SLOTS: usize = 12;

/// Highest background-state register: the game keeps 64 register bytes.
pub const MAX_REGISTER: i64 = 63;

/// Names of the trigger behaviors, by native mode.
const BEHAVIORS: [&str; 6] = [
    "set_on_activate",
    "clear_on_activate",
    "set_on_activate_clear_away",
    "clear_on_activate_set_away",
    "set_on_activate_clear_away_negative",
    "clear_on_activate_set_away_negative",
];

/// Returns the text of a vector.
fn vector(v: &VectorI16) -> String {
    format!("[{}, {}, {}]", v.x, v.y, v.z)
}

/// Returns the text of `navigation.toml`.
///
/// `folder` is the field folder name and `fields` the field names by ID.
pub fn render(map: &MapSection, folder: &str, fields: &[String]) -> String {
    let mut out = String::from("schema_version = 1\n");
    if map.name != folder {
        let _ = writeln!(out, "map_name = {}", quoted(&map.name));
    }
    let _ = writeln!(out, "control_direction = {}", map.control_direction);
    let _ = writeln!(out, "focus_height = {}", map.camera_focus_height);
    let r = &map.camera_range;
    let _ = writeln!(
        out,
        "camera_bounds = [{}, {}, {}, {}]",
        r.left, r.top, r.right, r.bottom
    );
    match map.camera_diagonal_restriction {
        CameraDiagonalRestriction::None => {}
        CameraDiagonalRestriction::TopLeftToBottomRight => {
            let _ = writeln!(out, "diagonal_restriction = \"top_left_to_bottom_right\"");
        }
        CameraDiagonalRestriction::BottomLeftToTopRight => {
            let _ = writeln!(out, "diagonal_restriction = \"bottom_left_to_top_right\"");
        }
    }
    let unused = [
        map.layer1_parallax_unused,
        map.layer2_parallax_unused,
        map.layer3_parallax_unused,
    ];
    if unused.iter().any(|byte| *byte != 0) {
        let _ = writeln!(
            out,
            "unused_parallax = [{}, {}, {}]",
            unused[0], unused[1], unused[2]
        );
    }
    match &map.arrow_tail {
        Some(tail) => {
            let visible: Vec<&str> = tail
                .exit_arrow_visibility
                .iter()
                .map(|byte| if *byte == 0 { "false" } else { "true" })
                .collect();
            let _ = writeln!(out, "exit_helper_visible = [{}]", visible.join(", "));
        }
        None => {
            let _ = writeln!(out, "arrow_tables = false");
        }
    }
    for (layer, width, height, scroll, multiplier) in [
        (
            2,
            map.layer2_parallax_width,
            map.layer2_parallax_height,
            [map.layer2_initial_scroll_x, map.layer2_initial_scroll_y],
            [
                map.layer2_parallax_multiplier_x,
                map.layer2_parallax_multiplier_y,
            ],
        ),
        (
            3,
            map.layer3_parallax_width,
            map.layer3_parallax_height,
            [map.layer3_initial_scroll_x, map.layer3_initial_scroll_y],
            [
                map.layer3_parallax_multiplier_x,
                map.layer3_parallax_multiplier_y,
            ],
        ),
    ] {
        let _ = writeln!(out, "\n[layer{layer}]");
        let _ = writeln!(out, "width = {width}");
        let _ = writeln!(out, "height = {height}");
        let _ = writeln!(out, "scroll = [{}, {}]", scroll[0], scroll[1]);
        let _ = writeln!(out, "multiplier = [{}, {}]", multiplier[0], multiplier[1]);
    }
    for (slot, exit) in map.raw_exits.iter().enumerate() {
        if exit.destination_field_id == UNUSED_EXIT {
            continue;
        }
        let destination = match fields.get(usize::from(exit.destination_field_id)) {
            Some(name) => quoted(name),
            None => exit.destination_field_id.to_string(),
        };
        let _ = writeln!(out, "\n[[exit]]");
        let _ = writeln!(out, "slot = {slot}");
        let _ = writeln!(out, "line_start = {}", vector(&exit.trigger_line_start));
        let _ = writeln!(out, "line_end = {}", vector(&exit.trigger_line_end));
        let _ = writeln!(out, "destination = {destination}");
        let _ = writeln!(
            out,
            "position = [{}, {}]",
            exit.destination_x, exit.destination_y
        );
        let _ = writeln!(out, "triangle = {}", exit.destination_walkmesh);
        let _ = writeln!(out, "facing = {}", exit.destination_orientation);
    }
    for (slot, trigger) in map.raw_triggers.iter().enumerate() {
        if trigger.register_index == UNUSED_TRIGGER {
            continue;
        }
        let behavior = BEHAVIORS
            .get(trigger.behavior as usize)
            .copied()
            .unwrap_or("");
        let _ = writeln!(out, "\n[[trigger]]");
        let _ = writeln!(out, "slot = {slot}");
        let _ = writeln!(out, "line_start = {}", vector(&trigger.trigger_line_start));
        let _ = writeln!(out, "line_end = {}", vector(&trigger.trigger_line_end));
        let _ = writeln!(out, "register = {}", trigger.register_index);
        let _ = writeln!(out, "bit = {}", trigger.register_bit);
        let _ = writeln!(out, "behavior = \"{behavior}\"");
        if let Some(sound) = trigger.sound_id.to_sound_id() {
            let file = sound_file(u32::from(sound));
            let _ = writeln!(out, "sound = {sound:#x}{}", comment(file.as_deref()));
        }
    }
    for (slot, arrow) in map
        .arrow_tail
        .iter()
        .flat_map(|tail| tail.arrows.iter().enumerate())
    {
        let kind = match arrow.arrow_type {
            ArrowType::Disabled => continue,
            ArrowType::Red => "red",
            ArrowType::Green => "green",
        };
        let p = &arrow.position;
        let _ = writeln!(out, "\n[[arrow]]");
        let _ = writeln!(out, "slot = {slot}");
        let _ = writeln!(out, "position = [{}, {}, {}]", p.x, p.y, p.z);
        let _ = writeln!(out, "kind = \"{kind}\"");
    }
    out
}

/// Returns a vector key of `table` in field units.
fn read_vector(reader: &mut Reader, table: &Table, key: &str) -> VectorI16 {
    let [x, y, z] = reader.integers::<3>(table, key, -32768, 32767);
    VectorI16 {
        x: x as i16,
        y: y as i16,
        z: z as i16,
    }
}

/// Returns the slot of a record and checks that no other record uses it.
fn read_slot(reader: &mut Reader, table: &Table, used: &mut [bool; SLOTS]) -> usize {
    let slot = reader.integer(table, "slot", 0, SLOTS as i64 - 1) as usize;
    match used.get_mut(slot) {
        Some(taken) if *taken => {
            reader.error(
                table.get("slot"),
                table,
                format!("slot {slot} has two records"),
            );
        }
        Some(taken) => *taken = true,
        None => {}
    }
    slot
}

/// Returns an unused exit slot.
fn unused_exit() -> Exit {
    let zero = || VectorI16 { x: 0, y: 0, z: 0 };
    Exit {
        trigger_line_start: zero(),
        trigger_line_end: zero(),
        destination_x: 0,
        destination_y: 0,
        destination_walkmesh: 0,
        destination_field_id: UNUSED_EXIT,
        destination_orientation: 0,
    }
}

/// Returns an unused trigger slot.
fn unused_trigger() -> Trigger {
    let zero = || VectorI16 { x: 0, y: 0, z: 0 };
    Trigger {
        trigger_line_start: zero(),
        trigger_line_end: zero(),
        register_index: UNUSED_TRIGGER,
        register_bit: 0,
        behavior: TriggerBehavior::SetOnActivate,
        sound_id: BackgroundTriggerSound::None,
    }
}

/// Returns the map section of `navigation.toml`.
///
/// `folder` is the field folder name and `fields` the field names by ID.
pub fn read(
    source: &SourceFile,
    folder: &str,
    fields: &[String],
) -> Result<MapSection, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(
        root,
        &[
            "schema_version",
            "map_name",
            "control_direction",
            "focus_height",
            "camera_bounds",
            "diagonal_restriction",
            "unused_parallax",
            "arrow_tables",
            "exit_helper_visible",
            "layer2",
            "layer3",
            "exit",
            "trigger",
            "arrow",
        ],
    );
    let name = reader
        .optional_string(root, "map_name")
        .unwrap_or_else(|| folder.to_string());
    if name.len() > 9 || !name.is_ascii() || name.contains('\0') {
        reader.error(
            root.get("map_name"),
            root,
            "the map name needs at most 9 ASCII characters",
        );
    }
    let [left, top, right, bottom] = reader.integers::<4>(root, "camera_bounds", -32768, 32767);
    let diagonal = match root.contains_key("diagonal_restriction") {
        false => CameraDiagonalRestriction::None,
        true => match reader.choice(
            root,
            "diagonal_restriction",
            &[
                ("top_left_to_bottom_right", 1u8),
                ("bottom_left_to_top_right", 2u8),
            ],
        ) {
            Some(1) => CameraDiagonalRestriction::TopLeftToBottomRight,
            Some(_) => CameraDiagonalRestriction::BottomLeftToTopRight,
            None => CameraDiagonalRestriction::None,
        },
    };
    let unused = match root.contains_key("unused_parallax") {
        true => reader.integers::<3>(root, "unused_parallax", 0, 255),
        false => [0; 3],
    };

    let mut layers = [(0u16, 0u16, [0i16; 2], [0i16; 2]); 2];
    for (index, key) in ["layer2", "layer3"].iter().enumerate() {
        let Some(table) = reader.optional_table(root, key) else {
            reader.error(
                None,
                root,
                format!("`navigation.toml` needs a `[{key}]` table"),
            );
            continue;
        };
        reader.known_keys(table, &["width", "height", "scroll", "multiplier"]);
        let scroll = reader.integers::<2>(table, "scroll", -32768, 32767);
        let multiplier = reader.integers::<2>(table, "multiplier", -32768, 32767);
        layers[index] = (
            reader.integer(table, "width", 0, 0xffff) as u16,
            reader.integer(table, "height", 0, 0xffff) as u16,
            scroll.map(|value| value as i16),
            multiplier.map(|value| value as i16),
        );
    }

    let mut raw_exits: [Exit; SLOTS] = std::array::from_fn(|_| unused_exit());
    let mut used = [false; SLOTS];
    for table in reader.tables(root, "exit") {
        reader.known_keys(
            table,
            &[
                "slot",
                "line_start",
                "line_end",
                "destination",
                "position",
                "triangle",
                "facing",
            ],
        );
        let slot = read_slot(&mut reader, table, &mut used);
        let destination = match table.get("destination") {
            Some(item) if item.is_str() => {
                let target = item.as_str().unwrap_or_default();
                match fields.iter().position(|field| field == target) {
                    Some(id) => id as i64,
                    None => {
                        reader.error(
                            Some(item),
                            table,
                            format!("no field `{target}` in the maplist"),
                        );
                        0
                    }
                }
            }
            _ => reader.integer(table, "destination", 0, fields.len() as i64 - 1),
        };
        let [x, y] = reader.integers::<2>(table, "position", -32768, 32767);
        let exit = Exit {
            trigger_line_start: read_vector(&mut reader, table, "line_start"),
            trigger_line_end: read_vector(&mut reader, table, "line_end"),
            destination_x: x as i16,
            destination_y: y as i16,
            destination_walkmesh: reader.integer(table, "triangle", 0, 0xffff) as u16,
            destination_field_id: destination as u16,
            destination_orientation: reader.integer(table, "facing", 0, 255) as u8,
        };
        if let Some(target) = raw_exits.get_mut(slot) {
            *target = exit;
        }
    }

    let mut raw_triggers: [Trigger; SLOTS] = std::array::from_fn(|_| unused_trigger());
    let mut used = [false; SLOTS];
    for table in reader.tables(root, "trigger") {
        reader.known_keys(
            table,
            &[
                "slot",
                "line_start",
                "line_end",
                "register",
                "bit",
                "behavior",
                "sound",
            ],
        );
        let slot = read_slot(&mut reader, table, &mut used);
        let modes: Vec<(&str, u8)> = BEHAVIORS
            .iter()
            .enumerate()
            .map(|(mode, name)| (*name, mode as u8))
            .collect();
        let behavior = match reader.choice(table, "behavior", &modes) {
            Some(1) => TriggerBehavior::ClearOnActivate,
            Some(2) => TriggerBehavior::SetOnActivateClearAway,
            Some(3) => TriggerBehavior::ClearOnActivateSetAway,
            Some(4) => TriggerBehavior::SetOnActivateClearAwayOnNegativeSide,
            Some(5) => TriggerBehavior::ClearOnActivateSetAwayOnNegativeSide,
            _ => TriggerBehavior::SetOnActivate,
        };
        let sound = match reader.optional_integer(table, "sound", 0, 0xffff, 0) {
            0 => BackgroundTriggerSound::None,
            0x36 => BackgroundTriggerSound::Sound36,
            0x7a => BackgroundTriggerSound::Sound7a,
            0x12a => BackgroundTriggerSound::Sound12a,
            other => {
                reader.error(
                    table.get("sound"),
                    table,
                    format!("`sound = {other:#x}` is not 0x36, 0x7a, or 0x12a"),
                );
                BackgroundTriggerSound::None
            }
        };
        let trigger = Trigger {
            trigger_line_start: read_vector(&mut reader, table, "line_start"),
            trigger_line_end: read_vector(&mut reader, table, "line_end"),
            register_index: reader.integer(table, "register", 0, MAX_REGISTER) as u8,
            register_bit: reader.integer(table, "bit", 0, 255) as u8,
            behavior,
            sound_id: sound,
        };
        if let Some(target) = raw_triggers.get_mut(slot) {
            *target = trigger;
        }
    }

    let arrow_tables = reader.optional_bool(root, "arrow_tables", true);
    let mut arrows: [Arrow; SLOTS] = Default::default();
    let mut used = [false; SLOTS];
    for table in reader.tables(root, "arrow") {
        reader.known_keys(table, &["slot", "position", "kind"]);
        let slot = read_slot(&mut reader, table, &mut used);
        let [x, y, z] = reader.integers::<3>(table, "position", -32768, 32767);
        let kind = match reader.choice(table, "kind", &[("red", 1u8), ("green", 2u8)]) {
            Some(2) => ArrowType::Green,
            _ => ArrowType::Red,
        };
        if let Some(target) = arrows.get_mut(slot) {
            *target = Arrow {
                position: ArrowPosition {
                    x: x as i16,
                    y: y as i16,
                    z: z as i16,
                },
                arrow_type: kind,
            };
        }
    }
    let arrow_tail = match arrow_tables {
        true => {
            let item = root.get("exit_helper_visible");
            let visible: Option<Vec<bool>> = item
                .and_then(|item| item.as_array())
                .map(|array| array.iter().filter_map(|value| value.as_bool()).collect());
            let visible = match visible.map(<[bool; SLOTS]>::try_from) {
                Some(Ok(visible)) => visible,
                _ => {
                    reader.error(item, root, "`exit_helper_visible` needs 12 booleans");
                    [false; SLOTS]
                }
            };
            Some(ArrowTail {
                exit_arrow_visibility: visible.map(u8::from),
                arrows,
            })
        }
        false => {
            if root.contains_key("arrow") || root.contains_key("exit_helper_visible") {
                reader.error(
                    root.get("arrow_tables"),
                    root,
                    "a section without arrow tables has no arrows or exit helpers",
                );
            }
            None
        }
    };

    let [(w2, h2, s2, m2), (w3, h3, s3, m3)] = layers;
    let section = MapSection {
        name,
        control_direction: reader.integer(root, "control_direction", 0, 255) as u8,
        camera_focus_height: reader.integer(root, "focus_height", -32768, 32767) as i16,
        camera_range: CameraRange {
            left: left as i16,
            top: top as i16,
            right: right as i16,
            bottom: bottom as i16,
        },
        camera_diagonal_restriction: diagonal,
        layer1_parallax_unused: unused[0] as u8,
        layer2_parallax_unused: unused[1] as u8,
        layer3_parallax_unused: unused[2] as u8,
        layer2_parallax_width: w2,
        layer2_parallax_height: h2,
        layer3_parallax_width: w3,
        layer3_parallax_height: h3,
        layer2_initial_scroll_x: s2[0],
        layer2_initial_scroll_y: s2[1],
        layer3_initial_scroll_x: s3[0],
        layer3_initial_scroll_y: s3[1],
        layer2_parallax_multiplier_x: m2[0],
        layer2_parallax_multiplier_y: m2[1],
        layer3_parallax_multiplier_x: m3[0],
        layer3_parallax_multiplier_y: m3[1],
        raw_exits,
        raw_triggers,
        arrow_tail,
    };
    match reader.finish(source) {
        None => Ok(section),
        Some(file) => Err(file),
    }
}
