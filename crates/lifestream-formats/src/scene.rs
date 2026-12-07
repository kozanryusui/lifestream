//! Parser for the `scene.bin` battle scene archive.
//!
//! `scene.bin` contains all battle encounter data for the game. It is
//! organized as a sequence of 8 KiB blocks, each holding up to 16
//! gzip-compressed battle collections. A single [`BattleCollection`]
//! describes:
//!
//! - Up to 3 enemies (with stats, AI script offsets, and item drops)
//! - 4 battle formation configurations (enemy positions, visibility, etc.)
//! - 4 camera setups for battle cinematography
//! - Up to 32 attack definitions with names
//! - Formation and enemy AI script bytecode
//!
//! The parser reads blocks until EOF, decompresses each entry, and collects
//! all [`BattleCollection`] records into a flat vector.
//!
//! # Note
//!
//! Formation and enemy arenas retain their root tables and bytecode for the
//! battle interpreter. Root offsets are relative to the start of each arena.

use crate::{common::compression::decompress_gzip, Parsable};
use crate::{
    common::geometry::VectorI16,
    common::text::{Battle, Text},
    kernel::kernel1::attack::Attack,
    Element, StatusEffect,
};

use anyhow::{bail, Context, Result};
use binrw::BinRead;
use log::debug;
use std::io::Cursor;

/// Representation of the `scene.bin` archive.
pub struct Scene {
    /// Battle collections from all scene blocks.
    pub battle_collections: Vec<BattleCollection>,
}

/// Compressed archive block length in bytes.
const SCENE_BLOCK_SIZE: usize = 0x2000;

impl Parsable for Scene {
    /// Recognizes the battle archive filename.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("scene.bin")
    }

    /// Reads complete archive blocks and checks collection ranges before decompression.
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut battle_collections = Vec::<BattleCollection>::new();
        let mut block_index = 0usize;
        let mut block = [0u8; SCENE_BLOCK_SIZE];

        loop {
            if reader.read(&mut block[..1])? == 0 {
                return Ok(Self { battle_collections });
            }
            reader
                .read_exact(&mut block[1..])
                .with_context(|| format!("truncated scene block {block_index}"))?;

            debug!("parsing scene block {}", block_index);
            let header = <[u32; 16]>::read_le(&mut Cursor::new(&block))?;
            let mut offsets = Vec::new();
            for word_offset in header.iter().take_while(|offset| **offset != u32::MAX) {
                let offset = usize::try_from(*word_offset)?
                    .checked_mul(4)
                    .context("scene collection offset exceeds addressable bytes")?;
                if !(64..SCENE_BLOCK_SIZE).contains(&offset) {
                    bail!("scene block {block_index}: collection offset {offset} is outside its payload");
                }
                offsets.push(offset);
            }

            offsets.push(SCENE_BLOCK_SIZE);

            for (j, pair) in offsets.windows(2).enumerate() {
                let [offset, end] = pair else {
                    continue;
                };
                let compressed_battle = block.get(*offset..*end)
                    .filter(|bytes| !bytes.is_empty())
                    .with_context(|| format!("scene block {block_index}: invalid collection {j} range {offset}..{end}"))?;
                debug!(
                    "decompressing scene block {}, battle collection {}",
                    block_index, j
                );
                let decompressed_battle = decompress_gzip(compressed_battle, 8192)?;
                battle_collections.push(
                    BattleCollection::read_le(&mut Cursor::new(&decompressed_battle))
                        .with_context(|| format!("scene block {block_index}, collection {j}"))?,
                );
            }

            block_index += 1;
        }
    }
}

