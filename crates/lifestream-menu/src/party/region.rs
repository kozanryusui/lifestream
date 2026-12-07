//! Retained drawing regions replace entities only when their inputs change.
//!
//! Screens choose typed keys and invalidate data after transactions. Region
//! roots remain children of the screen, so screen removal owns final cleanup.

use bevy::prelude::*;
use lifestream_ui::{canvas::UiCanvas, draw::UiDrawTarget};

/// Owns a replaceable screen region and its last rendered input key.
///
/// `K` contains the screen's presentation inputs compared before entity replacement.
#[derive(Debug)]
pub(super) struct Region<K> {
    /// Last rendered key and screen-owned entity root.
    rendered: Option<(K, Entity)>,
}

impl<K> Default for Region<K> {
    /// Initializes an empty region awaiting its first drawing key.
    fn default() -> Self {
        Self { rendered: None }
    }
}

impl<K: PartialEq> Region<K> {
    /// Replaces the region when its key changes and returns its drawing canvas.
    pub(super) fn update(
        &mut self,
        commands: &mut Commands,
        parent: &UiCanvas,
        key: K,
    ) -> Option<(Entity, UiCanvas)> {
        if self
            .rendered
            .as_ref()
            .is_some_and(|(previous, _)| *previous == key)
        {
            return None;
        }
        self.clear(commands);
        let root = commands
            .spawn((Transform::default(), Visibility::Inherited))
            .id();
        if let Some(parent) = parent.parent_entity() {
            commands.entity(parent).add_child(root);
        }
        self.rendered = Some((key, root));
        Some((
            root,
            UiCanvas::new_child(parent.render_layers().clone(), 240.0, root),
        ))
    }

    /// Removes region entities and invalidates the remembered input key.
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        if let Some((_, root)) = self.rendered.take() {
            commands.entity(root).despawn();
        }
    }
}
