//! Lists the sites of all field scripts that a randomizer location can bind to.
//!
//! Each output line is tab-separated:
//!
//! `field  entity  slots  offset  kind  detail  conditions  message`
//!
//! | Kind | Opcode | Detail |
//! | --- | --- | --- |
//! | `item` | `STITM` | Item id and amount |
//! | `materia` | `SMTRA` | Materia id and AP |
//! | `gil` | `GOLDU` | Gil amount |
//! | `key_item` | `BITON` on bank 1 bytes 64 to 71 | Key item index |
//! | `party` | `PRTYP`, `MMBUD` | Character |
//! | `battle` | `BATTLE` | Battle id |
//! | `shop` | `MENU` shop | Shop id |
//!
//! `conditions` lists the conditional jumps that guard the site, joined with
//! ` & `. `message` names the nearest `MESSAGE` or `ASK` of the same script
//! with its dialog text.

use super::sites::{conditions, script_of, script_pcs};
use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_state::BankId;
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, MenuKind, ParsedArena};
use log::error;

/// Number of opcodes around a site that the message search covers.
const MESSAGE_WINDOW: usize = 24;

/// Scan command line arguments.
#[derive(Args)]
pub struct Options {
    /// Scans only this field.
    #[arg(short, long)]
    field: Option<String>,
}

/// Prints every site of all fields.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;

    println!("field\tentity\tslots\toffset\tkind\tdetail\tconditions\tmessage");
    for field_name in &maplist.fields {
        if args.field.as_ref().is_some_and(|only| only != field_name) {
            continue;
        }
        let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !vfs.file_exists(&field_path) {
            continue;
        }
        let field = vfs.get_parsed::<FLD>(&field_path)?;
        if field.entities.is_empty() {
            continue;
        }
        let arena =
            match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena) {
                Ok(arena) => arena,
                Err(err) => {
                    error!("parse failed field={}: {}", field.name, err);
                    continue;
                }
            };
        scan_field(field_name, &field, &arena);
    }
    Ok(())
}

/// Prints the sites of a field under its maplist name.
///
/// Some archive members carry another internal name, for example `5tower`
/// for maplist entry `tower5`.
fn scan_field(field_name: &str, field: &FLD, arena: &ParsedArena) {
    for pc in 0..arena.len() {
        let Some((offset, opcode)) = arena.get(pc) else {
            continue;
        };
        let Some((kind, detail)) = classify(opcode) else {
            continue;
        };
        let Some(script) = script_of(field, *offset) else {
            continue;
        };
        let pcs = script_pcs(arena, &script);
        let guards = conditions(arena, &pcs, *offset).join(" & ");
        let message = nearest_message(field, arena, &pcs, pc);
        println!(
            "{}\t{}\t{}\t{:#06x}\t{kind}\t{detail}\t{guards}\t{message}",
            field_name, script.entity, script.slots, offset
        );
    }
}

/// Returns the site kind and detail of an opcode, or `None` for other opcodes.
fn classify(opcode: &FieldOpcode) -> Option<(&'static str, String)> {
    match opcode {
        FieldOpcode::StItm {
            banks,
            item_id,
            amount,
        } => Some((
            "item",
            format!(
                "item {item_id} x{amount}{}",
                variable(banks.high(), banks.low())
            ),
        )),
        FieldOpcode::SMtra {
            item_banks,
            materia_id,
            ap_low,
            ap_mid,
            ap_high,
            ..
        } => {
            let ap = u32::from(*ap_low) | (u32::from(*ap_mid) << 8) | (u32::from(*ap_high) << 16);
            Some((
                "materia",
                format!(
                    "materia {materia_id} ap {ap}{}",
                    variable(item_banks.high(), item_banks.low())
                ),
            ))
        }
        FieldOpcode::GoldU {
            banks,
            low_amount,
            high_amount,
        } => {
            let gil = u32::from(*low_amount) | (u32::from(*high_amount) << 16);
            Some((
                "gil",
                format!("gil {gil}{}", variable(banks.high(), banks.low())),
            ))
        }
        FieldOpcode::BitOn {
            banks,
            address,
            bit,
        } if matches!(banks.high(), BankId::Bank1U8) && (64..=71).contains(address) => {
            let index = u16::from(*address - 64) * 8 + u16::from(*bit);
            Some(("key_item", format!("key item {index}")))
        }
        FieldOpcode::PrtyP { character } => Some(("party", format!("PrtyP {character:?}"))),
        FieldOpcode::MmbUd { setting, character } => {
            Some(("party", format!("MmbUd {setting:?} {character:?}")))
        }
        FieldOpcode::Battle { battle_id, .. } => Some(("battle", format!("battle {battle_id}"))),
        FieldOpcode::Menu {
            menu_type: MenuKind::Shop,
            param,
            ..
        } => Some(("shop", format!("shop {param}"))),
        _ => None,
    }
}

/// Returns a marker when an operand comes from a variable instead of a literal.
fn variable(high: &BankId, low: &BankId) -> &'static str {
    if matches!(high, BankId::Literal) && matches!(low, BankId::Literal) {
        ""
    } else {
        " (variable)"
    }
}

/// Returns the nearest message of the same script with its dialog text.
fn nearest_message(field: &FLD, arena: &ParsedArena, pcs: &[usize], site_pc: usize) -> String {
    let Some(position) = pcs.iter().position(|pc| *pc == site_pc) else {
        return String::new();
    };
    // Searches after the site first, because most scripts grant before they
    // show the message, then before the site.
    let after = pcs.iter().skip(position + 1).take(MESSAGE_WINDOW);
    let before = pcs.iter().take(position).rev().take(MESSAGE_WINDOW);
    for pc in after.chain(before) {
        let dialog = match arena.get(*pc) {
            Some((_, FieldOpcode::Message { dialog, .. })) => *dialog,
            Some((_, FieldOpcode::Ask { dialog, .. })) => *dialog,
            _ => continue,
        };
        let text = field
            .dialogs
            .get(usize::from(dialog))
            .map(|text| text.to_string().replace('\n', " "))
            .unwrap_or_default();
        return format!("[{dialog}] {text}");
    }
    String::new()
}
