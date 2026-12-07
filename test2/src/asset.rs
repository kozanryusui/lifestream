//! Decompiles and compiles the asset families: the native data that is not
//! script or text.
//!
//! | Module | Responsibility |
//! | --- | --- |
//! | [`archive_texture`] | Texture members of archives whose loaders draw fixed regions |
//! | [`battle`] | Enemies, formations, collections, and attacks of `scene.bin` |
//! | [`battle_effect`] | Effect resources of `magic.lgp` and the loose battle files |
//! | [`battle_square`] | Battle Square handicap table of `co.bin` |
//! | [`battle_model`] | Model packages of `battle.lgp` |
//! | [`credits`] | Ending credits lines, fonts, and attract artwork of `cr_us.lgp` |
//! | [`disc`] | Disc change and game over screens of `disc_us.lgp` |
//! | [`field`] | Field sections 1 to 8 and the field container settings |
//! | [`kernel`] | Gameplay sections of `KERNEL.BIN` |
//! | [`menu`] | Menu textures of `menu_us.lgp` and the glyph width table of `window.bin` |
//! | [`model`] | Field and world skeletons, parts, meshes, textures, and animations |
//! | [`movie`] | Movies and the movie cameras of `moviecam.lgp` |
//! | [`music`] | The track list `music.idx` and the OGG and WAV tracks |
//! | [`sound`] | The sound effects of `audio.fmt` and `audio.dat` |
//! | [`named`] | Named values: selectors as names and bit fields as lists of names |
//! | [`names`] | Names of native IDs for source comments |
//! | [`reader`] | Typed reads of asset configuration files and text tables with diagnostics |
//! | [`world_map`] | World terrain and the `wm.ta`, `field.tbl`, `atn.tbl`, and `enc_w.bin` tables |

pub mod archive_texture;
pub mod battle;
pub mod battle_effect;
pub mod battle_model;
pub mod battle_square;
pub mod credits;
pub mod disc;
pub mod field;
pub mod kernel;
pub mod menu;
pub mod model;
pub mod movie;
pub mod music;
pub mod named;
pub mod names;
pub mod reader;
pub mod sound;
pub mod world_map;
