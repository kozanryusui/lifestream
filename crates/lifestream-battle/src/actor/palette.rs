//! Writes palette colors into the textures of the first enemy's model.
//!
//! Actor streams of formation-enemy lanes 6..9 recolor palette entries of the
//! model that occupies lane 4 (enemy formation slot 0). The write changes the
//! package texture, so every instance of that package shows the new color. The
//! color stays until scene teardown; nothing restores the original palette.
//!
//! | Writer lane | Textured group | Palette entry |
//! |---|---|---|
//! | 6 | first | stream index |
//! | 7 | first | stream index + 8 |
//! | 8 | second | stream index |
//! | 9 | second | stream index + 8 |
//!
//! Other lanes write no color, because the original leaves their entry index
//! unset. Emerald Weapon's Eye actors (formations 984..986) use the write to
//! flash an orb of the Emerald Weapon model and fade it back to the texture colors.

use super::{assets::ActorModels, program::AnimationBinding};
use crate::combatant::{ActorIdentity, ActorSource};

use bevy::prelude::*;
use lifestream_formats::common::image::Color;
use log::warn;

/// Formation slot whose model receives palette writes.
const OWNER_SLOT: u8 = 0;

/// Selects the texture group and palette entry that a writer lane changes.
pub(crate) struct PaletteWrite {
    /// Zero-based ordinal among the owner's textured polygon groups in source order.
    group: usize,
    /// Entry in the first palette row of the group's texture.
    entry: usize,
    /// Color to write; alpha is always `0xff`.
    color: Color,
}

impl PaletteWrite {
    /// Resolves the write for a battle lane, a stream entry index and an RGB555 color.
    ///
    /// Lanes outside 6..9 return absence because the original leaves their
    /// entry index unset.
    pub(crate) fn new(lane: usize, entry: u8, color: u16) -> Option<Self> {
        let (group, offset) = match lane {
            6 => (0, 0),
            7 => (0, 8),
            8 => (1, 0),
            9 => (1, 8),
            _ => return None,
        };
        // RGB555 expands to 8-bit channels by a 3-bit left shift without low-bit fill:
        // red bits 0..4, green bits 5..9 and blue bits 10..14.
        let color = Color {
            r: ((color & 0x1f) << 3) as u8,
            g: ((color & 0x3e0) >> 2) as u8,
            b: ((color & 0x7c00) >> 7) as u8,
            a: 0xff,
        };
        Some(Self {
            group,
            entry: usize::from(entry) + offset,
            color,
        })
    }

    /// Applies the write to the scene root's model catalog and the texture image.
    ///
    /// Runs as a deferred command after the actor stream step. A missing owner,
    /// group, indexed texture or palette entry logs a warning and writes nothing.
    pub(crate) fn apply(self, world: &mut World, root: Entity) {
        let mut owners = world.query::<(&ActorIdentity, &AnimationBinding)>();
        let Some(model) = owners.iter(world).find_map(|(identity, binding)| {
            matches!(identity.source, ActorSource::Enemy { slot, .. } if slot == OWNER_SLOT)
                .then_some(binding.model)
        }) else {
            warn!("palette write has no formation slot 0 model");
            return;
        };
        let Some(mut catalog) = world.get_mut::<ActorModels>(root) else {
            return;
        };
        let Some(package) = catalog.models.get_mut(model) else {
            return;
        };
        let Some(texture) = package
            .parts
            .iter()
            .filter_map(|part| part.texture)
            .nth(self.group)
        else {
            warn!("palette write group {} has no texture", self.group);
            return;
        };
        let Some(handle) = package.textures.get(texture).cloned() else {
            return;
        };
        let Some(palette) = package.palettes.get_mut(texture).and_then(Option::as_mut) else {
            warn!("palette write texture {texture} has no palette");
            return;
        };
        let Some(color) = palette.colors.get_mut(self.entry) else {
            warn!("palette write entry {} is outside the palette", self.entry);
            return;
        };
        *color = self.color;
        let pixels = palette.rgba();
        if let Some(mut images) = world.get_resource_mut::<Assets<Image>>() {
            if let Some(mut image) = images.get_mut(&handle) {
                image.data = Some(pixels);
            }
        }
    }
}
