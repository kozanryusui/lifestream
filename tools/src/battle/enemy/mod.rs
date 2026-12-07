//! Inspects battle model package data for a raw enemy id.
//!
//! The tool loads the game data through the game-data VFS and checks the virtual battle
//! folder for the direct `ENEMY%03d.DAT` package and legacy four-letter split
//! members. It can also resolve a formation id through `scene.bin` and inspect
//! every enemy package used by that formation.

/// Coordinates motion-record and actor-stream inspection.
#[path = "animation.rs"]
mod animation;
/// Prints scene action mappings and named kernel attack records.
#[path = "attacks.rs"]
mod attacks;
/// Reads package integer fields and formats bounded byte previews.
#[path = "bytes.rs"]
mod bytes;
/// Parses enemy, formation, and output selections.
#[path = "cli.rs"]
mod cli;
/// Reports candidate result, sound, and control bytes in actor streams.
#[path = "cues.rs"]
mod cues;
/// Resolves formation slots to enemy packages and action stream selections.
#[path = "formation.rs"]
mod formation;
/// Prints headers from bit-packed battle motion records.
#[path = "motion.rs"]
mod motion;
/// Resolves legacy package numbers and section ids to virtual paths.
#[path = "names.rs"]
mod names;
/// Inspects direct enemy packages and legacy split members.
#[path = "package.rs"]
mod package;
/// Resolves skeleton actor-stream tables and selected bytecode ranges.
#[path = "streams.rs"]
mod streams;

use crate::data::DataPath;

use animation::AnimationSelection;
use attacks::print_kernel_skill_attacks;
pub use cli::Options;
use cli::{resolve_inspection_input, InspectionInput};
use formation::resolve_formation_enemies;
use package::inspect_enemy;

use anyhow::Result;

/// Runs the enemy package inspection tool.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let input = resolve_inspection_input(&args)?;

    match input {
        InspectionInput::Enemy { enemy_id } => {
            let animation_selection = if args.animations {
                AnimationSelection::All
            } else {
                AnimationSelection::None
            };
            inspect_enemy(&vfs, enemy_id, &animation_selection)?;
        }
        InspectionInput::Formation { formation_id } => {
            let enemies =
                resolve_formation_enemies(&vfs, formation_id, args.animations, args.attack_data)?;
            for enemy in enemies {
                let animation_selection = if args.animations {
                    AnimationSelection::Streams {
                        stream_ids: enemy.animation_stream_ids,
                    }
                } else {
                    AnimationSelection::None
                };
                inspect_enemy(&vfs, enemy.enemy_id, &animation_selection)?;
            }
        }
    }
    print_kernel_skill_attacks(&vfs, args.kernel_skill.as_slice())?;

    Ok(())
}
