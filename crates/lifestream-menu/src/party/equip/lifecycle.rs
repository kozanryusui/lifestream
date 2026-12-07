//! Equip animation completion handling lives here.
//!
//! Candidate row motion commits its stable scroll origin only after the UI
//! translation reaches its elapsed-time endpoint. Content rebuilding then
//! replaces the entering-row root with an unanimated eight-row root.

use super::{
    render::{refresh, EquipViewChange},
    state::{CandidateRowAnimation, EquipMenuFocus},
};
use crate::art::{MenuArt, MenuContext};
use crate::party::context::PartyMenuContext;
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    animation::{UiAnimationCompleted, UiAnimationToken},
    LifestreamUi,
};

use bevy::prelude::*;

/// Completion token for the moving candidate-name root.
pub(super) const ROW_SLIDE_TOKEN: UiAnimationToken = UiAnimationToken(0x620);

/// Commits a candidate row slide after its UI translation completes.
pub(super) fn equip_handle_animation_completion(
    art: Res<MenuArt>,
    mut commands: Commands,
    mut completions: MessageReader<UiAnimationCompleted>,
    mut menu: PartyMenuContext,
    memory: Res<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
) {
    let Some(equip) = menu.equip() else {
        for _completion in completions.read() {}
        return;
    };
    let completed = completions.read().any(|completion| {
        completion.entity == equip.ui.candidate_rows.content_root
            && completion.token == ROW_SLIDE_TOKEN
    });
    if !completed {
        return;
    }
    let EquipMenuFocus::Candidates(candidates) = &mut equip.state.focus else {
        return;
    };
    if candidates.row_animation == Some(CandidateRowAnimation::Forward) {
        candidates.first_visible = candidates.first_visible.saturating_add(1);
    }
    candidates.row_animation = None;
    refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        equip.ui,
        equip.state,
        &memory.memory,
        &catalog,
        EquipViewChange::CandidateRows,
    );
}
