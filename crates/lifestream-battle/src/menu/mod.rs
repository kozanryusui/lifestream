//! Owns battle command selection and semantic input admission.
//!
//! Selection runs each frame from the per-frame input: it projects live
//! readiness, catalogs and recipients, retains focus on the scene root and emits
//! player intents. Reel and Slots clocks advance on fixed ticks. Command
//! admission in battle frames owns queue and cost changes.

pub(crate) mod cadence;
pub(crate) mod catalog;
pub(crate) mod hud;
mod projection;
pub(crate) mod reels;
pub(crate) mod slots;
pub(crate) mod state;

use self::{
    hud::sample::MenuAge,
    projection::MenuActors,
    state::{
        CommandChoice, CursorMemory, ListScroll, MenuAction, MenuState, StockChange,
        TargetDirection,
    },
};
use crate::{
    action::target::TargetingPolicy,
    actor::{self, placement::FormationArrangement},
    ai::{catalog::SceneActions, runtime::AiFault},
    combatant::ActorId,
    inventory::BattleInventory,
    mode::BattleMode,
    outcome::state::BattleOutcome,
    presentation::{action::PlaybackFault, sound},
    turn::{
        clock::{EntryHold, TimerHolds},
        command::CommandIntents,
        ready::ReadyActors,
    },
    BattlePostUpdate, BattleSystems, BattleUpdate,
};
use lifestream_app::game::{GameClockHold, GameMemory};
use lifestream_app::player_input::{FixedPlayerInput, InputButton, PlayerInput};
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PauseAudio, PlaySound, SoundEffect};

use bevy::prelude::*;
use lifestream_formats::BattleLayout;
use lifestream_state::{BattleHelp, CursorMode, MagicOrder};
use lifestream_types::SoundChannel;
use log::warn;

/// Installs idle selection after scene turn construction in [`Last`].
pub(crate) fn spawn(
    mut commands: Commands,
    roots: Query<Entity, (With<ReadyActors>, Without<MenuState>)>,
) {
    for root in &roots {
        commands.entity(root).insert((
            MenuState::Idle,
            CursorMemory::default(),
            ListScroll::default(),
        ));
    }
}

/// Closes the scene's menu when a battle phase takes over selection.
///
/// Open reels or Slots stop channel 4, which ends their spin loop; the menu
/// system that normally stops it does not run under a phase hold.
pub(crate) fn close(world: &mut World, root: Entity) {
    let Some(mut menu) = world.get_mut::<MenuState>(root) else {
        return;
    };
    let spinning = matches!(*menu, MenuState::Reels { .. } | MenuState::Slots { .. });
    *menu = MenuState::Idle;
    if spinning {
        sound::stop(world, SoundChannel::Channel4);
    }
}

/// Registers the menu HUD presentation and projection systems.
///
/// [`Update`] presentation runs in [`BattleSystems::Present`] before text and
/// gauge meshes rebuild. [`PostUpdate`] projection runs in
/// [`BattleSystems::Post`] after actor points publish their presented poses.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(
        BattleUpdate,
        (
            hud::refresh,
            hud::hide_on_ending,
            hud::lists::present,
            hud::lists::digits,
            hud::gil::scroll,
            hud::side_rows,
            hud::command_widths.after(hud::refresh),
            hud::help::present,
            hud::detail::present,
            hud::countdown::present,
            hud::lists::icons,
            hud::lists::limit_levels,
            hud::hide_moving_hands
                .after(hud::refresh)
                .after(hud::lists::present),
            hud::reels::present,
            (hud::square::present, hud::party_switch::present),
            hud::label::spawn,
            hud::status_marker::spawn,
            (
                hud::panel::present,
                hud::panel::hide_removed,
                hud::panel::present_timer_caption,
            ),
            hud::bars::present,
        )
            .in_set(BattleSystems::Present),
    )
    .add_systems(
        BattlePostUpdate,
        (
            hud::project,
            hud::label::project,
            hud::status_marker::project,
            hud::latch_positions,
        )
            .after(actor::publish_presented)
            .in_set(BattleSystems::Post),
    );
}