#[derive(BinRead, Debug)]
/// A battle collection entry within a scene block.
pub struct BattleCollection {
    /// Raw enemy ids for the three enemy data records in this collection.
    pub enemy_ids: [u16; 3],
    #[br(magic = 0xFFFFu16)]
    /// Battle configuration records for the four formation ids in this collection.
    pub battle_configs: [BattleConfig; 4],
    /// Camera records for the four formation ids in this collection.
    pub camera_data: [CameraData; 4],
    /// Formation slots for the four formation ids in this collection.
    pub formations: [[FormationData; 6]; 4],
    /// Enemy stat and action data records matched by [`BattleCollection::enemy_ids`].
    pub enemy_data: [EnemyData; 3],
    /// Attack records used by enemies and local scene scripts.
    pub attack_data: [Attack; 32],
    /// Attack ids of the [`BattleCollection::attack_data`] entries; `None` marks an unused entry.
    #[br(map = |ids: [u16; 32]| ids.map(|id| (id != 0xffff).then_some(id)))]
    pub attack_id: [Option<u16>; 32],
    #[br(map = |x: [u8; 32*32]| x
        .chunks_exact(32)
        .map(|c| Text::<Battle>::parse(c).inspect_err(|e| log::warn!("Bad attack name text: {e}"))
             .unwrap_or(Text::new()))
        .collect())]
    /// Attack names for [`BattleCollection::attack_data`] entries.
    pub attack_names: Vec<Text<Battle>>,
    /// Formation group offsets in bytes from the formation arena; 0xffff means absent.
    pub formation_script_offsets: [u16; 4],
    /// Formation arena bytes following its root table, retained for the battle interpreter.
    ///
    /// Group offsets include the root table's eight bytes.
    pub formation_script_data: [u8; 504],
    /// Enemy group offsets in bytes from the enemy arena; 0xffff means absent.
    pub enemy_script_offsets: [u16; 3],
    /// Enemy arena bytes following its root table, retained for the battle interpreter.
    ///
    /// Group offsets include the root table's six bytes.
    pub enemy_script_data: [u8; 4090],
}

#[derive(BinRead, Debug)]
/// Battle configuration values for a formation id.
pub struct BattleConfig {
    /// Battle location id; `None` marks a placeholder formation that no battle uses.
    #[br(map = |id: u16| (id != 0xffff).then_some(id))]
    pub location_id: Option<u16>,
    /// Formation that a chained battle continues with.
    #[br(map = |id: u16| (id != 0xffff).then_some(id))]
    pub next_battle_id: Option<u16>,
    /// Escape counter value from `scene.bin`.
    pub escape_counter: u16,
    #[br(magic = 0xFFFFu16)]
    /// Formations of the battle arena's later rounds, in order.
    #[br(map = |ids: [u16; 4]| ids.into_iter().filter(|id| *id != 0xffff).collect())]
    pub next_battle_arena_ids: Vec<u16>,
    /// Raw configuration flags; [`BattleConfig::escapable`] and the fields after it name the known bits.
    _flags: u16,
    /// Lets the party escape (flag bit `0x4`).
    #[br(calc = _flags & 0x4 != 0)]
    pub escapable: bool,
    /// Plays the victory poses at the end (flag bit `0x8`).
    #[br(calc = _flags & 0x8 != 0)]
    pub victory_pose: bool,
    /// Lets a preemptive strike change the layout (flag bit `0x10`).
    #[br(calc = _flags & 0x10 != 0)]
    pub preemptive_allowed: bool,
    /// Battle layout selector from `scene.bin`.
    pub layout: BattleLayout,
    /// Pre-battle camera id from `scene.bin`.
    pub camera_id_pre_battle: u8,
}

#[derive(BinRead, Debug)]
/// Camera pose record stored in `scene.bin`.
pub struct BattleCamera {
    /// Camera position in native battle world units.
    pub position: VectorI16,
    /// Camera look-at point in native battle world units.
    pub focus: VectorI16,
}

#[derive(BinRead, Debug)]
/// Camera set for a battle formation.
pub struct CameraData {
    /// Camera poses indexed by the runtime selector; pose zero supplies the idle camera.
    pub poses: [BattleCamera; 4],
}

#[derive(BinRead, Debug)]
/// Enemy slot placement and startup flags for a formation.
pub struct FormationData {
    /// Enemy id of this slot; `None` leaves the slot empty.
    #[br(map = |id: u16| (id != 0xffff).then_some(id))]
    pub enemy_id: Option<u16>,
    /// Enemy position in original battle coordinate units.
    pub position: VectorI16,
    /// Row value from `scene.bin`.
    pub row: u16,
    /// Cover categories, one bit each; an enemy in a nearer row that shares a category covers this one.
    pub cover_categories: u16,
    /// Raw formation initialization flags from `scene.bin`.
    _init_flags: u32,
    #[br(calc = _init_flags & 0x1 != 0)]
    /// Visibility flag derived from raw initialization bit `0x1`.
    pub visible: bool,
    #[br(calc = _init_flags & 0x2 != 0)]
    /// Facing flag derived from raw initialization bit `0x2`.
    pub face_away: bool,
    #[br(calc = _init_flags & 0x4 != 0)]
    /// Display eligibility derived from raw initialization bit `0x4`.
    ///
    /// An enemy without it does not draw until a revival restores eligibility.
    /// Hojo's samples in formation 856 clear it and appear when Capsule revives them.
    pub display_eligible: bool,
    #[br(calc = _init_flags & 0x8 != 0)]
    /// Targetable flag derived from raw initialization bit `0x8`.
    pub targetable: bool,
    #[br(calc = _init_flags & 0x10 != 0)]
    /// Main-script startup flag derived from raw initialization bit `0x10`.
    pub main_script_active: bool,
}

