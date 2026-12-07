//! Writes and reads `battle/attacks.toml`, the attack records of the scenes and the kernel.
//!
//! Each `[[attack]]` record is a native attack ID; scene collections and
//! kernel section 1 use the same record for the same ID.
//!
//! | Key | Value |
//! | --- | --- |
//! | `id` | Native attack ID |
//! | `name` | Identifier that sources use for the attack |
//! | `scene_name` | Display name in the scene collections, battle text; absent for kernel-only attacks |
//! | `accuracy`, `impact_effect`, `hurt_action` | Accuracy (or divisor), impact visual, hurt action |
//! | `mp_cost` | MP cost |
//! | `impact_sound`, `camera_single`, `camera_multiple` | Sound and camera IDs; `0xffff` where absent |
//! | `effect`, `calculation`, `power` | Visual effect, formula selector, power |
//! | `condition`, `status_operation`, `additional_effect`, `additional_argument` | Menu condition, status operation, additional effect and its argument |
//! | `[attack.targeting]`, `[attack.statuses]`, `[attack.elements]`, `[attack.flags]` | A boolean key per bit of the targeting, status, and element masks and of the action flags; an action flag key is `true` where the native bit is clear |
//!
//! The compiler writes the unused byte after `hurt_action` as `0xFF`.

use crate::asset::battle::action::{
    calculation_text, read_calculation, read_status_operation, status_operation_text,
    ADDITIONAL_EFFECT, CONDITION,
};
use crate::asset::battle::enemy::{field_text, text_field};
use crate::asset::field::models::quoted;
use crate::asset::named::{ACTION_FLAGS, ELEMENTS, STATUSES, TARGETING};
use crate::asset::names::{camera_program, comment, sound_file};
use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::kernel::kernel1::AttackRecord;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Attack of `battle/attacks.toml`.
pub struct AttackEntry {
    /// Identifier that sources use.
    pub name: String,
    /// The native record.
    pub record: AttackRecord,
    /// Display name field of the scene collections, if scenes use the attack.
    pub scene_name: Option<[u8; 32]>,
}

/// Returns the text of `battle/attacks.toml` for the attacks by native ID.
///
/// Fails when an unused byte differs from its stock fill.
pub fn render(attacks: &BTreeMap<u16, AttackEntry>) -> Result<String> {
    let mut out = String::from("schema_version = 1\n");
    for (id, attack) in attacks {
        let r = &attack.record;
        ensure!(
            r.unused_3 == 0xFF,
            "attack {id} has an unused byte other than 0xFF"
        );
        let _ = write!(
            out,
            "\n[[attack]]\nid = {id}\nname = {}\n",
            quoted(&attack.name)
        );
        if let Some(field) = &attack.scene_name {
            let _ = writeln!(out, "scene_name = {}", quoted(&field_text(field)?));
        }
        let sound = (r.impact_sound != 0xFFFF)
            .then(|| sound_file(u32::from(r.impact_sound)))
            .flatten();
        let _ = write!(
            out,
            "accuracy = {}\nimpact_effect = {}\nhurt_action = {}\nmp_cost = {}\nimpact_sound = {:#06x}{}\ncamera_single = {:#06x}{}\ncamera_multiple = {:#06x}{}\neffect = {}\ncalculation = {}\npower = {}\ncondition = {}\nstatus_operation = {}\nadditional_effect = {}\nadditional_argument = {}\n",
            r.accuracy,
            r.impact_effect,
            r.hurt_action,
            r.mp_cost,
            r.impact_sound,
            comment(sound.as_deref()),
            r.camera_single,
            comment(camera_program(u32::from(r.camera_single)).as_deref()),
            r.camera_multiple,
            comment(camera_program(u32::from(r.camera_multiple)).as_deref()),
            r.effect,
            calculation_text(r.calculation),
            r.power,
            CONDITION.text(u32::from(r.condition)),
            status_operation_text(r.status_operation),
            ADDITIONAL_EFFECT.text(u32::from(r.additional_effect)),
            r.additional_argument,
        );
        TARGETING.write_table(&mut out, "attack.targeting", u32::from(r.targeting));
        STATUSES.write_table(&mut out, "attack.statuses", r.statuses);
        ELEMENTS.write_table(&mut out, "attack.elements", u32::from(r.elements));
        // The native flags are active low; the source names the enabled modifiers.
        ACTION_FLAGS.write_table(
            &mut out,
            "attack.flags",
            ACTION_FLAGS.invert(u32::from(r.flags)),
        );
    }
    Ok(out)
}

/// Returns the attacks of `battle/attacks.toml` by native ID.
pub fn read(source: &SourceFile) -> Result<BTreeMap<u16, AttackEntry>, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "attack"]);
    let mut attacks = BTreeMap::new();
    for table in reader.tables(root, "attack") {
        reader.known_keys(
            table,
            &[
                "id",
                "name",
                "scene_name",
                "accuracy",
                "impact_effect",
                "hurt_action",
                "mp_cost",
                "impact_sound",
                "camera_single",
                "camera_multiple",
                "targeting",
                "effect",
                "calculation",
                "power",
                "condition",
                "status_operation",
                "additional_effect",
                "additional_argument",
                "statuses",
                "elements",
                "flags",
            ],
        );
        let byte = |reader: &mut Reader, key: &str| reader.integer(table, key, 0, 255) as u8;
        let word = |reader: &mut Reader, key: &str| reader.integer(table, key, 0, 0xFFFF) as u16;
        let id = reader.integer(table, "id", 0, 0xFFFE) as u16;
        let name = reader.string(table, "name");
        let scene_name = match reader.optional_string(table, "scene_name") {
            Some(text) => match text_field::<32>(&text) {
                Ok(field) => Some(field),
                Err(message) => {
                    reader.error(table.get("scene_name"), table, message);
                    None
                }
            },
            None => None,
        };
        let record = AttackRecord {
            accuracy: byte(&mut reader, "accuracy"),
            impact_effect: byte(&mut reader, "impact_effect"),
            hurt_action: byte(&mut reader, "hurt_action"),
            unused_3: 0xFF,
            mp_cost: word(&mut reader, "mp_cost"),
            impact_sound: word(&mut reader, "impact_sound"),
            camera_single: word(&mut reader, "camera_single"),
            camera_multiple: word(&mut reader, "camera_multiple"),
            targeting: TARGETING.read_table(&mut reader, table, "targeting") as u8,
            effect: byte(&mut reader, "effect"),
            calculation: read_calculation(&mut reader, table, "calculation"),
            power: byte(&mut reader, "power"),
            condition: CONDITION.read(&mut reader, table, "condition") as u8,
            status_operation: read_status_operation(&mut reader, table, "status_operation"),
            additional_effect: ADDITIONAL_EFFECT.read(&mut reader, table, "additional_effect")
                as u8,
            additional_argument: byte(&mut reader, "additional_argument"),
            statuses: STATUSES.read_table(&mut reader, table, "statuses"),
            elements: ELEMENTS.read_table(&mut reader, table, "elements") as u16,
            flags: ACTION_FLAGS.invert(ACTION_FLAGS.read_table(&mut reader, table, "flags")) as u16,
        };
        if attacks
            .insert(
                id,
                AttackEntry {
                    name,
                    record,
                    scene_name,
                },
            )
            .is_some()
        {
            reader.error(
                table.get("id"),
                table,
                format!("attack {id} has two records"),
            );
        }
    }
    match reader.finish(source) {
        None => Ok(attacks),
        Some(file) => Err(file),
    }
}
