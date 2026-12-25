//! Shows a data-driven list of options in a screen with the Config layout.
//!
//! A plugin writes [`OpenOptionList`] with the pages and rows; the screen
//! opens above the current scene and owns menu input while [`OptionList`]
//! exists. [`CloseOptionList`] closes it, for example when the owner starts
//! a game. [`PushOptionList`] opens a list above the open one, which stays
//! on screen below it; Cancel on the upper list returns to the lower list
//! with its page and selection. The owner reads the values from [`OptionList`] and may change
//! them, for example to load a preset; the screen draws again on every
//! change. [`OptionListEvent`] reports value changes, activated rows and the
//! close.
//!
//! A list draws as a screen with the Config layout, or as a dialog: a
//! centered window with the page name as the question and the rows below
//! it ([`OptionListLayout`]). A list whose [`OptionListCancel`] is
//! [`OptionListCancel::Report`] stays open on Cancel and reports it, so the
//! owner can push a confirmation above it.
//!
//! | Input | Effect |
//! | --- | --- |
//! | Up, Down | Select the shown row above or below; wraps |
//! | Left, Right | Step a choice or range value; clamps |
//! | Page previous, page next | Select the page; wraps |
//! | OK | Activates an action row; opens the text entry of a text row |
//! | Switch, Menu | Reported to the owner only |
//! | Cancel | Closes the screen, or reports it ([`OptionListCancel::Report`]) |
//!
//! The title screen and the party menu skip their input while the list is open.

mod input;
mod render;

use crate::options::OptionsMenu;
use crate::text_entry::TextEntrySystems;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_app::game::GameMemory;
use lifestream_ui::{
    draw::UiDrawTarget, handles::UiScreenHandle, resources::FontColor,
    text::mutable::ui_update_mutable_text, window::UiWindowId, LifestreamUi, UiPointHighRes,
    UiRectHighRes, WindowMode,
};

/// Width of the dialog window, in high-resolution menu pixels.
const DIALOG_WIDTH: u16 = 320;
/// Height of the dialog window above the rows: the question line and the
/// space below it, in high-resolution menu pixels.
pub(crate) const DIALOG_HEAD: i16 = 56;
/// Height of a dialog row, in high-resolution menu pixels.
pub(crate) const DIALOG_ROW: i16 = 36;
/// Top header window with the help text, in high-resolution menu pixels.
const HEADER_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);
/// List window, in high-resolution menu pixels.
const LIST_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 429);
/// Title window, in high-resolution menu pixels.
const TITLE_WINDOW: UiRectHighRes = UiRectHighRes::new(476, 0, 164, 51);

/// Holds the value of an option row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionListValue {
    /// One of the named values; Left and Right step through them.
    Choice {
        /// Value names in display order.
        values: Vec<String>,
        /// Index of the selected value in `values`.
        selected: usize,
    },
    /// An integer; Left and Right add or subtract `step` and clamp.
    Range {
        /// Lowest value.
        min: i64,
        /// Highest value.
        max: i64,
        /// Change per press, at least 1.
        step: i64,
        /// Current value.
        value: i64,
        /// Text shown instead of the number while the value is `min`.
        min_label: Option<String>,
    },
    /// A text that OK edits in the text entry screen.
    Text {
        /// Current text.
        value: String,
        /// Maximum number of characters.
        max_len: usize,
        /// Characters that the text entry offers.
        charset: TextCharset,
    },
    /// A command without value, such as `Start`; OK reports it.
    Action,
    /// A fixed value that OK reports like an [`OptionListValue::Action`],
    /// such as a list entry that opens its details.
    Detail(
        /// Value text shown in the value column.
        String,
    ),
}

/// Lists the character sets of text rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextCharset {
    /// Letters, digits, space and common punctuation, for names.
    #[default]
    Text,
    /// Letters, digits, `.` and `-`, for server addresses.
    Host,
    /// Digits only, for numbers such as ports.
    Digits,
}

