//! Cursor drawing methods live here.

use super::*;

impl LifestreamUi<'_, '_> {
    /// Moves a hand cursor without changing its shadow hierarchy.
    pub fn set_cursor_position<Target, Point>(
        &self,
        commands: &mut Commands,
        target: &Target,
        handle: &UiCursorHandle,
        point: Point,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let translation = target.cursor_hand_position(point.logical_point(), z);
        let hand = handle.hand;
        commands.queue(move |world: &mut World| {
            let Ok(mut entity) = world.get_entity_mut(hand) else {
                return;
            };
            let Some(mut transform) = entity.get_mut::<Transform>() else {
                return;
            };
            transform.translation = translation;
        });
    }

    /// Spawns a hand cursor with a shadow child at a top-left target position.
    pub fn hand_cursor<Target, HandBundle, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        hand_bundle: HandBundle,
        point: Point,
        z: f32,
    ) -> UiCursorHandle
    where
        Target: UiDrawTarget,
        HandBundle: Bundle,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let pair = spawn_cursor_with_child_shadow(
            commands,
            &mut self.meshes,
            &self.gui,
            target.render_layers(),
            hand_bundle,
            target.cursor_hand_position(point, z),
            -0.1,
            target.art_set(),
        );
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(pair.hand);
        }
        pair
    }
}