/// Toggles explicit pause from the per-frame input in [`MenuInputSystems`].
///
/// [`BattleOutcome::Ready`] reserves Start for result navigation, and the battle
/// opening ([`EntryHold`]) ignores it. Pausing also pauses all music and sound until
/// the pause ends.
pub(crate) fn pause(
    input: Res<PlayerInput>,
    mut audio: MessageWriter<PauseAudio>,
    mut roots: Query<
        (&mut TimerHolds, Option<&BattleOutcome>),
        (With<MenuState>, Without<EntryHold>),
    >,
) {
    if input.was_pressed(InputButton::Start) {
        for (mut holds, outcome) in &mut roots {
            if !matches!(outcome, Some(BattleOutcome::Ready { .. })) {
                holds.paused = !holds.paused;
                audio.write(PauseAudio {
                    paused: holds.paused,
                });
            }
        }
    }
}

/// Publishes the explicit pause to [`GameClockHold`] each frame after the menu input.
///
/// Runs without battle conditions, so the hold clears when no battle exists.
pub(crate) fn publish_clock_hold(
    roots: Query<&TimerHolds, With<MenuState>>,
    hold: Option<ResMut<GameClockHold>>,
) {
    // The battle inspector runs without the game clock.
    let Some(mut hold) = hold else {
        return;
    };
    let paused = roots.iter().any(|holds| holds.paused);
    if hold.battle_paused != paused {
        hold.battle_paused = paused;
    }
}

/// Publishes submenu holds in [`FixedUpdate`] after selection and before command admission.
///
/// List, recipient, reel and Slots focus hold Wait-mode timers from the next
/// tick. Command and Gil Toss focus permit timer progress. Explicit pause and battle-phase holds retain
/// their owners; ongoing action playback continues during a submenu hold.
pub(crate) fn refresh_holds(mut roots: Query<(&MenuState, &mut TimerHolds)>) {
    for (state, mut holds) in &mut roots {
        holds.selection = matches!(
            state,
            MenuState::List { .. }
                | MenuState::Targets { .. }
                | MenuState::Reels { .. }
                | MenuState::Slots { .. }
        );
    }
}

/// Orders battle menu and result navigation in [`Update`] before menu presentation.
///
/// Navigation reads the per-frame input, so a press takes effect in the frame
/// that samples it. Battle frames consume queued intents later.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MenuInputSystems;

/// Collects semantic menu requests from the per-frame input in [`Update`].
///
/// [`step`] consumes the output in the same frame.
pub(crate) fn advance(input: Res<PlayerInput>, states: Query<&MenuState>) -> Vec<MenuAction> {
    actions(
        |button| input.was_pressed(button),
        |button| input.was_pulsed(button),
        input.is_held(InputButton::Switch),
        states.iter().next(),
    )
}

/// Collects semantic menu requests from the fixed-tick input for the inspector.
#[cfg(feature = "dev-tools")]
pub(crate) fn advance_fixed(
    input: Res<lifestream_app::player_input::FixedPlayerInput>,
    states: Query<&MenuState>,
) -> Vec<MenuAction> {
    actions(
        |button| input.was_pressed(button),
        |button| input.was_pulsed(button),
        input.is_held(InputButton::Switch),
        states.iter().next(),
    )
}