/// Describes a row of an option list.
#[derive(Debug, Clone)]
pub struct OptionListRow {
    /// Identifier that [`OptionListEvent`] reports.
    pub key: String,
    /// Label in the left column.
    pub label: String,
    /// Help text in the header window while the row is selected.
    pub help: String,
    /// Value in the right column.
    pub value: OptionListValue,
    /// Whether the row is hidden; navigation skips it. The owner hides rows
    /// that do not apply, for example the settings of a disabled option.
    pub hidden: bool,
    /// Indent steps of the label, for rows that belong to the row above.
    pub indent: u8,
    /// Color of the label and the value on a screen; `None` for the colors
    /// of the Config menu, which depend on the value and the selection.
    pub color: Option<FontColor>,
}

impl OptionListRow {
    /// Returns a shown row without indent and own color.
    pub fn new(key: &str, label: &str, help: &str, value: OptionListValue) -> Self {
        Self {
            key: key.to_string(),
            label: label.to_string(),
            help: help.to_string(),
            value,
            hidden: false,
            indent: 0,
            color: None,
        }
    }
}

impl OptionListPage {
    /// Returns the indices of the shown rows, in display order.
    pub(crate) fn shown_rows(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.hidden)
            .map(|(index, _)| index)
            .collect()
    }
}

/// Lists the layouts of an option list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionListLayout {
    /// Full screen with the header, title and list windows of the Config menu.
    #[default]
    Screen,
    /// Centered window with the page name as the question and the shown rows
    /// of the first page; for short questions such as Yes and No. The help
    /// texts, the title and the values do not show.
    Dialog,
}

/// Lists what Cancel does on an option list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionListCancel {
    /// Closes the list and reports [`OptionListEventKind::Closed`].
    #[default]
    Close,
    /// Keeps the list open and reports [`OptionListEventKind::Cancelled`].
    Report,
}

/// Returns the window of a dialog with `rows` shown rows, centered in the
/// 640-by-480 menu, in high-resolution menu pixels.
pub(crate) fn dialog_window(rows: usize) -> UiRectHighRes {
    // The rows of a question fit the menu height; more rows clamp to it.
    let rows = i16::try_from(rows).unwrap_or(10).min(10);
    let height = DIALOG_HEAD + DIALOG_ROW * rows + 8;
    UiRectHighRes::new(
        (640 - DIALOG_WIDTH as i16) / 2,
        (480 - height) / 2,
        DIALOG_WIDTH,
        height.unsigned_abs(),
    )
}

/// Describes a page of an option list.
#[derive(Debug, Clone)]
pub struct OptionListPage {
    /// Page name above the rows.
    pub name: String,
    /// Rows in display order.
    pub rows: Vec<OptionListRow>,
}

/// Holds the content and the selection of the open option list.
///
/// The menu inserts it on [`OpenOptionList`] and removes it on Cancel. The
/// owner reads values from it and may change rows; a change draws the screen
/// again. Hosts gate their input on its absence.
#[derive(Resource, Debug, Clone)]
pub struct OptionList {
    /// Id that the opener chooses; [`OptionListEvent`] reports it.
    pub owner: u16,
    /// Text of the title window.
    pub title: String,
    /// Pages; at least one.
    pub pages: Vec<OptionListPage>,
    /// Index of the shown page.
    pub page: usize,
    /// Index of the selected row on the shown page.
    pub row: usize,
    /// Screen or dialog drawing.
    pub layout: OptionListLayout,
    /// What Cancel does.
    pub cancel: OptionListCancel,
}

impl OptionList {
    /// Returns the value of the row with the key, on any page.
    pub fn value(&self, key: &str) -> Option<&OptionListValue> {
        self.pages
            .iter()
            .flat_map(|page| &page.rows)
            .find(|row| row.key == key)
            .map(|row| &row.value)
    }

    /// Returns the selected row.
    fn selected(&self) -> Option<&OptionListRow> {
        self.pages.get(self.page)?.rows.get(self.row)
    }
}

