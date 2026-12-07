//! Groups Cait Sith's Limit definitions.

mod combination;
mod dice;
mod lucky_girl;
mod mog_dance;
mod toy_box;
mod toy_soldier;

/// Supplies the Combination script.
pub(crate) use combination::COMBINATION;
/// Supplies the Dice script.
pub(crate) use dice::DICE;
/// Supplies the Lucky Girl script.
pub(crate) use lucky_girl::LUCKY_GIRL;
/// Supplies the Mog Dance script.
pub(crate) use mog_dance::MOG_DANCE;
/// Supplies the Toy Box object scripts.
pub(crate) use toy_box::{TOY_BOX_DEBUC, TOY_BOX_HAMMER, TOY_BOX_HATENA, TOY_BOX_HELLH};
/// Supplies the Toy Soldier script.
pub(crate) use toy_soldier::TOY_SOLDIER;
