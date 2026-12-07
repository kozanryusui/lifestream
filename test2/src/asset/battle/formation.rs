//! Writes and reads `formation.toml`, the setup, cameras, and actor slots of a formation.
//!
//! | Key | Value |
//! | --- | --- |
//! | `stage` | Battle stage ID; absent for an unused setup |
//! | `next_formation` | Next formation of a battle chain; absent when there is none |
//! | `escape_counter` | Initial escape counter |
//! | `arena_next` | Possible next formations in the Battle Square, up to four; absent slots are omitted |
//! | `skip_stream_preparation`, `escapable`, `victory_poses`, `preemptive_allowed`, `unknown_flag_<n>` | A boolean per battle configuration flag bit |
//! | `layout` | Layout selector, 0 to 8; absent for none |
//! | `opening_camera` | Opening camera ID |
//! | `cameras` | Four poses `{ eye = [x, y, z], focus = [x, y, z] }`, in native battle world units |
//! | `slot[]` | Occupied actor slots: `slot` (0 to 5), `enemy` (native enemy ID), `position`, `row`, `cover`, and a boolean per startup flag |
//!
//! The slot startup flags are bits 0 to 4: `visible`, `second_side`,
//! `linked_animations`, `targetable`, `ai_turns`. The compiler sets the unused
//! upper bits as the stock data does, and writes empty slots as `0xFF` bytes.

use crate::asset::named::{Bits, Selector};
use crate::asset::names::{comment, list_comment, stage_folder, Names};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::common::geometry::VectorI16;
use lifestream_formats::scene_file::{ActorSlot, CameraSet, SetupRecord};
use std::array::from_fn;
use std::fmt::Write;
use toml_edit::{Table, Value};

/// Startup flag bits that the source keeps; the stock data sets the other bits.
const SLOT_FLAGS: u32 = 0x1F;

/// Formation flags; bits 0 and 5 to 15 have no known effect.
const FLAGS: Bits = Bits {
    names: &[
        "unknown_flag_0",
        "skip_stream_preparation",
        "escapable",
        "victory_poses",
        "preemptive_allowed",
        "unknown_flag_5",
        "unknown_flag_6",
        "unknown_flag_7",
        "unknown_flag_8",
        "unknown_flag_9",
        "unknown_flag_10",
        "unknown_flag_11",
        "unknown_flag_12",
        "unknown_flag_13",
        "unknown_flag_14",
        "unknown_flag_15",
    ],
    width: 16,
};

/// Battle layouts.
const LAYOUT: Selector = Selector {
    names: &[
        (0, "normal"),
        (1, "preemptive"),
        (2, "back_attack"),
        (3, "side_attack"),
        (4, "pincer"),
        (5, "side_attack_wide"),
        (6, "side_attack_wider"),
        (7, "side_attack_swapped"),
        (8, "front_row"),
    ],
    max: 8,
};

/// Startup flags of an enemy slot.
const STARTUP: Bits = Bits {
    names: &[
        "visible",
        "second_side",
        "linked_animations",
        "targetable",
        "ai_turns",
    ],
    width: 5,
};

/// Returns the text of a cover mask: the list of its group numbers.
fn cover_text(cover: u16) -> String {
    let groups: Vec<String> = (0..16)
        .filter(|bit| cover & (1 << bit) != 0)
        .map(|bit: u32| bit.to_string())
        .collect();
    format!("[{}]", groups.join(", "))
}

/// Returns the cover mask of key `cover`: a list of group numbers from 0 to 15.
fn read_cover(reader: &mut Reader, table: &Table) -> u16 {
    match reader.optional_list(table, "cover", 0, 15) {
        Some(groups) => groups.iter().fold(0, |mask, group| mask | 1 << group),
        None => {
            reader.error(
                None,
                table,
                "`cover` needs a list of group numbers from 0 to 15",
            );
            0
        }
    }
}

/// Returns an empty actor slot.
pub fn empty_slot() -> ActorSlot {
    ActorSlot {
        enemy_id: 0xFFFF,
        position: VectorI16 {
            x: -1,
            y: -1,
            z: -1,
        },
        row: 0xFFFF,
        cover: 0xFFFF,
        flags: u32::MAX,
    }
}

