//! Native save browsing owns file and slot presentation independently of its host.
//!
//! The title consumes cancellation or gameplay outcomes. Party and scripted
//! Save hosts own field pause and fades. The save service owns storage and
//! destination activation; this module owns selection and presentation.

mod carry_over;
mod confirmation;
mod files;
mod grid;
mod input;
pub(crate) mod layout;
mod message;
mod preview;
mod render;
mod row;
mod saving;
mod state;
mod update;

pub(crate) use files::new_game_plus_availability;
use lifestream_app::game::save::{NativeFileStatus, NativeSaveDirectory};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    canvas::UiCanvas, text::mutable::ui_update_mutable_text, LifestreamUi, UiPointLowRes,
    UiSizeLowRes,
};
pub(crate) use saving::{activate, cleanup, open_save};
pub use state::SaveBrowser;
use state::{BrowserMode, Phase};

use lifestream_ui::handles::UiColorRectHandle;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_state::{CarryOverSelection, FF7Memory};

/// Reports the browser's final destination to its owning host.
///
/// A Continue that loads its destination sends no outcome. The destination
/// replaces the host scene, so [`update::release_loaded`] removes the browser.
#[derive(Message)]
pub enum SaveBrowserOutcome {
    /// The player cancelled from the file grid.
    Cancelled {
        /// Opaque overlay transferred to the host for its return fade and cleanup.
        overlay: UiColorRectHandle,
    },
    /// The player cancelled Save; its host owns the closing transition and cleanup.
    SaveClosed,
    /// The player confirmed a New Game+ under the black overlay, which the
    /// browser removed with its screen.
    NewGamePlus {
        /// Memory decoded from the selected slot.
        source: Box<FF7Memory>,
        /// Categories the new game copies from `source`.
        selection: CarryOverSelection,
    },
}

/// Orders browser updates before party transitions can replace its resources.
///
/// The set runs before [`ui_update_mutable_text`], so text that a redraw
/// spawns gets its glyphs in the same frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SaveBrowserSystems;

/// Registers browser systems without assuming a title or party-menu lifecycle.
pub(super) fn register(app: &mut App) {
    app.add_message::<SaveBrowserOutcome>().add_systems(
        Update,
        (
            update::advance,
            saving::advance,
            input::input,
            files::open_file,
            render::render,
            update::release_loaded,
        )
            .chain()
            .in_set(SaveBrowserSystems)
            .before(super::party::PartyMenuSystems::Update)
            .before(ui_update_mutable_text)
            .run_if(resource_exists::<SaveBrowser>),
    );
}

/// Opens Continue's file grid under an opaque overlay on the common UI layer.
pub fn open(commands: &mut Commands, ui: &mut LifestreamUi, directory: &NativeSaveDirectory) {
    open_mode(commands, ui, directory.availability(), BrowserMode::Load);
}

/// Opens the New Game+ file grid, which lists only qualifying slots, like Continue.
pub fn open_new_game_plus(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    directory: &NativeSaveDirectory,
) {
    open_mode(
        commands,
        ui,
        new_game_plus_availability(directory),
        BrowserMode::NewGamePlus,
    );
}

/// Opens a title-hosted browser in `mode` under an opaque overlay.
fn open_mode(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    available: [NativeFileStatus; 10],
    mode: BrowserMode,
) {
    let canvas = UiCanvas::new(RenderLayers::layer(UiPlane::Menu.id()), 240.0);
    let overlay = ui.solid_rect_handle(
        commands,
        &canvas,
        UiSizeLowRes::new(320, 240),
        Color::BLACK,
        UiPointLowRes::new(160, 120),
        510.0,
    );
    commands.insert_resource(SaveBrowser {
        available,
        mode,
        column: 0,
        row: 0,
        phase: Phase::Opening { seconds: 0.0 },
        dirty: true,
        settled: false,
        screen: None,
        overlay,
    });
}