#[derive(BinRead, Debug)]
/// Enemy stat, action, reward, and resistance record from `scene.bin`.
pub struct EnemyData {
    /// Enemy display name decoded from the 32-byte scene text field.
    #[br(map = |x: [u8; 32]| Text::<Battle>::parse(&x).unwrap_or(Text::new()))]
    pub name: Text<Battle>,
    /// Enemy level value from `scene.bin`.
    pub level: u8,
    /// Enemy speed value from `scene.bin`.
    pub speed: u8,
    /// Enemy luck value from `scene.bin`.
    pub luck: u8,
    /// Enemy evade value from `scene.bin`.
    pub evade: u8,
    /// Enemy strength value from `scene.bin`.
    pub strength: u8,
    /// Enemy physical defense value from `scene.bin`.
    pub defense_physical: u8,
    /// Enemy magic value from `scene.bin`.
    pub magic: u8,
    /// Enemy magic defense value from `scene.bin`.
    pub defense_magic: u8,
    /// Element or status slots used by [`EnemyData::element_rates`].
    #[br(map = |x: [u8; 8]| x.iter().map(|&c| ElementModification::from_u8(c)).collect())]
    pub element_modifications: Vec<ElementModification>,
    /// Element or status response rates paired with [`EnemyData::element_modifications`].
    pub element_rates: [ElementRate; 8],
    /// Actor animation stream ids for up to 16 enemy actions.
    pub action_animation_ids: [u8; 16],
    /// Attack ids of up to 16 enemy actions; `None` marks an unused action.
    #[br(map = |ids: [u16; 16]| ids.map(|id| (id != 0xffff).then_some(id)))]
    pub attack_ids: [Option<u16>; 16],
    /// Attack camera ids of the enemy actions; `None` keeps the attack's own camera.
    #[br(map = |ids: [u16; 16]| ids.map(|id| (id != 0xffff).then_some(id)))]
    pub attack_camera_ids: [Option<u16>; 16],
    /// Raw item slot rates; [`EnemyData::items`] holds the decoded slots.
    _item_rates: [u8; 4],
    /// Raw item slot ids; [`EnemyData::items`] holds the decoded slots.
    _item_ids: [u16; 4],
    /// Drop and steal slots in slot order.
    ///
    /// Rate bits `0xc0` select the slot: zero drops, `0x80` steals. Slots with
    /// other selectors or id `0xffff` are not listed.
    #[br(calc = EnemyItem::slots(&_item_rates, &_item_ids))]
    pub items: Vec<EnemyItem>,
    /// Attack ids available through manipulate.
    pub attack_ids_manipulated: [u16; 3],
    /// Raw AI flags; only bit 0, [`EnemyData::selects_while_silenced`], has a known behavior.
    _ai_flags: u16,
    /// Lets the main script select actions during [`crate::StatusEffect::Silence`].
    #[br(calc = _ai_flags & 1 != 0)]
    pub selects_while_silenced: bool,
    /// Enemy maximum MP.
    pub mp: u16,
    /// AP reward value.
    pub ap: u16,
    /// Item that Morph turns the enemy into.
    #[br(map = |id: u16| (id != 0xffff).then(|| SceneItem::from_raw(id)))]
    pub morph: Option<SceneItem>,
    /// Back-damage multiplier in eighths.
    pub multiplier_back_damage: u8,
    /// Enemy maximum HP.
    ///
    /// The byte before it is unused: `0xFF` in English, other values in the translated files.
    #[br(pad_before = 1)]
    pub hp: u32,
    /// EXP reward value.
    pub exp: u32,
    /// Gil reward value.
    pub gil: u32,
    #[br(pad_after = 4)]
    /// Statuses that the enemy is immune to.
    #[br(map = |allowed: u32| immunities(allowed))]
    pub immunities: Vec<StatusEffect>,
}

/// Item that an enemy drops, yields to Steal or turns into under Morph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneItem {
    /// Inventory item id; raw ids below `0x180`.
    Item(u16),
    /// Materia id; raw ids from `0x180`, less `0x180`.
    Materia(u16),
}

impl SceneItem {
    /// Converts a raw scene item id.
    fn from_raw(id: u16) -> Self {
        match id.checked_sub(0x180) {
            Some(materia) => Self::Materia(materia),
            None => Self::Item(id),
        }
    }
}

/// A drop or steal slot of an enemy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyItem {
    /// Item of the slot.
    pub item: SceneItem,
    /// Whether the enemy drops the item or yields it to Steal, with its chance.
    pub kind: EnemyItemKind,
}

