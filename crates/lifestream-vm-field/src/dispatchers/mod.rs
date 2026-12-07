//! Field VM execution modules.
//!
//! Opcode handlers are split by domain to keep file sizes manageable.
//! Core stepping and scheduling live in [`crate::dispatch`] and [`crate::tick`].
//!
//! Handler dispatchers are grouped here:
//!
//! | Module | Opcodes |
//! |---|---|
//! | [`control_flow`] | `RET`, `REQ*`, `JMP*`, `IF*`, `WAIT`, key checks |
//! | [`akao`] | `AKAO` and `AKAO2` placeholders |
//! | [`special`] | Flattened `SPECIAL` opcode placeholders |
//! | [`unused`] | Reserved/invalid opcode placeholders (`UNUSED*`, `NOP`) |
//! | [`extension`] | Lifestream patch opcodes `SIGNAL` and `QUERY` |
//! | [`arithmetic`] | Memory read/write, math, RNG, `SIN`/`COS` |
//! | [`animation`] | Animation playback and presentation state |
//! | [`kawai`] | KAWAI graphics effect requests and waits |
//! | [`movement`] | Movement, walking, turning, positioning, and collision controls |
//! | [`fade`] | Screen fade start and completion waits |
//! | [`line`] | Line-trigger geometry and state |
//! | [`map`] | Map transitions, map presentation, and current-disc state |
//! | [`ui`] | Windows, dialogs, menus |
//! | [`party`] | Party management and character status |
//! | [`battle`] | Battle setup and battle result handling |
//! | [`inventory`] | Inventory, materia, and currency |
//! | [`background`] | Background scroll/layer-Z/movie and state-bit updates |
//! | [`world`] | Map jumps, fades, triggers, and world state |
//! | [`movie`] | FMV movie selection, playback, and frame reads |
//! | [`camera`] | Camera scroll, shake, view-height offset, and `MVCAM` latch |
//! | [`palette`] | Palette operations |
//! | [`sound`] | Music and SFX |

mod akao;
mod animation;
mod arithmetic;
mod background;
mod battle;
mod camera;
mod control_flow;
mod extension;
mod fade;
mod inventory;
mod kawai;
mod line;
mod map;
mod movement;
mod movie;
mod palette;
mod party;
mod sound;
mod special;
mod ui;
mod unused;
