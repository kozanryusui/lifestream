//! Command section parsing for KERNEL.BIN.
use super::types::TargetFlags;

use binrw::{binread, BinRead};

#[binread]
#[derive(Debug)]
/// Command data record.
pub struct Command {
    /// Menu action opened when the command is chosen.
    #[br(temp)]
    cursor_action: Action,
    /// Command targeting; `None` keeps the loaded attack's targeting (flag byte `0xff`).
    #[br(map = |flags: TargetFlags| (flags.flag_byte != 0xff).then_some(flags))]
    pub target_flags: Option<TargetFlags>,
    #[br(magic = 0xFFFFu16)]
    /// Camera id for a single recipient; `None` keeps the loaded attack's camera.
    #[br(map = |id: u16| (id != 0xffff).then_some(id))]
    pub camera_id_single: Option<u16>,
    /// Camera id for several recipients; `None` keeps the loaded attack's camera.
    #[br(map = |id: u16| (id != 0xffff).then_some(id))]
    pub camera_id_multi: Option<u16>,
}

#[derive(BinRead, Debug)]
#[br(repr = u8)]
/// UI action associated with a command.
pub enum Action {
    /// Perform command immediately
    Direct = 0,
    /// Open magic menu
    Magic,
    /// Open summon menu
    Summon,
    /// Open item menu
    Item,
    /// Open enemy skill window
    EnemySkill,
    /// Open throw window
    Throw,
    /// Open limit window
    Limit,
    /// Select target
    Target,
    /// Open double magic window
    DoubleMagic,
    /// Open double summon window
    DoubleSummon,
    /// Open double item window
    DoubleItem,
    /// Open coin toss menu
    Coin,
    /// Marks an unused command record.
    None = 0xFF,
}