/// Returns the text of a vector.
fn vector(v: &VectorI16) -> String {
    format!("[{}, {}, {}]", v.x, v.y, v.z)
}

/// Returns the text of `formation.toml`, with `names` in ID comments.
///
/// Fails when an unused word or an empty slot differs from the stock fill.
pub fn render(
    setup: &SetupRecord,
    cameras: &CameraSet,
    slots: &[ActorSlot; 6],
    names: &Names,
) -> Result<String> {
    ensure!(
        setup.unused_6 == 0xFFFF,
        "the unused setup word is not 0xFFFF"
    );
    let mut out = String::from("schema_version = 1\n");
    if setup.stage != 0xFFFF {
        let folder = stage_folder(u32::from(setup.stage));
        let _ = writeln!(out, "stage = {} # {folder}", setup.stage);
    }
    if setup.next_formation != 0xFFFF {
        let _ = writeln!(
            out,
            "next_formation = {}{}",
            setup.next_formation,
            comment(names.formation(setup.next_formation))
        );
    }
    let _ = writeln!(out, "escape_counter = {}", setup.escape_counter);
    let arena_ids: Vec<u16> = setup
        .arena_next_formations
        .iter()
        .take_while(|id| **id != 0xFFFF)
        .copied()
        .collect();
    let arena: Vec<String> = arena_ids.iter().map(u16::to_string).collect();
    ensure!(
        setup.arena_next_formations[arena.len()..]
            .iter()
            .all(|id| *id == 0xFFFF),
        "the Battle Square formations have a gap"
    );
    if !arena.is_empty() {
        let _ = writeln!(
            out,
            "arena_next = [{}]{}",
            arena.join(", "),
            list_comment(arena_ids.iter().map(|id| names.formation(*id)))
        );
    }
    FLAGS.write(&mut out, "", u32::from(setup.flags));
    if setup.layout != 0xFF {
        let _ = writeln!(out, "layout = {}", LAYOUT.text(u32::from(setup.layout)));
    }
    let _ = writeln!(out, "opening_camera = {}", setup.opening_camera);
    let poses: Vec<String> = cameras
        .poses
        .iter()
        .map(|[eye, focus]| {
            format!(
                "    {{ eye = {}, focus = {} }},",
                vector(eye),
                vector(focus)
            )
        })
        .collect();
    let _ = writeln!(out, "cameras = [\n{}\n]", poses.join("\n"));
    for (index, slot) in slots.iter().enumerate() {
        if slot.enemy_id == 0xFFFF {
            let empty = empty_slot();
            ensure!(
                (
                    slot.position.x,
                    slot.position.y,
                    slot.position.z,
                    slot.row,
                    slot.cover,
                    slot.flags
                ) == (
                    empty.position.x,
                    empty.position.y,
                    empty.position.z,
                    empty.row,
                    empty.cover,
                    empty.flags
                ),
                "empty slot {index} is not all 0xFF"
            );
            continue;
        }
        ensure!(slot.row <= 0xFF, "slot {index} has a row high byte");
        ensure!(
            slot.flags | SLOT_FLAGS == u32::MAX,
            "slot {index} clears an unused flag bit"
        );
        let _ = write!(
            out,
            "\n[[slot]]\nslot = {index}\nenemy = {}{}\nposition = {}\nrow = {}\ncover = {}\n",
            slot.enemy_id,
            comment(names.enemy(slot.enemy_id)),
            vector(&slot.position),
            slot.row,
            cover_text(slot.cover),
        );
        STARTUP.write(&mut out, "", slot.flags & SLOT_FLAGS);
    }
    Ok(out)
}

