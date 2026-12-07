//! Draws a materia socket with an orb for screens outside the menu.
//!
//! [`MateriaSocketPainter`] reads the socket sprite of the equipment screen
//! and the category-colored orbs. Other plugins use it for status icons,
//! such as the Archipelago connection materia of the randomizer.

use crate::art::equipment::EquipmentSlotGlyph;
use crate::art::MenuArt;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lifestream_formats::MateriaCategory;
use lifestream_ui::draw::UiDrawTarget;
use lifestream_ui::{LifestreamUi, UiPointHighRes};

/// Draws a materia socket and its orb.
#[derive(SystemParam)]
pub struct MateriaSocketPainter<'w, 's> {
    /// Shared UI drawing.
    ui: LifestreamUi<'w, 's>,
    /// Menu sprites; absent until the UI resources load.
    art: Option<Res<'w, MenuArt>>,
}

impl MateriaSocketPainter<'_, '_> {
    /// Spawns a socket with an orb of the category, or an empty socket for
    /// `None`, at a target-local top-left point in high-resolution pixels.
    ///
    /// Returns `false` and spawns nothing while the menu sprites are not loaded.
    pub fn spawn<Target: UiDrawTarget>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        category: Option<&MateriaCategory>,
        point: UiPointHighRes,
        z: f32,
    ) -> bool {
        let Some(art) = &self.art else {
            return false;
        };
        let socket = art
            .equipment
            .slot_glyph(&EquipmentSlotGlyph::NormalGrowth)
            .clone();
        self.ui.atlas_sprite(commands, target, &socket, point, z);
        if let Some(category) = category {
            let orb = self.ui.gui.materia.orb(category).clone();
            self.ui.atlas_sprite(commands, target, &orb, point, z + 0.2);
        }
        true
    }
}
