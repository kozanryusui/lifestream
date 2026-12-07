//! Shop window and content rendering lives here.
//!
//! Rendering retains the active screen and replaces selection-dependent
//! content groups after input. Session data comes from [`ActiveShop`],
//! [`ItemCatalog`], and [`FF7Memory`]; every window belongs to the active shop
//! screen root and uses high-resolution-derived logical geometry.

mod buy;
mod buy_content;
mod comparison;
mod entities;
mod equipment;
mod item_content;
mod item_sell;
mod materia_content;
mod materia_detail;
mod materia_sell;
mod offer;
mod page_common;
mod screen;
mod update;
mod update_buy;
mod update_item_sell;
mod update_materia_sell;
mod widgets;

pub(crate) use comparison::ShopPortraitHighlight;
pub(crate) use screen::{remove_shop_screen, spawn_shop_screen, spawn_shop_ui, ShopUiEntities};
pub(crate) use update::{update_shop_ui, ShopUpdateData};

use buy::*;
use buy_content::*;
use comparison::*;
use entities::*;
use equipment::*;
use item_content::*;
use item_sell::*;
use materia_content::*;
use materia_detail::*;
use materia_sell::*;
use offer::*;
use page_common::*;
use screen::*;
use update_buy::*;
use update_item_sell::*;
use update_materia_sell::*;
use widgets::*;

use super::{
    data::{ActiveShop, CheckOffer, ShopDefinition, ShopOffer},
    layout,
    state::{ShopScreen, ShopState},
};
use lifestream_app::resource::{ItemCatalog, ItemDefinition, MateriaDefinition};
use lifestream_localization::game::ShopLabels;
use lifestream_ui::{
    animation::UiVisibilityBlink,
    handles::UiScreenHandle,
    resources::{FontColor, NumberColor, UiPortraitSize},
    text::{mutable::UiTextRun, TextKerning, UiTextStyle},
    window::{UiWindowId, UiWindowSurface},
    LifestreamUi, NumberFormat, UiDeltaHighRes, UiPointHighRes, UiRectHighRes, UiSizeHighRes,
    WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Character, Field as FieldText, Text},
    ItemInventorySlot,
};
use lifestream_state::{EquipmentCategory, FF7Memory, MateriaInstance};
use log::warn;

/// Z depth for text and icons inside shop windows.
const CONTENT_Z: f32 = 1.0;
/// Z depth that keeps shop hand cursors above adjacent window depth bands.
const CURSOR_Z: f32 = 15.0;
/// Display width of a shop comparison portrait in high-resolution UI pixels.
const SHOP_PORTRAIT_WIDTH: u16 = 40;
/// Display height of a shop comparison portrait in high-resolution UI pixels.
const SHOP_PORTRAIT_HEIGHT: u16 = 51;
