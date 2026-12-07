//! Groups Cloud's Limit definitions.

mod blade_beam;
mod braver;
mod climhazzard;
mod cross_slash;
mod finishing_touch;
mod meteorain;
mod omnislash;

/// Supplies the Blade Beam scripts of the first and the follow-up action.
pub(crate) use blade_beam::{BLADE_BEAM, BLADE_BEAM_FOLLOW_UP};
/// Supplies the Braver script.
pub(crate) use braver::BRAVER;
/// Supplies the Climhazzard script.
pub(crate) use climhazzard::CLIMHAZZARD;
/// Supplies the Cross Slash script.
pub(crate) use cross_slash::CROSS_SLASH;
/// Supplies the Finishing Touch scripts of the first and the follow-up action.
pub(crate) use finishing_touch::{FINISHING_TOUCH, FINISHING_TOUCH_FOLLOW_UP};
/// Supplies the Meteorain script.
pub(crate) use meteorain::METEORAIN;
/// Supplies the Omnislash script.
pub(crate) use omnislash::OMNISLASH;
