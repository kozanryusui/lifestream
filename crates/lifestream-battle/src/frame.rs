//! Orders the systems of the fixed battle tick.
//!
//! [`BattleFixedUpdate`] runs once per 30 Hz fixed tick while a battle session
//! exists. Systems in [`BattleSystems::Frame`] run only on ticks that the
//! battle clock marks due, which gives 15 Hz battle frames; the other systems
//! run on every tick. The phases run in this order:
//!
//! | Phase | Content |
//! | --- | --- |
//! | [`FramePhase::Clock`] | Marks the tick due or not |
//! | [`FramePhase::Timers`] | Lifecycle, ending, result, ATB and status clocks, AI turns, menu spin |
//! | [`FramePhase::Commands`] | Command admission and selection, AI hooks, action preparation and resolution, formation scripts, arena |
//! | [`FramePhase::Actors`] | Actor programs, staging, appearance, camera modifiers, presentation cues |
//! | [`FramePhase::Effects`] | Screen effects, point publication, word cameras, flashes, effect workers and invocations |
//! | [`FramePhase::Completion`] | Recovery, playback completion, settlement, target masks, ending check and waves |
//! | [`FramePhase::Hud`] | Battle HUD sampling, animation, pointer and panel reveal |
//!
//! Actor points publish at three points of a frame: after appearance motion,
//! after linked models follow and after the effect workers, so each consumer
//! reads the points of the pass before it.

use crate::actor::{auxiliary::placement::ViewPlacement, placement::link::TransformLink};
use crate::mechanics::{action, ai, chain, outcome, square, status, turn, wave};
use crate::{
    actor, arena, camera, clock, effect, lifecycle, mechanics, menu, message, party_switch,
    presentation, result, shadow, BattleFixedUpdate, BattleSystems,
};
use lifestream_app::resource::ItemCatalog;

use bevy::prelude::*;

/// Names the phases of the fixed battle tick in run order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FramePhase {
    /// Advances the battle clock.
    Clock,
    /// Advances lifecycle, ending, result, timer and status clocks and AI turns.
    Timers,
    /// Admits and resolves commands and flushes formation scripts.
    Commands,
    /// Advances actor programs, staging and appearance.
    Actors,
    /// Advances screen effects, point publication, cameras and effect workers.
    Effects,
    /// Completes playback, settles results and checks the ending.
    Completion,
    /// Advances the battle HUD.
    Hud,
}

