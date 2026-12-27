//! Adds the companions that a field with a party split has no entity for.
//!
//! The stock fields give entities only to the characters that the story can
//! bring there. When scripts split the party, a member without an entity does
//! not step out. In a game with a selectable leader any character can stand
//! in any field, so [`add`] gives an entity and a model to every available
//! playable character that the field lacks. The entity binds the character and
//! has no other script: it follows the split and the join, but has no lines
//! and no gestures.

use lifestream_render::model::figure::{of_skeleton, usual, FIGURES};

use anyhow::{ensure, Context, Result};
use lifestream_formats::{
    fld::{AnimationName, Entity, ENTITY_SCRIPT_COUNT},
    CharacterId, FLD,
};
use lifestream_state::FF7Memory;
use lifestream_vm_field::{FieldOpcode, ParsedArena};

/// Opcode byte of [`FieldOpcode::Char`].
const CHAR: u8 = 0xa1;

/// Opcode byte of [`FieldOpcode::PC`].
const PC: u8 = 0xa0;

/// Opcode byte of [`FieldOpcode::Ret`].
const RET: u8 = 0x00;

/// Appends the missing companions to a field whose scripts split the party.
///
/// The models are those of the script identities; the cast of the field
/// replaces them like the stock models. They take the scale and the lights of
/// the first playable character of the field; a field without one stays
/// unchanged, as does every field without a selectable leader. Cloud's
/// identity always leads, so it is never missing among the companions.
pub(crate) fn add(field: &mut FLD, memory: &FF7Memory) -> Result<()> {
    if memory.leader().is_none() {
        return Ok(());
    }
    let arena = ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena)?;
    let mut splits = false;
    let mut bound = Vec::new();
    for (_, opcode) in (0..arena.len()).filter_map(|pc| arena.get(pc)) {
        match opcode {
            FieldOpcode::Split { .. } => splits = true,
            FieldOpcode::PC { character } => bound.push(*character),
            _ => {}
        }
    }
    let template = field
        .models
        .iter()
        .find(|model| of_skeleton(&model.hrc).is_some() && model.animations.len() >= 3)
        .cloned();
    let Some(template) = template.filter(|_| splits) else {
        return Ok(());
    };
    for character in FIGURES.iter().map(|figure| figure.character) {
        if character == CharacterId::Cloud
            || bound.contains(&character)
            || !memory.is_character_available(&memory.seat(character))
        {
            continue;
        }
        let figure = usual(character).context("character has no figure")?;
        let model = u8::try_from(field.models.len()).context("the field has too many models")?;
        let mut data = template.clone();
        data.name = format!("companion_{}", character.to_raw());
        data.hrc = format!("{}.HRC", figure.skeleton);
        data.animations = figure
            .clips
            .iter()
            .zip(&template.animations)
            .map(|(clip, animation)| AnimationName {
                name: clip.to_string(),
                speed_factor: animation.speed_factor,
            })
            .collect();
        field.models.push(data);
        let start = field.script_arena.len();
        // The first return ends the init script, the second the main script and every request.
        field
            .script_arena
            .extend([CHAR, model, PC, character.to_raw(), RET, RET]);
        ensure!(
            field.script_arena.len() <= usize::from(u16::MAX),
            "the script arena is full"
        );
        let mut offsets = [Some(u16::try_from(start + 5)?); ENTITY_SCRIPT_COUNT];
        offsets[0] = Some(u16::try_from(start)?);
        field.entities.push(Entity {
            name: format!("member{}", character.to_raw()),
            script_entry_offsets: offsets,
        });
    }
    Ok(())
}
