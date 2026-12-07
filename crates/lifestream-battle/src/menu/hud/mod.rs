//! Presents command selection and pause state through the common UI toolkit.
//!
//! The battle scene owns the screen hierarchy. Fixed selection remains on the
//! scene root; rendering reads it without submitting commands. Target cursors
//! project interpolated model points after transform propagation each frame.

pub(crate) mod bars;
pub(crate) mod countdown;
pub(crate) mod detail;
pub(crate) mod gil;
pub(crate) mod help;
pub(crate) mod label;
pub(crate) mod lists;
pub(crate) mod panel;
pub(crate) mod party_switch;
pub(crate) mod pointer;
mod present;
pub(crate) mod reels;
pub(crate) mod sample;
mod spawn;
pub(crate) mod square;
pub(crate) mod status_marker;

pub(crate) use present::{
    animate, command_widths, hide_moving_hands, latch_positions, project, refresh, side_rows,
    ActorScreenPositions,
};
pub(crate) use spawn::spawn;

use self::gil::GilValue;
use super::state::CommandChoice;
use crate::{art::PanelPalette, combatant::ActorId, outcome::presentation::EndingPresentation};
use lifestream_ui::atlas::UiGlyphMaterial;

use bevy::prelude::*;
use lifestream_formats::{battle::action::ConditionDisplay, ItemId};

/// Marks a screen that retires with its battle scene hierarchy.
#[derive(Component)]
pub(crate) struct MenuScreen;

