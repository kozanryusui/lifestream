//! Retains auxiliary model fades and caller-selected hidden polygon groups.
//!
//! The auxiliary driver advances tint before its next instruction pass. Fades
//! use the presentation owner's fixed samples and pause with model playback.
//! Hidden windows select polygon groups by model age after the lifetime
//! advances. Model teardown drops any unfinished fade and every hidden group.

use super::AuxiliaryModel;
use crate::presentation::appearance::ModelVisibilityFade;

use bevy::prelude::*;
use std::{ops::Range, sync::Arc};

/// Retains a stream-selected visibility fade until cleanup or model teardown.
#[derive(Component, Default)]
pub(crate) struct AuxiliaryVisibility {
    /// Driver-owned 15 Hz fade, authoritative until replacement or terminal cleanup.
    pub(super) fade: Option<ModelVisibilityFade>,
}

/// Hides selected polygon groups of an auxiliary model over a window of model ages.
#[derive(Clone)]
pub(crate) struct AuxiliaryHide {
    /// Caller-owned model ages in battle frames, start inclusive and end exclusive.
    pub ages: Range<u16>,
    /// Caller-owned groups hidden over the window.
    pub groups: AuxiliaryGroups,
}

/// Selects the polygon groups of an auxiliary model.
#[derive(Clone)]
pub(crate) enum AuxiliaryGroups {
    /// Selects every body polygon group.
    All,
    /// Selects textured groups by zero-based ordinal among the textured groups in source order.
    Textured(
        /// Caller-owned ordinals; ordinals beyond the package's textured groups select nothing.
        &'static [usize],
    ),
}

/// Holds an auxiliary model's hidden windows and its body group entities.
#[derive(Component)]
pub(crate) struct AuxiliaryHiding {
    /// Birth-owned windows; an age outside every window shows every group.
    pub windows: Arc<[AuxiliaryHide]>,
    /// Instance-owned body group entities with their textured-group ordinal.
    pub groups: Vec<(Entity, Option<usize>)>,
}

impl AuxiliaryHiding {
    /// Writes the visibility of every body group for a model age in battle frames.
    ///
    /// Groups keep their pose while hidden, so model points continue to publish.
    pub(super) fn apply(
        &self,
        age: u16,
        visibility: &mut Query<&mut Visibility, Without<AuxiliaryModel>>,
    ) {
        for (entity, ordinal) in &self.groups {
            let hidden = self.hides(age, ordinal.as_ref());
            if let Ok(mut visibility) = visibility.get_mut(*entity) {
                visibility.set_if_neq(if hidden {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
    }

    /// Returns whether a window hides a group with an optional textured ordinal at a model age.
    pub(super) fn hides(&self, age: u16, ordinal: Option<&usize>) -> bool {
        self.windows.iter().any(|hide| {
            hide.ages.contains(&age)
                && match &hide.groups {
                    AuxiliaryGroups::All => true,
                    AuxiliaryGroups::Textured(ordinals) => {
                        ordinal.is_some_and(|ordinal| ordinals.contains(ordinal))
                    }
                }
        })
    }
}