/// Returns a vector of an inline value.
fn read_vector(reader: &mut Reader, value: Option<&Value>, table: &Table, key: &str) -> VectorI16 {
    let values: Option<Vec<i64>> = value
        .and_then(Value::as_array)
        .map(|array| array.iter().filter_map(Value::as_integer).collect());
    match values.as_deref() {
        Some([x, y, z]) if [x, y, z].iter().all(|v| (-32768..=32767).contains(*v)) => VectorI16 {
            x: *x as i16,
            y: *y as i16,
            z: *z as i16,
        },
        _ => {
            reader.error(
                table.get(key),
                table,
                format!("`{key}` needs three integers from -32768 to 32767"),
            );
            VectorI16 { x: 0, y: 0, z: 0 }
        }
    }
}

/// Returns the setup, cameras, and actor slots of `formation.toml`.
pub fn read(source: &SourceFile) -> Result<(SetupRecord, CameraSet, [ActorSlot; 6]), CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    let flag_keys = FLAGS.keys("");
    let mut known = vec![
        "schema_version",
        "stage",
        "next_formation",
        "escape_counter",
        "arena_next",
        "layout",
        "opening_camera",
        "cameras",
        "slot",
    ];
    known.extend(flag_keys.iter().map(String::as_str));
    reader.known_keys(root, &known);
    let mut arena_next_formations = [0xFFFFu16; 4];
    if let Some(list) = reader.optional_list(root, "arena_next", 0, 0xFFFE) {
        if list.len() > 4 {
            reader.error(
                root.get("arena_next"),
                root,
                "`arena_next` holds up to four formations",
            );
        }
        for (slot, id) in arena_next_formations.iter_mut().zip(list) {
            *slot = id as u16;
        }
    }
    let setup = SetupRecord {
        stage: reader.optional_integer(root, "stage", 0, 0xFFFE, 0xFFFF) as u16,
        next_formation: reader.optional_integer(root, "next_formation", 0, 0xFFFE, 0xFFFF) as u16,
        escape_counter: reader.integer(root, "escape_counter", 0, 0xFFFF) as u16,
        unused_6: 0xFFFF,
        arena_next_formations,
        flags: FLAGS.read(&mut reader, root, "") as u16,
        layout: match root.contains_key("layout") {
            true => LAYOUT.read(&mut reader, root, "layout") as u8,
            false => 0xFF,
        },
        opening_camera: reader.integer(root, "opening_camera", 0, 255) as u8,
    };
    let zero = || VectorI16 { x: 0, y: 0, z: 0 };
    let mut poses: [[VectorI16; 2]; 4] = from_fn(|_| [zero(), zero()]);
    let values: Vec<Value> = root
        .get("cameras")
        .and_then(|item| item.as_array())
        .map(|array| array.iter().cloned().collect())
        .unwrap_or_default();
    if values.len() != 4 {
        reader.error(root.get("cameras"), root, "`cameras` needs four poses");
    }
    for (pose, value) in poses.iter_mut().zip(&values) {
        let pair = value.as_inline_table();
        pose[0] = read_vector(
            &mut reader,
            pair.and_then(|pair| pair.get("eye")),
            root,
            "cameras",
        );
        pose[1] = read_vector(
            &mut reader,
            pair.and_then(|pair| pair.get("focus")),
            root,
            "cameras",
        );
    }
    let mut slots: [ActorSlot; 6] = from_fn(|_| empty_slot());
    let startup_keys = STARTUP.keys("");
    let mut slot_keys = vec!["slot", "enemy", "position", "row", "cover"];
    slot_keys.extend(startup_keys.iter().map(String::as_str));
    for table in reader.tables(root, "slot") {
        reader.known_keys(table, &slot_keys);
        let index = reader.integer(table, "slot", 0, 5) as usize;
        let [x, y, z] = reader.integers::<3>(table, "position", -32768, 32767);
        slots[index] = ActorSlot {
            enemy_id: reader.integer(table, "enemy", 0, 0xFFFE) as u16,
            position: VectorI16 {
                x: x as i16,
                y: y as i16,
                z: z as i16,
            },
            row: reader.integer(table, "row", 0, 255) as u16,
            cover: read_cover(&mut reader, table),
            flags: !SLOT_FLAGS | STARTUP.read(&mut reader, table, ""),
        };
    }
    match reader.finish(source) {
        None => Ok((setup, CameraSet { poses }, slots)),
        Some(file) => Err(file),
    }
}
