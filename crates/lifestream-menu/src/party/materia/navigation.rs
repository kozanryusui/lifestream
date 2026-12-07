//! Materia stock selector navigation lives here.

use crate::widgets::{BottomRow, ListShape, ScrollList, TopRow};
use lifestream_app::player_input::PlayerInput;
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;
use lifestream_formats::PARTY_MATERIA_SLOT_COUNT;

/// Describes the 200-position stock list: one column, ten rows, ten-position pages.
const STOCK_LIST: ListShape = ListShape {
    count: PARTY_MATERIA_SLOT_COUNT,
    columns: 1,
    visible_rows: 10,
    page: Some(10),
    horizontal: false,
    horizontal_first: false,
    top: TopRow::Clamp,
    bottom: BottomRow::LastCell,
};

/// Moves a 200-position stock selector and maintains its ten-row viewport.
pub(super) fn navigate_stock(
    input: &PlayerInput,
    selected: &mut usize,
    first_visible: &mut usize,
    sounds: &mut MessageWriter<PlaySound>,
) -> bool {
    let mut list = ScrollList {
        selected: *selected,
        first: *first_visible,
    };
    if list.navigate(input, &STOCK_LIST).is_none() {
        return false;
    }
    *selected = list.selected;
    *first_visible = list.first;
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    true
}