/// Hides the battle menu screen in [`Update`] once the ending presentation starts.
pub(crate) fn hide_on_ending(
    roots: Query<(), With<EndingPresentation>>,
    mut screens: Query<&mut Visibility, With<MenuScreen>>,
) {
    if roots.is_empty() {
        return;
    }
    for mut visibility in &mut screens {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

/// Marks battle roots whose screen construction has finished.
#[derive(Component)]
pub(crate) struct ScreenReady;

/// Selects the fixed-state visibility policy for a battle window.
#[derive(Component)]
#[require(WindowMotion)]
pub(crate) enum FocusWindow {
    /// Displays ordinary commands while command selection owns focus.
    Commands,
    /// Displays the Change window while command selection rests on Change.
    Change,
    /// Displays the Defend window while command selection rests on Defend.
    Defend,
    /// Displays the selected Magic, Summon or Item list through recipient selection.
    List {
        /// Construction-selected command family controlling this window's visibility.
        choice: CommandChoice,
    },
    /// Displays window 21 over the list while recipients are chosen for a
    /// Magic or Item entry whose record selects this resource.
    Detail {
        /// Construction-selected resource that the window lists.
        condition: ConditionDisplay,
    },
    /// Displays the Gil Toss window while a Coin amount is chosen.
    Gil,
    /// Displays the reel window while Tifa's reels or Cait Sith's Slots spin.
    Reels,
    /// Displays window 28 between Battle Square rounds.
    Square,
    /// Displays window 9 while the party switch prompt waits for a choice.
    PartySwitch,
    /// Displays the pause label while combat timers are explicitly paused.
    Pause,
}

/// Sizes a focus window while it opens and closes on the 60 Hz menu clock.
///
/// [`animate`] owns the fields and steps them twice per fixed tick; [`refresh`]
/// presents the size as the window's scale around its center.
#[derive(Component, Default)]
pub(crate) struct WindowMotion {
    /// Opening state; a new window starts closed.
    phase: WindowPhase,
    /// Displayed width in logical UI pixels, at least 1 while the window shows.
    width: i32,
    /// Displayed height in logical UI pixels, at least 1 while the window shows.
    height: i32,
    /// Menu actor the window opened for; a different actor closes the window first.
    owner: Option<ActorId>,
}

/// Lists the opening states of a [`WindowMotion`].
#[derive(Default, PartialEq, Eq)]
enum WindowPhase {
    /// Hidden.
    #[default]
    Closed,
    /// Grows by a fifth of each full dimension per step.
    Opening,
    /// Shown at full size.
    Open,
    /// Shrinks by a quarter of each full dimension per step.
    Closing,
}

/// Marks the command hand driven by retained menu focus each render frame.
#[derive(Component)]
pub(crate) struct CommandCursor;

/// Marks the fixed hand in the Change or Defend window, shown with its window.
#[derive(Component)]
pub(crate) struct DefendCursor;

/// Binds a retained command label to its command grid cell.
#[derive(Component)]
pub(crate) struct CommandLabel {
    /// Construction-owned zero-based grid row, [`CHANGE_ROW`] or [`DEFEND_ROW`].
    row: usize,
    /// Construction-owned zero-based grid column, zero through three; zero in the side windows.
    column: usize,
}

/// Lists the logical command window widths for one to four command columns.
///
/// Opening the command panel replaces the record width 55 with these values from
/// table `0091e800`.
pub(crate) const COMMAND_WIDTHS: [f32; 4] = [60.0, 109.0, 157.0, 197.0];

/// Returns a command column's window-local X offset in logical pixels.
///
/// Columns are 44 pixels apart, and every column after the first moves 8 more:
/// labels sit at `6 + 44c + 8·[c > 0]`.
pub(crate) fn column_x(column: usize) -> f32 {
    44.0 * column as f32 + if column > 0 { 8.0 } else { 0.0 }
}

/// Returns the number of command columns, from one through four.
///
/// The count is the column of the last occupied cell plus one, as the original
/// derives it from the derived command cells.
pub(crate) fn command_columns(commands: &[Option<CommandChoice>]) -> usize {
    commands
        .iter()
        .rposition(Option::is_some)
        .map_or(1, |index| index / 4 + 1)
        .clamp(1, COMMAND_WIDTHS.len())
}

/// Retains the X shift in logical pixels applied to command window content.
///
/// The window widens to the right from its left edge, while its content is placed
/// relative to its center; [`present::command_widths`] keeps the content's
/// top-left placement by shifting it by half the width change.
#[derive(Component, Default)]
pub(crate) struct WidthShift(f32);

/// Marks the [`CommandLabel`] in the Defend window instead of a grid row.
pub(crate) const DEFEND_ROW: usize = usize::MAX;

/// Marks the [`CommandLabel`] in the Change window instead of a grid row.
pub(crate) const CHANGE_ROW: usize = usize::MAX - 1;

/// Marks a Limit level icon in the Limit list; only the selecting actor's level shows.
#[derive(Component)]
pub(crate) struct LimitLevelIcon {
    /// Construction-owned zero-based level index, 0 for level 1.
    level: usize,
}

/// Height of the Limit list window at spawn, in logical UI pixels.
pub(crate) const LIMIT_WINDOW_HEIGHT: f32 = 56.0;

/// Marks the Limit list window, whose height follows the selecting actor's Limit count.
///
/// [`lists::limit_levels`] resizes the window when the count changes.
#[derive(Component)]
pub(crate) struct LimitWindow {
    /// Limit count the window is sized for, 1 through 3; 0 before the first resize.
    rows: usize,
    /// Window root depth in Bevy UI coordinates.
    z: f32,
    /// Content root that holds the list content, anchored to the window's top edge.
    content: Entity,
}

/// Marks the additive red interior of the Limit list for a row count; only the current count shows.
#[derive(Component)]
pub(crate) struct LimitTint {
    /// Construction-owned Limit row count, 1 through 3.
    rows: usize,
}

/// Binds a retained list label to a visible cell.
#[derive(Component)]
pub(crate) struct ListCell {
    /// Construction-owned zero-based cell in the three-row viewport.
    index: usize,
    /// Construction-selected name or quantity field retained until screen teardown.
    field: ListField,
}

/// Marks the group-targeting marker beside a Magic grid cell.
///
/// [`lists::present`] shows it when the cell's spell can switch to group targeting.
#[derive(Component)]
pub(crate) struct GroupMarker {
    /// Construction-owned zero-based cell index in the visible three-row Magic grid.
    index: usize,
}

/// Selects the projected value consumed by a retained list label.
pub(crate) enum ListField {
    /// Displays a name in the three-column Magic grid.
    MagicName,
    /// Displays a name in the Summon list.
    SummonName,
    /// Displays a name in the two-column Enemy Skill grid.
    SkillName,
    /// Displays a name in the Limit list.
    LimitName,
    /// Displays a name in the Item list.
    ItemName,
    /// Displays available units beside an Item name.
    Stock,
}

/// Retains an Item row's icon binding until screen teardown.
#[derive(Component)]
pub(crate) struct ListIcon {
    /// Construction-owned zero-based visible row, from zero through two.
    row: usize,
    /// Last inventory identity whose sprite children belong to this root.
    shown: Option<ItemId>,
}

/// Marks the Change or Defend window, which opens beside the command row that Left or Right left.
///
/// [`side_rows`] moves the window when the row changes.
#[derive(Component)]
pub(crate) struct SideWindow {
    /// Construction-selected command: Change opens left of the grid, Defend right of it.
    change: bool,
    /// Command grid row the window is placed beside, zero through three.
    row: usize,
    /// Command column count the window is placed for, one through four.
    columns: usize,
    /// Window root depth in Bevy UI coordinates.
    z: f32,
}

/// Retains a number drawn with battle-window digit sprites in a list window.
///
/// [`lists::digits`] replaces the digit children when the value or palette changes.
#[derive(Component)]
pub(crate) struct ListDigits {
    /// Construction-selected value that the digits show.
    source: DigitSource,
    /// Construction-owned digit slot count; leading zero slots stay empty.
    slots: u32,
    /// Last drawn value and palette; absent while nothing is drawn.
    shown: Option<(u32, PanelPalette)>,
}

/// Selects the value of a [`ListDigits`] number.
#[derive(Clone, PartialEq)]
pub(crate) enum DigitSource {
    /// Available units of the Item row from zero through two.
    Stock(usize),
    /// MP cost of the selected Magic or Summon entry.
    Cost,
    /// Current MP of the actor whose list is open.
    Mp,
    /// A use count row of the selected entry's footer.
    Uses(FooterRow),
    /// An amount of the Gil Toss window.
    Gil(GilValue),
}

/// Selects a use count row of the Magic and Summon footers.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum FooterRow {
    /// Remaining All uses of a spell or remaining uses of a summon.
    All,
    /// Remaining Quadra Magic uses.
    Quadra,
}

/// Marks a footer element that shows only with its use count row.
#[derive(Component)]
pub(crate) struct FooterMark {
    /// Construction-selected row.
    row: FooterRow,
    /// Construction-selected element of the row.
    kind: FooterMarkKind,
}

/// Selects the element of a [`FooterMark`].
pub(crate) enum FooterMarkKind {
    /// Row caption text; the Quadra caption shows only in the Magic footer.
    Label,
    /// Times mark after the count.
    Times,
    /// Marker that replaces the count for unlimited uses.
    Unlimited,
}

/// Marks the list hand positioned from retained cell focus.
#[derive(Component)]
pub(crate) struct ListCursor {
    /// Construction-owned column count: three for Magic, two for Enemy Skill or one for Summon and Item.
    columns: usize,
    /// Construction-owned distance between column hands in logical UI pixels.
    spacing: f32,
    /// Construction-owned window-local Y of the first row's label, in logical UI pixels below the top edge.
    top: f32,
    /// Construction-owned distance between rows in logical UI pixels.
    row_height: f32,
    /// Construction-owned window-local X of the first column's hand center, in logical UI pixels.
    x: f32,
}

/// Selects a recipient hand whose screen position follows presented model points.
///
/// Construction creates ten hands. Fixed choices supply their ordered recipients;
/// render projection hides unused hands until selection or scene teardown.
/// While the battle lock is set, projection places every hand at a fixed anchor
/// and alternates its quad between [`Self::hand`] and [`Self::refused`].
#[derive(Component)]
pub(crate) struct TargetCursor {
    /// Construction-owned zero-based recipient ordinal, bounded to zero through nine.
    index: usize,
    /// Construction-owned hand quad and its palette material.
    hand: (Handle<Mesh>, Handle<UiGlyphMaterial>),
    /// Construction-owned quad of the hand with a red cross and its palette material.
    refused: (Handle<Mesh>, Handle<UiGlyphMaterial>),
}
