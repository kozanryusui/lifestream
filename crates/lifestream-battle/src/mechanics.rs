//! Groups the combat rules and owns the live combat state.
//!
//! Resolution, AI, status clocks, turn timers and the battle outcome change the
//! live combat values when an action starts. Presentation shows those values
//! only at the hit and action-end levels of
//! [`DisplayedActor`](crate::presentation::resources::DisplayedActor) and the
//! settled components. The live fields are visible only inside this module, so
//! code outside it cannot show a value before the game reveals it.
//!
//! The battle inspector and the win request of development tools ([`win`])
//! belong here as well: they write the live combat state directly.
//!
//! The crate root re-exports these modules under their own names, such as
//! `crate::action`.

pub(crate) mod action;
pub(crate) mod ai;
pub(crate) mod catalog;
pub(crate) mod chain;
pub(crate) mod combatant;
pub(crate) mod external;
#[cfg(feature = "dev-tools")]
pub mod inspect;
pub(crate) mod outcome;
pub(crate) mod settle;
pub(crate) mod square;
pub(crate) mod status;
pub(crate) mod turn;
pub(crate) mod wave;
pub mod win;