/// Registers the systems of [`BattleFixedUpdate`] in their phases.
pub(crate) fn configure(app: &mut App) {
    app.configure_sets(
        BattleFixedUpdate,
        (
            FramePhase::Clock,
            FramePhase::Timers,
            FramePhase::Commands,
            FramePhase::Actors,
            FramePhase::Effects,
            FramePhase::Completion,
            FramePhase::Hud,
        )
            .chain()
            .in_set(BattleSystems::Fixed),
    )
    .add_systems(BattleFixedUpdate, clock::advance.in_set(FramePhase::Clock))
    .add_systems(
        BattleFixedUpdate,
        (
            lifecycle::advance.in_set(BattleSystems::Frame),
            // Ending also advances at the end of the battle frame. This pass
            // continues an ending that an earlier frame latched before
            // timers, status clocks and AI turns advance.
            (outcome::advance, outcome::presentation::advance)
                .chain()
                .in_set(BattleSystems::Frame),
            result::advance,
            (turn::prompt::reset_finished, turn::clock::release_entry)
                .chain()
                .in_set(BattleSystems::Frame),
            // ATB and status clocks count 60 Hz timer steps, two per fixed tick.
            (
                chain::advance_duel.in_set(BattleSystems::Frame),
                effect::lock::advance.in_set(BattleSystems::Frame),
                turn::atb::advance,
                message::advance_overlay.in_set(BattleSystems::Frame),
                message::announce_limit_breaks,
            )
                .chain(),
            turn::escape::sample,
            turn::escape::attempt.in_set(BattleSystems::Frame),
            actor::pose::switch.in_set(BattleSystems::Frame),
            (
                status::periodic::advance,
                status::transitions::advance,
                status::advance,
                ai::react::dispatch_periodic,
            )
                .chain(),
            (menu::spin, square::advance, party_switch::advance),
            menu::refresh_holds,
            ai::turn::advance.in_set(BattleSystems::Frame),
        )
            .chain()
            .in_set(FramePhase::Timers),
    )
    .add_systems(
        BattleFixedUpdate,
        (
            // Model previews load no item catalog and accept no commands.
            turn::submit::accept.run_if(resource_exists::<ItemCatalog>),
            ai::admit::admit,
            turn::select::select,
            action::lucky::begin,
            presentation::completion::cancel,
            ai::turn::choose,
            ai::hook::dispatch,
            (ai::command::dispatch, message::advance).chain(),
            action::mime::dispatch,
            turn::select::prepare,
            action::prepare::prepare,
            action::resolve::resolve,
            action::manipulate::maintain,
            ai::react::dispatch,
            turn::select::finish_defend,
            // Formation scripts flush here and again after playback
            // completion releases the active command later in this frame.
            ai::formation::advance,
            arena::advance,
        )
            .chain()
            .in_set(FramePhase::Commands)
            .in_set(BattleSystems::Frame),
    )
    .add_systems(
        BattleFixedUpdate,
        (
            actor::placement::begin_tick,
            actor::appearance::begin_tick,
            presentation::appearance::spawn_visibility,
            (presentation::action::advance, presentation::groups::advance).chain(),
            presentation::reveal::advance,
            presentation::resources::advance,
            presentation::numbers::advance,
            effect::sprite::advance,
            effect::sprite::sequence::advance,
            effect::mesh::advance,
            (
                actor::staging::advance,
                actor::staging::pose::advance,
                arena::fade::advance,
                actor::appearance::fade::advance,
                effect::marker::advance,
            )
                .chain(),
            (
                camera::modifier::advance,
                camera::modifier::focal::advance,
                camera::modifier::pan::advance,
            )
                .chain(),
            (
                actor::program::advance::<false>,
                actor::program::advance::<true>,
                actor::program::clear_child_starts,
                actor::replace::frog,
                actor::replace::apply,
            )
                .chain(),
            (actor::program::abort, actor::placement::cover::cleanup).chain(),
            (
                presentation::completion::latch_release,
                presentation::completion::play_closing,
            )
                .chain(),
            presentation::completion::release_reactions,
            (
                actor::auxiliary::advance,
                actor::auxiliary::placement::advance,
            )
                .chain(),
            (
                actor::appearance::status::advance_growth,
                actor::appearance::status::advance_scale,
                actor::advance,
            )
                .chain(),
            (
                actor::tracks::advance,
                actor::appearance::status::spin,
                actor::substream::advance,
            )
                .chain(),
            presentation::cue::advance,
        )
            .chain()
            .in_set(FramePhase::Actors)
            .in_set(BattleSystems::Frame),
    )
    .add_systems(
        BattleFixedUpdate,
        (
            (effect::screen::retire, effect::screen::advance_workers).chain(),
            presentation::appearance::advance_shakes,
            presentation::appearance::spawn,
            presentation::appearance::advance,
            presentation::appearance::advance_visibility,
            (
                actor::appearance::status::advance,
                actor::appearance::publish_motion,
            )
                .chain(),
            // Links consume owner points, then publication refreshes the linked poses.
            (
                actor::publish_fixed::<()>,
                actor::placement::link::follow,
                actor::publish_fixed::<With<TransformLink>>,
            )
                .chain(),
            // Word cameras decode after point publication, so lane
            // attachments read the points of this update.
            // Camera-local models follow the decoded view; their points republish.
            (
                camera::words::advance,
                camera::words::follow,
                (
                    actor::auxiliary::placement::follow_view,
                    actor::publish_fixed::<With<ViewPlacement>>,
                )
                    .chain()
                    .run_if(any_with_component::<ViewPlacement>),
            )
                .chain(),
            presentation::flash::advance_attachment,
            (
                presentation::flash::advance_ground,
                presentation::flash::advance_gunfire,
            ),
            (
                presentation::sound::delayed::advance,
                presentation::sound::result::spawn,
            )
                .chain(),
            effect::control::delayed::advance,
            presentation::numbers::spawn,
            presentation::impact::spawn,
            presentation::impact::delayed::advance,
            presentation::trail::start,
            (
                effect::particle::field::advance,
                (effect::particle::advance, effect::point::advance),
                (effect::trail::advance, effect::trail::quads::advance),
                (
                    effect::line::advance,
                    effect::polygon::advance,
                    effect::screen_layer::advance,
                    effect::shard::advance,
                ),
                effect::lightning::advance,
                effect::mesh::span::advance,
                (
                    effect::common::appearance::advance,
                    effect::common::defense::spawn,
                )
                    .chain(),
                (effect::dispatch::advance, effect::dispatch::visual::advance),
                message::action::advance,
                (camera::runtime::advance, arena::wipe::advance),
                (
                    effect::capture::advance,
                    effect::runtime::invocation::abort_children,
                    effect::runtime::invocation::advance,
                    effect::runtime::deadline::enforce,
                    // Staging births and removals of this pass reach the fixed
                    // points in the frame that renders them.
                    actor::publish_fixed::<()>,
                    effect::screen::advance_overlay,
                    effect::screen::advance_whiteout,
                    effect::screen::advance_colors,
                )
                    .chain(),
                effect::particle::publish,
                effect::sprite::track::publish,
                effect::runtime::result::abort,
                (
                    actor::appearance::publish_display,
                    actor::weapon::refresh_hp_color,
                ),
                shadow::advance,
                effect::runtime::completion::drain,
                (
                    effect::common::appearance::retire,
                    effect::common::defense::retire,
                    effect::dispatch::visual::retire,
                )
                    .chain(),
                effect::runtime::result::retire,
                effect::runtime::result::hold,
            )
                .chain(),
            presentation::impact::retire,
        )
            .chain()
            .in_set(FramePhase::Effects)
            .in_set(BattleSystems::Frame),
    )
    .add_systems(
        BattleFixedUpdate,
        (
            ai::recovery::recover,
            presentation::completion::abort,
            presentation::completion::advance,
            // A command that finished playback in this frame flushes its
            // formation scripts before the ending check below.
            ai::formation::advance
                .run_if(any_match_filter::<Added<presentation::completion::PlaybackFinished>>),
            (
                // Condition changes of other plugins apply at the settled
                // boundary, so the settle step publishes them.
                mechanics::external::apply,
                mechanics::settle::settle_status,
                mechanics::settle::settle_removal,
                status::settle,
            )
                .chain()
                .run_if(mechanics::settle::action_settled),
            action::target::refresh_masks,
            presentation::completion::collect,
            // Latches an ending in the frame whose playback completes.
            outcome::advance,
            wave::advance,
        )
            .chain()
            .in_set(FramePhase::Completion)
            .in_set(BattleSystems::Frame),
    )
    .add_systems(
        BattleFixedUpdate,
        (
            menu::hud::sample::advance,
            menu::hud::animate,
            // The pointer reads the window phases that this tick produced.
            (
                menu::hud::pointer::advance,
                menu::hud::status_marker::advance,
            )
                .in_set(BattleSystems::Frame),
            menu::hud::panel::reveal::advance,
        )
            .chain()
            .in_set(FramePhase::Hud),
    );
}
