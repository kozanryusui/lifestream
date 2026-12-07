//! Battle-only art from the shared UI atlas and the battle texture files.
//!
//! [`battle_art_load`] builds the resources at boot after the shared GUI
//! resources exist. Battle HUD, result, number and status marker presentation
//! read them.

mod handicap_icons;
mod panel;
mod results;
mod slot_symbols;
mod status_markers;

pub(crate) use handicap_icons::HandicapIconSprites;
pub(crate) use panel::{BattlePanelSprites, PanelCaption, PanelPalette};
pub(crate) use results::BattleResultGlyphs;
pub(crate) use slot_symbols::SlotSymbolSprites;
pub(crate) use status_markers::{MarkerGlyph, StatusMarkerSprites};

use lifestream_app::vfs::VFS;
use lifestream_ui::resources::GuiResources;

use bevy::prelude::*;

/// Inserts the battle art resources at boot.
///
/// Runs during
/// [`AppLoadSystems::DerivedResources`](lifestream_app::state::AppLoadSystems::DerivedResources),
/// after [`GuiResources`] exists.
pub(crate) fn battle_art_load(
    mut commands: Commands,
    gui: Res<GuiResources>,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    commands.insert_resource(results::load(&gui.atlas)?);
    commands.insert_resource(panel::load(&gui.atlas)?);
    commands.insert_resource(slot_symbols::load(&vfs, &mut images)?);
    commands.insert_resource(handicap_icons::load(&vfs, &mut images)?);
    commands.insert_resource(status_markers::load(&gui.atlas, &mut meshes)?);
    Ok(())
}