/// Selects how an enemy gives an item slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyItemKind {
    /// Drops the item after the battle with a chance of `chance` in 64, `1..=64`.
    Drop {
        /// Chance in 64ths, from the rate's low six bits plus one.
        chance: u8,
    },
    /// Yields the item to Steal; the rate's low six bits enter the steal formula.
    Steal {
        /// Steal rate, `0..=63`.
        rate: u8,
    },
}

impl EnemyItem {
    /// Decodes the four raw item slots.
    fn slots(rates: &[u8; 4], ids: &[u16; 4]) -> Vec<Self> {
        rates
            .iter()
            .zip(ids)
            .filter(|(_, id)| **id != 0xffff)
            .filter_map(|(rate, id)| {
                let kind = match rate & 0xc0 {
                    0x00 => EnemyItemKind::Drop {
                        chance: (rate & 0x3f) + 1,
                    },
                    0x80 => EnemyItemKind::Steal { rate: rate & 0x3f },
                    _ => return None,
                };
                Some(Self {
                    item: SceneItem::from_raw(*id),
                    kind,
                })
            })
            .collect()
    }
}

/// Lists the statuses whose bit is clear in a scene status mask.
fn immunities(allowed: u32) -> Vec<StatusEffect> {
    (0u8..32)
        .filter(|bit| allowed & (1 << bit) == 0)
        .filter_map(|bit| StatusEffect::read_le(&mut Cursor::new(&[bit])).ok())
        .collect()
}

#[derive(Debug)]
/// Element or status selector used by an enemy resistance slot.
pub enum ElementModification {
    /// Element selector from raw values `0x00..=0x1f`.
    Element {
        /// Element id decoded from the raw scene byte.
        element: Element,
    },
    /// Status selector from raw values above `0x1f`.
    Status {
        /// Status id decoded from the low five bits of the raw scene byte.
        status: StatusEffect,
    },
}

impl ElementModification {
    /// Converts a raw scene resistance selector byte.
    fn from_u8(value: u8) -> Self {
        if value <= 0x1F {
            Self::Element {
                element: Element::from_raw(value).unwrap_or(Element::None),
            }
        } else {
            Self::Status {
                status: StatusEffect::read_le(&mut std::io::Cursor::new(&[value & 0x1F]))
                    .unwrap_or(StatusEffect::None),
            }
        }
    }
}

#[derive(BinRead, Debug, Clone, Copy)]
#[br(repr = u8)]
/// Element or status response rate selector.
pub enum ElementRate {
    /// Type `0`: death response.
    Death = 0,
    /// Type `1`: physical and magic actions hit for sure.
    SureHit = 1,
    /// Type `2`: double damage response.
    DoubleDamage = 2,
    /// Type `3`: normal damage response.
    Normal = 3,
    /// Type `4`: half damage response.
    HalfDamage = 4,
    /// Type `5`: nullify damage response.
    NullifyDamage = 5,
    /// Type `6`: absorb damage response.
    Absorb = 6,
    /// Type `7`: full cure response.
    FullCure = 7,
    /// Type `0xff`: no response.
    None = 0xFF,
}

#[derive(BinRead, Debug, Clone, Copy)]
#[br(repr = u8)]
/// Battle layout selector for a formation.
pub enum BattleLayout {
    /// Type `0`: normal battle layout.
    Normal = 0,
    /// Type `1`: preemptive battle layout.
    Preemptive = 1,
    /// Type `2`: back attack battle layout.
    BackAttack = 2,
    /// Type `3`: side attack battle layout.
    SideAttack = 3,
    /// Type `4`: pincer attack battle layout.
    PincerAttack = 4,
    /// Type `5`: pincer attack battle layout variant.
    PincerAttack2 = 5,
    /// Type `6`: side attack battle layout variant.
    SideAttack2 = 6,
    /// Type `7`: side attack battle layout variant.
    SideAttack3 = 7,
    /// Type `8`: forced front-row battle layout.
    ForcedFrontRow = 8,
    /// Type `0xff`: no battle layout.
    None = 0xFF,
}

impl BattleLayout {
    /// Reports whether party members can switch between the front and back row.
    ///
    /// The normal, preemptive and back attack layouts allow it; side, pincer and
    /// forced front-row layouts keep every row. The original's behavior for
    /// [`BattleLayout::None`] is not established, so it keeps rows too.
    pub fn allows_row_change(&self) -> bool {
        matches!(self, Self::Normal | Self::Preemptive | Self::BackAttack)
    }
}