/// Maps button edges and the shared repeat pulse to semantic menu requests in input order.
///
/// `pulsed` reports a held button on the shared repeat pulse, which also fires
/// on every new press, so held buttons act together and repeat while held.
/// Requests follow the original order of one menu update:
///
/// 1. Context help on a press, then target labels on the pulse.
/// 2. The actor switch on a Menu press; it ends the update.
/// 3. Movement: recipient selection reads the four directions together, so two
///    perpendicular directions move diagonally, then the scope toggle on Page
///    Up or Page Down. Windows read one of Up, Down, Left, Right, Page Down and
///    Page Up, in that order.
/// 4. Confirm, else Cancel. A request that follows a move acts on the entry the
///    move selected.
///
/// The Gil Toss window reads Confirm and Cancel before its amount changes,
/// which follow the order Right, Left, Up, Down. Reels and Slots stop only on a
/// new Confirm press; their submission after the last stop repeats. While the
/// Switch button is held, no window accepts input and recipient selection
/// accepts only movement and the scope toggle. `state` is the menu focus.
fn actions(
    pressed: impl Fn(InputButton) -> bool,
    pulsed: impl Fn(InputButton) -> bool,
    switch_held: bool,
    state: Option<&MenuState>,
) -> Vec<MenuAction> {
    let mut actions = Vec::new();
    if pressed(InputButton::Assist) {
        actions.push(MenuAction::Help);
    }
    if pulsed(InputButton::Target) {
        actions.push(MenuAction::TargetLabels);
    }
    // Holding Switch blocks window input; recipient selection still moves.
    let accepts = !switch_held;
    if accepts && pressed(InputButton::Menu) {
        actions.push(MenuAction::Switch);
        return actions;
    }
    let confirm = match state {
        Some(MenuState::Reels { spin, .. }) if !spin.finished() => pressed(InputButton::Ok),
        Some(MenuState::Slots { spin, .. }) if !spin.finished() => pressed(InputButton::Ok),
        _ => pulsed(InputButton::Ok),
    };
    let choice = if !accepts {
        None
    } else if confirm {
        Some(MenuAction::Confirm)
    } else if pulsed(InputButton::Cancel) {
        Some(MenuAction::Cancel)
    } else {
        None
    };
    let movement = match state {
        Some(MenuState::Targets { .. }) => {
            let aim = [
                InputButton::Up,
                InputButton::Down,
                InputButton::Left,
                InputButton::Right,
            ]
            .map(&pulsed);
            if aim.iter().any(|held| *held) {
                let [up, down, left, right] = aim;
                actions.push(MenuAction::Aim(TargetDirection::from_buttons(
                    up, down, left, right,
                )));
            }
            (pulsed(InputButton::PagePrevious) || pulsed(InputButton::PageNext))
                .then_some(MenuAction::ToggleScope)
        }
        _ if !accepts => None,
        // Gil Toss changes the amount only when Confirm and Cancel are idle.
        Some(MenuState::Gil { .. }) if choice.is_some() => None,
        Some(MenuState::Gil { .. }) => [
            (InputButton::Right, MenuAction::Right),
            (InputButton::Left, MenuAction::Left),
            (InputButton::Up, MenuAction::Previous),
            (InputButton::Down, MenuAction::Next),
        ]
        .into_iter()
        .find(|(button, _)| pulsed(*button))
        .map(|(_, action)| action),
        _ => [
            (InputButton::Up, MenuAction::Previous),
            (InputButton::Down, MenuAction::Next),
            (InputButton::Left, MenuAction::Left),
            (InputButton::Right, MenuAction::Right),
            (InputButton::PageNext, MenuAction::PageNext),
            (InputButton::PagePrevious, MenuAction::PagePrevious),
        ]
        .into_iter()
        .find(|(button, _)| pulsed(*button))
        .map(|(_, action)| action),
    };
    actions.extend(movement);
    actions.extend(choice);
    actions
}

/// Advances reel and Slots clocks by two menu updates per fixed tick.
///
/// The counters model 60 Hz menu updates at two per fixed tick. Pause, phase
/// holds, a held Switch button and scene faults stop them. Each tick first
/// records the counters, which the HUD draws between ticks.
pub(crate) fn spin(
    input: Option<Res<FixedPlayerInput>>,
    mut roots: Query<(&TimerHolds, &mut MenuState), (Without<PlaybackFault>, Without<AiFault>)>,
) {
    // The reels advance while their window draws; Switch hides the window and holds
    // the counters and the stop delay.
    let switch = input.is_some_and(|input| input.is_held(InputButton::Switch));
    for (holds, mut state) in &mut roots {
        // Held reels also record their counters, so they draw at rest.
        match &mut *state {
            MenuState::Reels { spin, .. } => spin.mark(),
            MenuState::Slots { spin, .. } => spin.mark(),
            _ => {}
        }
        if switch || holds.paused || holds.phase.any() {
            continue;
        }
        // Two 60 Hz menu updates fall into each 30 Hz fixed tick.
        for _ in 0..2 {
            match &mut *state {
                MenuState::Reels { spin, .. } => spin.advance(),
                MenuState::Slots { spin, .. } => spin.advance(),
                _ => {}
            }
        }
    }
}

