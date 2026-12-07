//! Shop window geometry uses high-resolution executable coordinates.
//!
//! The UI boundary converts the `640x480` coordinates to the `320x240` menu
//! camera. Odd high-resolution offsets retain half-pixel placement.

use crate::widgets::{BottomRow, ListShape, TopRow};
use lifestream_ui::{LifestreamUi, UiRectHighRes};

/// Number of commands on the Root selector.
pub(super) const ROOT_COMMAND_COUNT: usize = 3;
/// Number of categories on the Sell selector.
pub(super) const SELL_CATEGORY_COUNT: usize = 2;
/// Number of visible offers on the Buy page.
pub(super) const BUY_VISIBLE_ROWS: usize = 5;
/// Number of item inventory entries available to the shop.
pub(super) const ITEM_INVENTORY_CAPACITY: usize = 320;
/// Number of columns on the Item Sell page.
pub(super) const ITEM_SELL_COLUMNS: usize = 2;
/// Number of visible rows on the Item Sell page.
pub(super) const ITEM_SELL_VISIBLE_ROWS: usize = 10;
/// Number of entries moved by Item Sell page navigation.
pub(super) const ITEM_SELL_PAGE_SIZE: usize = ITEM_SELL_COLUMNS * ITEM_SELL_VISIBLE_ROWS;
/// Number of rows in the item inventory.
pub(super) const ITEM_INVENTORY_ROWS: usize = ITEM_INVENTORY_CAPACITY / ITEM_SELL_COLUMNS;
/// Number of materia inventory entries available to the shop.
pub(super) const MATERIA_INVENTORY_CAPACITY: usize = 200;
/// Number of visible rows on the Materia Sell page.
pub(super) const MATERIA_SELL_VISIBLE_ROWS: usize = 10;
/// Offset from a Root command label to its hand in high-resolution menu pixels.
pub(super) const ROOT_HAND_OFFSET: i16 = -49;
/// Offset from a sale-category label to its hand in high-resolution menu pixels.
pub(super) const SELL_HAND_OFFSET: i16 = -42;
/// First Root command label X coordinate in high-resolution menu pixels.
pub(super) const ROOT_COMMAND_FIRST_X: i16 = 17;
/// Horizontal Root command column step in high-resolution menu pixels.
pub(super) const ROOT_COMMAND_STEP_X: i16 = 50;
/// First sell-category label X coordinate in high-resolution menu pixels.
pub(super) const SELL_CATEGORY_FIRST_X: i16 = 20;
/// Horizontal sell-category column step in high-resolution menu pixels.
pub(super) const SELL_CATEGORY_STEP_X: i16 = 67;

/// Minimum space between two selector labels in high-resolution menu pixels.
const SELECTOR_LABEL_GAP: i16 = 14;
/// Space after the last selector label in a window that grows, in high-resolution menu pixels.
const SELECTOR_END_MARGIN: i16 = 17;

/// Returns normal-item buy quantity popup geometry for visible offer row `0..=4`.
pub(super) fn buy_quantity(selected_visible_row: usize) -> UiRectHighRes {
    let last_row = BUY_VISIBLE_ROWS.saturating_sub(1);
    let row = i16::try_from(selected_visible_row.min(last_row)).unwrap_or(0);
    UiRectHighRes {
        x: 238,
        y: 107 + row * 34,
        width: 218,
        height: 84,
    }
}
/// Returns weapon or armor buy-detail geometry for visible offer row `0..=4`.
pub(super) fn buy_equipment(selected_visible_row: usize) -> UiRectHighRes {
    let last_row = BUY_VISIBLE_ROWS.saturating_sub(1);
    let row = i16::try_from(selected_visible_row.min(last_row)).unwrap_or(0);
    UiRectHighRes {
        x: 56,
        y: 185 + row * 34,
        width: 400,
        height: 103,
    }
}
/// Returns the sliding item-sale quantity panel geometry.
pub(super) fn sell_quantity(selected_left_column: bool) -> UiRectHighRes {
    let x = if selected_left_column { 320 } else { 0 };
    UiRectHighRes {
        x,
        y: 96,
        width: 300,
        height: 384,
    }
}

