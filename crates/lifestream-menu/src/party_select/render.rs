//! Party-selection windows and content ownership live here.
//!
//! Hosts own the screen lifetime. Content refreshes after input; portraits use
//! a separate root so ordinary PHS return transitions can suppress them.

use super::{
    cursor, inspection,
    state::{PartySelectState, SelectionRegion},
};
use crate::art::MenuContext;
use crate::party::layers::PartyLayer;
use crate::widgets::character_summary;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    draw::UiDrawTarget,
    resources::{FontColor, UiPortraitSize},
    LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::FF7Memory;

use super::windows::PartySelectUi;

/// Replaces dynamic content from authoritative records and retained reserve ordering.
pub(crate) fn refresh(
    ctx: &mut MenuContext,
    mounted: &mut PartySelectUi,
    state: &PartySelectState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    for root in [mounted.content.take(), mounted.portraits.take()]
        .into_iter()
        .flatten()
    {
        ctx.commands.entity(root).despawn();
    }
    let content = ctx
        .commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    let portraits = ctx
        .commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    ctx.commands
        .entity(mounted.screen.root)
        .add_children(&[content, portraits]);
    mounted.content = Some(content);
    mounted.portraits = Some(portraits);
    let layer = mounted.command.surface.render_layers();
    let canvas = UiCanvas::new_child(layer.clone(), 240.0, content);
    let portrait_canvas = UiCanvas::new_child(layer.clone(), 240.0, portraits);
    let z = PartyLayer::Foreground.z();
    ctx.ui.label(
        ctx.commands,
        &canvas,
        state.help(&ctx.ui.text),
        FontColor::White,
        UiPointHighRes::new(if state.mode.is_some() { 26 } else { 27 }, 13),
        z,
        1.0,
    );
    for (index, id) in memory.selection_party().iter().enumerate() {
        let Ok(record) = CharacterState::read(memory, catalog, id) else {
            continue;
        };
        ctx.ui.portrait(
            ctx.commands,
            &portrait_canvas,
            &record.character_id,
            &UiPortraitSize::Summary,
            UiPointHighRes::new(32, 68.0 + 137.0 * index as f32),
            z,
        );
        character_summary(
            ctx,
            &canvas,
            &record,
            UiPointHighRes::new(134, 77.0 + 137.0 * index as f32),
            z,
        );
    }
    if state.region == SelectionRegion::Reserve {
        if let Some(id) = state
            .roster
            .reserves
            .get(state.reserve_index)
            .and_then(Option::as_ref)
        {
            if let Ok(record) = CharacterState::read(memory, catalog, id) {
                ctx.ui.portrait(
                    ctx.commands,
                    &portrait_canvas,
                    &record.character_id,
                    &UiPortraitSize::Summary,
                    UiPointHighRes::new(345, 60),
                    z,
                );
                character_summary(ctx, &canvas, &record, UiPointHighRes::new(438, 68), z);
            }
        }
    }
    if let Some(id) = &state.inspection {
        inspection::draw(ctx, &canvas, id, memory, catalog, z);
    } else {
        for (index, id) in state.roster.reserves.iter().enumerate() {
            let Some(id) = id
                .as_ref()
                .and_then(|id| memory.character_record(id))
                .map(|record| &record.character_id)
            else {
                continue;
            };
            if matches!(id, CharacterId::None | CharacterId::Blocked) {
                continue;
            }
            ctx.ui.portrait(
                ctx.commands,
                &portrait_canvas,
                id,
                &UiPortraitSize::Reserve,
                UiPointHighRes::new(
                    352.0 + 77.0 * (index % 3) as f32,
                    176.0 + 99.0 * (index / 3) as f32,
                ),
                z,
            );
        }
    }
    cursor::draw(ctx.commands, ctx.ui, &canvas, state, z + 0.1);
}

impl PartySelectUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, _ui: &mut LifestreamUi) {
        commands.entity(self.screen.root).despawn();
    }
}
