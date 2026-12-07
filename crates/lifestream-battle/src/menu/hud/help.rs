//! Presents battle context help from focused commands, entries and recipients.
//!
//! Saved configuration owns visibility. Fixed selection supplies focus; rendering
//! resolves catalog descriptions or actor names and centers encoded text before
//! glyph publication. The scene screen owns the window and its text descendants.

use crate::{
    combatant::{enemy::EnemyMember, party::PartyMember, ActorIdentity},
    menu::{catalog::SelectedAction, state::MenuState},
    presentation,
    turn::clock::TimerHolds,
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::{
    resources::GuiResources,
    text::{layout::layout_plain_text, mutable::UiTextRun},
};

use bevy::prelude::*;
use lifestream_formats::{MagicId, MateriaAbility};
use lifestream_state::BattleHelp;

/// Marks the scene-owned help window whose visibility follows saved configuration.
#[derive(Component)]
pub(crate) struct HelpWindow;

/// Marks encoded help text refreshed from menu focus before glyph publication.
#[derive(Component)]
pub(crate) struct HelpLabel;

/// Refreshes help in [`Update`] before mutable text and transform publication.
///
/// Commands and list entries display kernel descriptions. Recipient selection
/// displays the selected actor's name; the battle lock
/// ([`TimerHolds::battle_locked`]) empties it. Empty or absent focus displays
/// empty text.
pub(crate) fn present(
    roots: Query<(&MenuState, &TimerHolds)>,
    game: Option<Res<GameMemory>>,
    catalog: Option<Res<ItemCatalog>>,
    gui: Res<GuiResources>,
    actors: Query<(&ActorIdentity, Option<&PartyMember>, Option<&EnemyMember>)>,
    mut windows: Query<&mut Visibility, With<HelpWindow>>,
    mut labels: Query<(&mut UiTextRun, &mut Transform), With<HelpLabel>>,
) {
    let visible = game.is_some_and(|game| {
        matches!(
            game.memory.config().settings.battle_help(),
            BattleHelp::Visible
        )
    });
    for mut visibility in &mut windows {
        visibility.set_if_neq(presentation::shown(visible));
    }
    let text = roots
        .single()
        .ok()
        .and_then(|(state, holds)| match state {
            MenuState::Commands { choice, .. } => {
                let command = choice.id();
                catalog
                    .as_ref()?
                    .command(command)
                    .map(|definition| definition.description.as_slice())
            }
            MenuState::List { action, .. } => match action {
                SelectedAction::Magic { ability } => catalog
                    .as_ref()?
                    .materia_ability(&MateriaAbility::Magic(*ability))
                    .map(|definition| definition.description.as_slice()),
                SelectedAction::Limit { attack } => catalog.as_ref()?.limit_description(*attack),
                // Enemy Skill descriptions follow the spells at magic index 0x48.
                SelectedAction::EnemySkill { skill } => MagicId::new(0x48 + skill).and_then(|id| {
                    catalog
                        .as_ref()?
                        .materia_ability(&MateriaAbility::Magic(id))
                        .map(|definition| definition.description.as_slice())
                }),
                SelectedAction::Summon { summon } => catalog
                    .as_ref()?
                    .materia_ability(&MateriaAbility::Summon(*summon))
                    .map(|definition| definition.description.as_slice()),
                SelectedAction::Item { item, .. } | SelectedAction::Throw { item } => catalog
                    .as_ref()?
                    .item(item)
                    .map(|definition| definition.description.as_slice()),
                SelectedAction::Attack
                | SelectedAction::Steal
                | SelectedAction::Sense
                | SelectedAction::Morph
                | SelectedAction::Deathblow
                | SelectedAction::Manipulate
                | SelectedAction::Slash(_)
                | SelectedAction::Coin { .. }
                | SelectedAction::Control { .. }
                | SelectedAction::Mug
                | SelectedAction::Mime
                | SelectedAction::Empty { .. } => None,
            },
            MenuState::Targets { .. } if holds.battle_locked() => None,
            MenuState::Targets { target, .. } => {
                let (_, party, enemy) = actors
                    .iter()
                    .find(|(identity, ..)| identity.id == *target)?;
                party
                    .map(|member| member.initial.name.as_slice())
                    .or_else(|| enemy.map(|member| member.name.as_slice()))
            }
            _ => None,
        })
        .map_or_else(Vec::new, |text| text.to_vec());
    for (mut run, mut transform) in &mut labels {
        if run.text.text != text {
            run.text.text = text.clone();
            let width =
                layout_plain_text(&text, &gui, &run.style.color, run.style.kerning, &run.art)
                    .iter()
                    .map(|glyph| glyph.x + glyph.width)
                    .fold(0.0_f32, f32::max);
            // The window-local origin is its center; measured glyph width is in logical UI pixels.
            transform.translation.x = -width / 2.0;
        }
    }
}
