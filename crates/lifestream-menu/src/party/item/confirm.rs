//! Item confirmations coordinate selection and game-owned transactions.

use super::state::{ArrangeChoice, ItemFocus, ItemMenuState};
use crate::party::outcome::{ActionOutcome, MenuChange};
use crate::widgets::ScrollList;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::{CharacterId, ItemInventorySlot};
use lifestream_media::audio::SoundEffect;
use lifestream_state::rules::{
    inventory,
    menu_use::{
        self, MenuUseFailure, MenuUseOutcome, MenuUseSource, MenuUseTarget, MenuUseTargets,
    },
};
use lifestream_state::{FF7Memory, ItemSlotIndex};

/// Applies a confirmation and reports committed data changes or a host request.
pub(super) fn confirm(
    state: &mut ItemMenuState,
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
) -> ActionOutcome {
    let mut change = MenuChange::Presentation;
    match state.focus.clone() {
        ItemFocus::Tabs => {
            state.focus = match state.tab {
                1 => {
                    state.arrange = ArrangeChoice::Customize;
                    ItemFocus::Arrange
                }
                2 => {
                    state.keys = ScrollList::default();
                    ItemFocus::Keys
                }
                _ => ItemFocus::Inventory,
            };
        }
        ItemFocus::Arrange => {
            if state.arrange == ArrangeChoice::Customize {
                state.customize = ScrollList::default();
                state.swap_source = None;
                state.focus = ItemFocus::Customize;
            } else {
                if let ArrangeChoice::Sort(mode) = &state.arrange {
                    inventory::arrange(memory, catalog, mode);
                    change = MenuChange::Inventory;
                }
                state.focus = ItemFocus::Tabs;
            }
        }
        ItemFocus::Customize => {
            if let Some(source) = state.swap_source.take() {
                if let (Some(source), Some(destination)) = (
                    ItemSlotIndex::new(source),
                    ItemSlotIndex::new(state.customize.selected),
                ) {
                    memory.swap_items(&source, &destination);
                    change = MenuChange::Inventory;
                }
            } else {
                state.swap_source = Some(state.customize.selected);
            }
        }
        ItemFocus::Keys => {
            return ActionOutcome::Refresh {
                change,
                sound: SoundEffect::Cursor,
            }
        }
        ItemFocus::Inventory => {
            let Some(source) = state.selected_source(memory) else {
                return ActionOutcome::Refresh {
                    change: MenuChange::Presentation,
                    sound: SoundEffect::Error,
                };
            };
            let Ok(policy) = menu_use::availability(memory, catalog, &source) else {
                return ActionOutcome::Refresh {
                    change: MenuChange::Presentation,
                    sound: SoundEffect::Error,
                };
            };
            if policy == MenuUseTargets::None {
                return match menu_use::execute(memory, catalog, &source, &MenuUseTarget::None) {
                    Ok(MenuUseOutcome::CloseMenus) => ActionOutcome::ResumeField {
                        sound: SoundEffect::Id(0x107),
                    },
                    _ => ActionOutcome::Refresh {
                        change: MenuChange::Presentation,
                        sound: SoundEffect::Error,
                    },
                };
            }
            state.focus = ItemFocus::Targets {
                source,
                all: policy == MenuUseTargets::Party,
            };
        }
        ItemFocus::Targets { source, all } => {
            let target = if all {
                MenuUseTarget::ActiveParty
            } else {
                MenuUseTarget::Character(
                    memory
                        .party_members()
                        .get(state.target)
                        .cloned()
                        .unwrap_or(CharacterId::None),
                )
            };
            let result = menu_use::execute(memory, catalog, &source, &target);
            let sound = match result {
                Ok(MenuUseOutcome::LimitLearned(id)) => {
                    let row = usize::from(id.to_raw());
                    state.message = Some(((if row > 6 { row - 1 } else { row }) * 3, 0.0));
                    SoundEffect::Id(0x180)
                }
                Ok(_) => SoundEffect::Id(0x107),
                Err(
                    MenuUseFailure::WrongLimitCharacter(ref id)
                    | MenuUseFailure::LimitNotReady(ref id),
                ) => {
                    let row = usize::from(id.to_raw());
                    let offset = if matches!(result, Err(MenuUseFailure::LimitNotReady(_))) {
                        1
                    } else {
                        2
                    };
                    state.message = Some((
                        if row == 6 {
                            24
                        } else {
                            (if row > 6 { row - 1 } else { row }) * 3 + offset
                        },
                        0.0,
                    ));
                    return ActionOutcome::Refresh {
                        change: MenuChange::Presentation,
                        sound: SoundEffect::Error,
                    };
                }
                Err(_) => {
                    return ActionOutcome::Refresh {
                        change: MenuChange::Presentation,
                        sound: SoundEffect::Error,
                    }
                }
            };
            if let MenuUseSource::Item { slot, expected } = &source {
                if !matches!(memory.item_inventory_slot(slot), ItemInventorySlot::Occupied(stack) if stack.item_id == *expected && stack.quantity > 0)
                {
                    state.focus = ItemFocus::Inventory;
                }
            }
            return ActionOutcome::Refresh {
                change: MenuChange::Characters,
                sound,
            };
        }
    }
    ActionOutcome::Refresh {
        change,
        sound: SoundEffect::Cursor,
    }
}
