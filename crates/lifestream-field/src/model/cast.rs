//! Casts the characters of a game with a selectable leader into field models.
//!
//! A field model names a skeleton and clips of the character that the original
//! game shows. Here the character that holds the seat takes the model over:
//! the leader appears where a field has Cloud, and Cloud where it has the
//! leader ([`FF7Memory::seat`]). The model keeps its entity, scale and lights,
//! and [`Figure::clip`] replaces its clips.
//!
//! # Costumes
//!
//! Don Corneo's mansion shows Cloud in a dress. Tifa and Aerith have dress
//! models too. The first available of Cloud, Tifa and Aerith wears the dress,
//! whoever leads. For the jump into Midgar the seat holder wears their own
//! parachute; characters without a parachute model jump without one. A field
//! that shows Cloud with his sword on the back shows other seat holders in
//! their usual outfit.

use lifestream_app::vfs::VFS;
use lifestream_render::model::figure::{of_skeleton, usual, Figure, DRESSES, PARACHUTES};

use anyhow::{Context, Result};
use lifestream_formats::{fld::ModelData, CharacterId, A, FLD};
use lifestream_state::FF7Memory;

/// Holds the figures that replace the models of a field.
#[derive(Debug, Default)]
pub struct FieldCast {
    /// Leader that the figures were chosen for.
    pub(crate) leader: Option<CharacterId>,
    /// Replacement by field model index; [`None`] keeps the original model.
    pub(crate) figures: Vec<Option<&'static Figure>>,
}

impl FieldCast {
    /// Chooses the figures of a field for the leader in `memory`.
    ///
    /// Without a selectable leader every model stays the original.
    pub(crate) fn new(field: &FLD, memory: &FF7Memory) -> Self {
        let leader = memory.leader();
        let figures = field
            .models
            .iter()
            .map(|model| leader.and_then(|_| replacement(model, memory)))
            .collect();
        Self { leader, figures }
    }

    /// Returns the replacement of a field model.
    pub(crate) fn figure(&self, field_model_id: usize) -> Option<&'static Figure> {
        self.figures.get(field_model_id).copied().flatten()
    }
}

/// Returns the figure that takes a model over, or [`None`] when it shows the
/// right character.
fn replacement(model: &ModelData, memory: &FF7Memory) -> Option<&'static Figure> {
    let original = of_skeleton(&model.hrc)?;
    let figure = if original.skeleton == DRESSES[0].skeleton {
        DRESSES
            .iter()
            .find(|dress| memory.is_character_available(&dress.character))?
    } else if DRESSES
        .iter()
        .any(|dress| dress.skeleton == original.skeleton)
    {
        return None;
    } else {
        let character = memory.seat(original.character);
        if character == original.character {
            return None;
        }
        let parachute = PARACHUTES
            .iter()
            .any(|parachute| parachute.skeleton == original.skeleton)
            .then(|| PARACHUTES.iter().find(|own| own.character == character))
            .flatten();
        parachute.or_else(|| usual(character))?
    };
    (figure.skeleton != original.skeleton).then_some(figure)
}

/// Returns the skeleton file name that a model draws.
pub(crate) fn skeleton<'a>(model: &'a ModelData, figure: Option<&'static Figure>) -> &'a str {
    figure.map_or(model.hrc.as_str(), |figure| figure.skeleton)
}

/// Loads a clip of a model for the figure that draws it.
pub(crate) fn load_clip(
    vfs: &VFS,
    model: &ModelData,
    figure: Option<&'static Figure>,
    name: &str,
) -> Result<A> {
    match figure {
        Some(figure) => {
            let original = of_skeleton(&model.hrc).context("replaced model has no figure")?;
            figure.clip(&vfs.vfs, original, name)
        }
        None => vfs.get_parsed::<A>(&format!("ff7/data/field/{name}.a")),
    }
}