/// Requests the option list screen.
///
/// Plugins write it; the menu opens the screen in the same update, or
/// replaces the open list.
#[derive(Message, Debug, Clone)]
pub struct OpenOptionList(pub OptionList);

/// Requests a list above the open option list.
///
/// Plugins write it; the menu opens the list in the same update. The open
/// list stays on screen below it with its page and selection, and Cancel
/// on the new list returns to it. Without an open list, the new list opens
/// as with [`OpenOptionList`].
#[derive(Message, Debug, Clone)]
pub struct PushOptionList(pub OptionList);

/// Requests that the option list closes without [`OptionListEventKind::Closed`].
///
/// The owner writes it; the menu closes the screen and the lists below it in
/// the same update.
#[derive(Message, Debug, Clone)]
pub struct CloseOptionList;

/// Lists what [`OptionListEvent`] reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionListEventKind {
    /// The value of the row changed; [`OptionList`] holds the new value.
    Changed,
    /// The player pressed OK on an action row.
    Activated,
    /// The player pressed Switch; `key` is the selected row. The list does
    /// not react to it.
    Switched,
    /// The player pressed Menu; `key` is the selected row. The list does not
    /// react to it.
    Menu,
    /// The player closed the list; `key` is empty. A list below it is open again.
    Closed,
    /// The player pressed Cancel on a list that stays open
    /// ([`OptionListCancel::Report`]); `key` is empty.
    Cancelled,
}

/// Reports an input of the option list to its owner.
///
/// The menu writes it in the update of the input; the owner reads it after
/// [`OptionListSystems`].
#[derive(Message, Debug, Clone)]
pub struct OptionListEvent {
    /// [`OptionList::owner`] of the list.
    pub owner: u16,
    /// Key of the row.
    pub key: String,
    /// What happened.
    pub kind: OptionListEventKind,
}

/// Holds the screen entities of the open option list.
#[derive(Resource, Debug, Clone)]
struct OptionListScreen {
    /// Screen root that owns the windows and the content.
    screen: UiScreenHandle,
    /// Root of the help text, rows and hand; replaced on every redraw.
    content: Option<Entity>,
    /// Render layers of the windows.
    layers: RenderLayers,
    /// Index of the first visible row of the page.
    top: usize,
    /// Whether the content must be drawn again although [`OptionList`] did not change.
    dirty: bool,
    /// Whether the screen opened in this update; the press that opened it
    /// must not act on the list.
    fresh: bool,
    /// Window depth band of the header and list windows; the title window
    /// and the content use the band above. Each list of the stack takes two
    /// bands, so it covers the lists below it.
    depth: u8,
}

/// Holds the lists below the open option list, the lowest first.
#[derive(Resource, Debug, Default)]
struct OptionListStack(Vec<(OptionList, OptionListScreen)>);

/// Orders the option list after the menu input sample and the hosts' input.
///
/// A Cancel that closes the list cannot reach its host in the same update,
/// because the host ran before and skipped its input. The set runs before
/// [`ui_update_mutable_text`], so text that a redraw spawns gets its glyphs
/// in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct OptionListSystems;

/// Registers the option list systems and messages.
pub(super) fn register(app: &mut App) {
    app.add_message::<OpenOptionList>()
        .add_message::<PushOptionList>()
        .add_message::<CloseOptionList>()
        .init_resource::<OptionListStack>()
        .add_message::<OptionListEvent>()
        .configure_sets(
            Update,
            OptionListSystems
                .after(crate::input::sample)
                .after(crate::party::PartyMenuSystems::Update)
                .after(TextEntrySystems)
                .before(ui_update_mutable_text),
        )
        .add_systems(
            Update,
            (
                close.run_if(on_message::<CloseOptionList>),
                // The UI resources exist only after startup, so the screen
                // systems run only while a list is requested or open.
                open.run_if(
                    |replacements: MessageReader<OpenOptionList>,
                     pushes: MessageReader<PushOptionList>| {
                        !replacements.is_empty() || !pushes.is_empty()
                    },
                ),
                input::input.run_if(resource_exists::<OptionList>),
                render::render.run_if(resource_exists::<OptionListScreen>),
            )
                .chain()
                .in_set(OptionListSystems),
        );
}