/// Projects menu choices, applies requests and queues confirmed intents.
///
/// Runs in [`MenuInputSystems`] each frame with the requests from [`advance`];
/// battle frames admit the queued intents later. Empty input still refreshes focus. Pause, phase holds and scene faults retain
/// selection. Actor and catalog reads remain authoritative throughout this pass.
/// Each pass records the focus in [`CursorMemory`]; with the saved Memory cursor
/// setting, a newly opened command window or list starts at the recorded position.
/// Input sounds and the opening sound of another actor's command window play
/// after the pass. Reel sounds on channel 4 become scene-owned
/// [`SoundRequest`](crate::presentation::sound::SoundRequest)s, so they keep
/// their issue order against effect sounds; menu-channel sounds stay messages.
/// Reels or slots that close because their actor stops being ready stop
/// channel 4, which ends the spin loop.
pub(crate) fn step(
    In(actions): In<Vec<MenuAction>>,
    mut commands: Commands,
    mut sounds: MessageWriter<PlaySound>,
    mut roots: Query<
        (
            Entity,
            &ReadyActors,
            &TimerHolds,
            &TargetingPolicy,
            &mut BattleInventory,
            &mut MenuState,
            &mut CursorMemory,
            &mut ListScroll,
            &mut CommandIntents,
            Option<&BattleMode>,
            Option<&hud::ActorScreenPositions>,
            Option<&FormationArrangement>,
            Option<&MenuAge>,
        ),
        (Without<PlaybackFault>, Without<AiFault>),
    >,
    actors: MenuActors,
    catalog: Option<Res<ItemCatalog>>,
    mut game: Option<ResMut<GameMemory>>,
    scene: Query<&SceneActions>,
) {
    let Ok((
        root,
        ready,
        holds,
        policy,
        mut inventory,
        mut state,
        mut memory,
        mut scroll,
        mut intents,
        mode,
        positions,
        arrangement,
        age,
    )) = roots.single_mut()
    else {
        return;
    };
    if holds.paused || holds.phase.any() {
        return;
    }
    let mut played = Vec::new();
    let mut opened = open_actor(&state);
    // A list scroll or a window beside the command grid ends the menu update:
    // a Confirm or Cancel of the same input does not act.
    let mut settled = false;
    for action in actions
        .iter()
        .map(Some)
        .chain(actions.is_empty().then_some(None))
    {
        if settled && matches!(action, Some(MenuAction::Confirm | MenuAction::Cancel)) {
            continue;
        }
        if matches!(action, Some(MenuAction::Help)) {
            if let Some(game) = game.as_mut() {
                let settings = game.memory.settings_mut();
                let next = match settings.battle_help() {
                    BattleHelp::Hidden => BattleHelp::Visible,
                    BattleHelp::Visible => BattleHelp::Hidden,
                };
                settings.set_battle_help(next);
            }
        }
        if matches!(action, Some(MenuAction::TargetLabels)) {
            if let Some(game) = game.as_mut() {
                game.memory.toggle_battle_target_labels();
            }
        }
        let gil = game.as_ref().map_or(0, |game| game.memory.gil());
        let seconds = game
            .as_ref()
            .map_or(0, |game| game.memory.total_seconds_played());
        let order = game
            .as_ref()
            .map_or(MagicOrder::RestoreAttackIndirect, |game| {
                game.memory.config().settings.magic_order()
            });
        let remember = game
            .as_ref()
            .is_some_and(|game| game.memory.config().settings.cursor_mode() == CursorMode::Memory);
        let project = |state: &MenuState, inventory: &BattleInventory| {
            projection::project(
                state,
                ready,
                policy,
                inventory,
                &actors,
                catalog.as_deref(),
                &order,
                gil,
                seconds,
                scene.single().ok(),
                mode,
                arrangement.map_or(BattleLayout::None, |arrangement| arrangement.layout),
            )
        };
        let mut choices = project(&state, &inventory);
        let pending = matches!(&*state, MenuState::Submitted { actor, .. }
            if intents.queue.iter().any(|intent| intent.actor == *actor));
        let spinning = matches!(&*state, MenuState::Reels { .. } | MenuState::Slots { .. });
        if !state::reconcile(&mut state, &choices, pending) {
            continue;
        }
        // The Memory cursor moves a command window that opens in this pass
        // before the input applies, so an input in the opening frame selects
        // the remembered command.
        let opening = open_actor(&state).filter(|actor| Some(*actor) != opened);
        if opening.is_some() && matches!(&*state, MenuState::List { .. }) {
            scroll.first = 0;
        }
        if remember && opening.is_some() && memory.restore(&mut state, &choices, &mut scroll.first)
        {
            choices = project(&state, &inventory);
        }
        // Taken after the window opens in this pass: with OK held, the
        // command window can open and its Confirm open a list in one pass,
        // and that list must still start at the remembered cell.
        let commands_open = matches!(&*state, MenuState::Commands { .. });
        // Reels or slots that close because their actor can no longer act
        // (death, Stop, Sleep) end the spin loop on channel 4.
        if spinning && !matches!(&*state, MenuState::Reels { .. } | MenuState::Slots { .. }) {
            commands.queue(|world: &mut World| sound::stop(world, SoundChannel::Channel4));
        }
        if let Some(action) = action {
            let mut stock = Vec::new();
            let view = scroll.first;
            let beside = |state: &MenuState| {
                matches!(
                    state,
                    MenuState::Commands {
                        choice: CommandChoice::Change { .. } | CommandChoice::Defend { .. },
                        ..
                    }
                )
            };
            let was_beside = beside(&state);
            intents.queue.extend(state::apply(
                &mut state,
                &choices,
                action,
                holds.battle_locked(),
                age.is_none_or(MenuAge::coin_throws),
                &mut scroll.first,
                positions.map_or(&[], |positions| positions.actors.as_slice()),
                &mut played,
                &mut stock,
            ));
            // A row move that scrolls slides the list in the original, and the
            // list ignores Confirm and Cancel until the slide ends; page moves do not slide.
            let slid = matches!(
                action,
                MenuAction::Previous | MenuAction::Next | MenuAction::Left | MenuAction::Right
            ) && scroll.first != view;
            settled |= slid || (!was_beside && beside(&state));
            for change in stock {
                match change {
                    StockChange::Take { slot } => {
                        if !inventory.take(slot) {
                            warn!("W-Item pick found no unit in inventory slot {slot}");
                        }
                        // The cursor stays on the slot, also when its last unit left it.
                        let taken = project(&state, &inventory);
                        if let (MenuState::List { action, .. }, Some(Some(entry))) =
                            (&mut *state, taken.list.cells.get(slot))
                        {
                            *action = entry.action.clone();
                        }
                    }
                    StockChange::Gift { slot, item } => inventory.gift(slot, &item),
                }
            }
        }
        // A command window that opens for another actor plays sound 2.
        let open = open_actor(&state);
        let window_opened = open.is_some() && open != opened;
        if window_opened {
            played.push(PlaySound::menu(SoundEffect::Id(2)));
        }
        opened = open;
        let mut choices = project(&state, &inventory);
        // The Memory cursor setting moves a newly opened command window or list
        // to the actor's last position; the focus decides the projected list.
        // A list that opens before the input was set up above, so the input keeps its move.
        let list_opened = commands_open && matches!(&*state, MenuState::List { .. });
        if list_opened {
            scroll.first = 0;
        }
        // A window restored before the input keeps the cursor that the input set.
        let restored = window_opened && opening.is_some() && opening == open;
        if remember
            && ((window_opened && !restored) || list_opened)
            && memory.restore(&mut state, &choices, &mut scroll.first)
        {
            choices = project(&state, &inventory);
        }
        scroll.reveal(&state, &choices);
        memory.record(&state, &choices, scroll.first);
        commands.entity(root).insert(choices);
    }
    let (menu, channel): (Vec<PlaySound>, Vec<PlaySound>) = played
        .into_iter()
        .partition(|sound| sound.channel == SoundChannel::Menu);
    for sound in channel {
        commands.spawn((
            sound::centered(sound.sound_id.sound_id(), sound.channel),
            ChildOf(root),
        ));
    }
    sounds.write_batch(menu);
}

/// Returns the actor whose command window or submenu is open.
fn open_actor(state: &MenuState) -> Option<ActorId> {
    match state {
        MenuState::Commands { actor, .. }
        | MenuState::List { actor, .. }
        | MenuState::Gil { actor, .. }
        | MenuState::Targets { actor, .. }
        | MenuState::Reels { actor, .. }
        | MenuState::Slots { actor, .. } => Some(*actor),
        _ => None,
    }
}