/// Selector window and label columns in high-resolution menu pixels.
pub(super) struct Selector {
    /// Window rectangle, centered on the English window.
    pub(super) rect: UiRectHighRes,
    /// Label X per column, local to the window.
    pub(super) columns: Vec<i16>,
}

/// Fits a horizontal selector to its labels.
///
/// English keeps its fixed columns. A wider label pushes the next column to
/// the right, and the window grows around its center.
fn selector(
    ui: &LifestreamUi,
    labels: &[&str],
    first_x: i16,
    step_x: i16,
    rect: UiRectHighRes,
) -> Selector {
    let mut columns = Vec::with_capacity(labels.len());
    let mut next = first_x;
    let mut end = 0;
    for (column, label) in labels.iter().enumerate() {
        let fixed = first_x + i16::try_from(column).unwrap_or(0) * step_x;
        let x = fixed.max(next);
        let width = ui.label_native_width(label) as i16;
        columns.push(x);
        next = x + width + SELECTOR_LABEL_GAP;
        end = x + width + SELECTOR_END_MARGIN;
    }
    // The English window ends closer to its label than a grown window does.
    let fits = end - SELECTOR_END_MARGIN + 5 <= i16::try_from(rect.width).unwrap_or(i16::MAX);
    let width = if fits {
        rect.width
    } else {
        u16::try_from(end).unwrap_or(rect.width)
    };
    let center = rect.x + i16::try_from(rect.width / 2).unwrap_or(0);
    Selector {
        rect: UiRectHighRes {
            x: center - i16::try_from(width / 2).unwrap_or(0),
            y: rect.y,
            width,
            height: rect.height,
        },
        columns,
    }
}

/// Returns the Root selector for its command labels.
pub(super) fn root_selector(ui: &LifestreamUi, labels: &[&str]) -> Selector {
    selector(
        ui,
        labels,
        ROOT_COMMAND_FIRST_X,
        ROOT_COMMAND_STEP_X,
        UiRectHighRes {
            x: 237,
            y: 51,
            width: 160,
            height: 51,
        },
    )
}

/// Returns the sale-category selector for its category labels.
pub(super) fn sell_selector(ui: &LifestreamUi, labels: &[&str]) -> Selector {
    selector(
        ui,
        labels,
        SELL_CATEGORY_FIRST_X,
        SELL_CATEGORY_STEP_X,
        UiRectHighRes {
            x: 227,
            y: 105,
            width: 182,
            height: 51,
        },
    )
}

/// Returns the Buy offer list: one column, page buttons skip a window of offers.
pub(super) fn buy_list(offers: usize) -> ListShape {
    ListShape {
        count: offers,
        columns: 1,
        visible_rows: BUY_VISIBLE_ROWS,
        page: Some(BUY_VISIBLE_ROWS),
        horizontal: false,
        horizontal_first: false,
        top: TopRow::Clamp,
        bottom: BottomRow::LastCell,
    }
}

/// Describes the normal-item Sell grid: Left and Right win over Up and Down.
pub(super) const ITEM_SELL_LIST: ListShape = ListShape {
    count: ITEM_INVENTORY_CAPACITY,
    columns: ITEM_SELL_COLUMNS,
    visible_rows: ITEM_SELL_VISIBLE_ROWS,
    page: Some(ITEM_SELL_PAGE_SIZE),
    horizontal: true,
    horizontal_first: true,
    top: TopRow::Clamp,
    bottom: BottomRow::LastCell,
};

/// Describes the materia Sell list.
pub(super) const MATERIA_SELL_LIST: ListShape = ListShape {
    count: MATERIA_INVENTORY_CAPACITY,
    columns: 1,
    visible_rows: MATERIA_SELL_VISIBLE_ROWS,
    page: Some(MATERIA_SELL_VISIBLE_ROWS),
    horizontal: false,
    horizontal_first: false,
    top: TopRow::Clamp,
    bottom: BottomRow::LastCell,
};

/// Equipment materia slot strip backing, relative to its window, in high-resolution menu pixels.
pub(crate) const EQUIPMENT_MATERIA_SLOT_BACKING_RECT: UiRectHighRes =
    UiRectHighRes::new(150, 19, 213, 24);