/// Closes the screen and the lists below it on [`CloseOptionList`].
fn close(
    mut commands: Commands,
    mut requests: MessageReader<CloseOptionList>,
    screen: Option<Res<OptionListScreen>>,
    mut stack: ResMut<OptionListStack>,
) {
    if requests.read().count() == 0 {
        return;
    }
    if let Some(screen) = screen {
        commands.entity(screen.screen.root).despawn();
    }
    for (_, below) in stack.0.drain(..) {
        commands.entity(below.screen.root).despawn();
    }
    commands.remove_resource::<OptionList>();
    commands.remove_resource::<OptionListScreen>();
}

/// Opens the screen for the latest [`OpenOptionList`] of the update, or
/// else for the latest [`PushOptionList`] above the open list.
#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    mut ui: LifestreamUi,
    mut replacements: MessageReader<OpenOptionList>,
    mut pushes: MessageReader<PushOptionList>,
    memory: Res<GameMemory>,
    open_list: Option<Res<OptionList>>,
    screen: Option<Res<OptionListScreen>>,
    mut stack: ResMut<OptionListStack>,
    options: Option<Res<OptionsMenu>>,
) {
    // The windows of an open Options screen take the lowest two bands.
    let base = if options.is_some() { 2 } else { 0 };
    let pushed = pushes.read().last().map(|PushOptionList(list)| list);
    let depth = match replacements.read().last() {
        Some(OpenOptionList(list)) => {
            if let Some(screen) = &screen {
                commands.entity(screen.screen.root).despawn();
            }
            for (_, below) in stack.0.drain(..) {
                commands.entity(below.screen.root).despawn();
            }
            Some((list, base))
        }
        None => pushed.map(|list| match (open_list, screen) {
            (Some(open_list), Some(screen)) => {
                let depth = screen.depth + 2;
                stack.0.push((open_list.clone(), screen.clone()));
                (list, depth)
            }
            _ => (list, base),
        }),
    };
    let Some((list, depth)) = depth else {
        return;
    };
    let colors = memory.memory.window_corner_colors();
    let root = ui.spawn_screen(&mut commands, ());
    if list.layout == OptionListLayout::Dialog {
        let shown = list.pages.first().map_or(0, |page| page.shown_rows().len());
        let window = ui.spawn_screen_window_with_colors(
            &mut commands,
            &root,
            UiWindowId::Options { depth },
            dialog_window(shown),
            WindowMode::Normal,
            colors,
            (),
        );
        commands.insert_resource(OptionListScreen {
            screen: root,
            content: None,
            layers: window.surface.render_layers().clone(),
            top: 0,
            dirty: true,
            fresh: true,
            depth,
        });
        commands.insert_resource(list.clone());
        return;
    }
    for rect in [HEADER_WINDOW, LIST_WINDOW] {
        ui.spawn_screen_window_with_colors(
            &mut commands,
            &root,
            UiWindowId::Options { depth },
            rect,
            WindowMode::Normal,
            colors,
            (),
        );
    }
    let title = ui.spawn_screen_window_with_colors(
        &mut commands,
        &root,
        UiWindowId::Options { depth: depth + 1 },
        TITLE_WINDOW,
        WindowMode::Normal,
        colors,
        (),
    );
    ui.label(
        &mut commands,
        &title.surface,
        &list.title,
        FontColor::White,
        UiPointHighRes::new(16, 13),
        5.0,
        1.0,
    );
    commands.insert_resource(OptionListScreen {
        screen: root,
        content: None,
        layers: title.surface.render_layers().clone(),
        top: 0,
        dirty: true,
        fresh: true,
        depth,
    });
    commands.insert_resource(list.clone());
}
