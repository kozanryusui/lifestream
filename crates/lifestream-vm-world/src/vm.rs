//! Owns a world script session and advances it by logical simulation ticks.
//!
//! The session owns temporary memory and contexts. Persistent memory and physical
//! state are borrowed for each tick. Faulted sessions stop rather than continuing
//! after a partially accepted host operation.

use crate::{
    entity::{context::ContextState, EntityRef, Registry},
    expression::Stack,
    host::WorldHost,
    model::WorldModel,
    WorldProgram,
};

use anyhow::{bail, Result};
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_state::FF7Memory;
use std::sync::Arc;

/// Executes a compiled world program independently of rendering cadence.
pub struct WorldVm {
    /// Immutable decoded program retained for this session.
    pub(crate) program: Arc<WorldProgram>,
    /// Logical entity lifetimes, selection, and script order.
    pub(crate) entities: Registry,
    /// System event context, separate from the sixteen model allocations.
    pub(crate) system: ContextState,
    /// Global expression stack, deliberately not saved with interrupt frames.
    pub(crate) stack: Stack,
    /// Aliased temporary bytes for operand banks 1, 2, and 3.
    pub(crate) temporary: [u8; 64],
    /// Script owner for the current execution pass, independent of selected target.
    pub(crate) executing: EntityRef,
    /// Initialization, ordinary execution, exit draining, or terminal failure.
    pub(crate) phase: VmPhase,
    /// Last eligible triangle event, independent of mesh identity.
    pub(crate) last_special: Option<TriangleSpecial>,
    /// What happens to a wild chocobo that the player dismounts. The host
    /// writes it before each tick; new sessions start with
    /// [`CaughtChocobo::FarmTransfer`].
    pub caught_chocobo: CaughtChocobo,
}

/// Selects what a dismounted wild chocobo (model 4) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaughtChocobo {
    /// The original dismount: system event 14 asks to send the chocobo to
    /// the farm pens, and the chocobo runs off when it does not go there.
    FarmTransfer,
    /// The chocobo stays on the map and can be mounted again: requests of
    /// model 4 event 5 run the dismount of the ridden chocobo (model 19 event
    /// 5), which clears only the mounted bit (`bank1[126]` bit 1). System
    /// event 14 does not start.
    Kept,
}

/// Identifies the only valid lifecycle phases of a world script session.
pub(crate) enum VmPhase {
    /// The host system record and initial event have not been requested.
    New,
    /// Ordinary world ticks and event requests are active.
    Running,
    /// Exit continuations run with native wait bypasses.
    Exiting,
    /// Partial host work failed and the session cannot resume.
    Faulted(
        /// Error retained for later calls that try to resume the session.
        String,
    ),
}

impl WorldVm {
    /// Creates an inactive session awaiting [`WorldVm::initialize`].
    pub fn new(program: impl Into<Arc<WorldProgram>>) -> Self {
        Self {
            program: program.into(),
            entities: Registry::default(),
            system: ContextState::default(),
            stack: Stack::default(),
            temporary: [0; 64],
            executing: EntityRef::System,
            phase: VmPhase::New,
            last_special: None,
            caught_chocobo: CaughtChocobo::FarmTransfer,
        }
    }

    /// Creates the system context and requests initial system event 0.
    /// Call before the first [`WorldVm::tick`] with the destination's script host.
    pub fn initialize(&mut self, host: &mut impl WorldHost) -> Result<()> {
        match &self.phase {
            VmPhase::New => {}
            VmPhase::Faulted(error) => bail!("world VM is faulted: {error}"),
            _ => bail!("world VM is already initialized"),
        }
        let result = (|| {
            host.create(&EntityRef::System, None)?;
            self.request_system(0)?;
            self.phase = VmPhase::Running;
            Ok(())
        })();
        if let Err(error) = &result {
            self.phase = VmPhase::Faulted(format!("{error:#}"));
        }
        result
    }

    /// Advances a logical world tick, nominally 1/30 second during active gameplay.
    ///
    /// Call once in the script phase, between the owning world's input and terrain
    /// phases. Calls consume no render delta and must not be made while paused.
    /// Catch-up interleaves whole world updates. During exit, repeated calls advance
    /// continuations without elapsed time until [`WorldVm::exit_complete`].
    pub fn tick(&mut self, memory: &mut FF7Memory, host: &mut impl WorldHost) -> Result<()> {
        match &self.phase {
            VmPhase::Running | VmPhase::Exiting => {}
            VmPhase::New => bail!("world VM requires initialization"),
            VmPhase::Faulted(error) => bail!("world VM is faulted: {error}"),
        }
        let result = self.run_scheduler(memory, host);
        if let Err(error) = &result {
            self.phase = VmPhase::Faulted(format!("{error:#}"));
        }
        result
    }

    /// Requests the system exit event without advancing simulation time.
    /// Subsequent ticks drain continuations with the documented exit wait bypasses.
    pub fn request_exit(&mut self) -> Result<()> {
        match &self.phase {
            VmPhase::Running | VmPhase::Exiting => {}
            VmPhase::New => bail!("cannot exit before initialization"),
            VmPhase::Faulted(error) => bail!("world VM is faulted: {error}"),
        }
        self.request_system(1).map(|_| ())
    }

    /// Reports whether exit mode has no active system or model continuation.
    /// Call after [`WorldVm::tick`] when accepting a world exit.
    pub fn exit_complete(&self) -> bool {
        matches!(&self.phase, VmPhase::Exiting)
            && self.system.current.pc.is_none()
            && self.entities.active.iter().all(|entity| {
                self.entities
                    .get(entity)
                    .is_ok_and(|entity| entity.context.current.pc.is_none())
            })
    }

    /// Spawns a model outside script execution and requests its initial event.
    ///
    /// A model that is already active stays as it is. The selection of the
    /// running scripts does not change.
    pub fn spawn_model(&mut self, model: &WorldModel, host: &mut impl WorldHost) -> Result<()> {
        if self.entities.find(model).is_some() {
            return Ok(());
        }
        let selected = self.entities.selected;
        self.entities.allocate(*model, host)?;
        self.request_model(model, 0)?;
        self.entities.selected = selected;
        Ok(())
    }

    /// Releases an entity outside script execution, as a finished chocobo release run does.
    pub fn release(&mut self, entity: &EntityRef, host: &mut impl WorldHost) -> Result<()> {
        self.entities.release(entity, host)
    }

    /// Selects the logical player after physical vehicle control changes.
    /// Model 19 can remain attached beneath model 3 for saved code 0x2b.
    pub fn select_player(&mut self, entity: &EntityRef) -> Result<()> {
        let next_model = self.entities.get(entity)?.model;
        if let Some(previous) = self.entities.player.filter(|old| old != entity) {
            let old_model = self.entities.get(&previous)?.model;
            if (old_model.is_leader() && !next_model.is_leader())
                || (old_model == WorldModel::RiddenChocobo && next_model == WorldModel::Highwind)
            {
                self.entities.detach(&previous)?;
                self.entities.get_mut(entity)?.attached = Some(previous);
            } else if !old_model.is_leader()
                && (next_model.is_leader()
                    || (old_model == WorldModel::Highwind
                        && next_model == WorldModel::RiddenChocobo))
            {
                self.entities.activate(entity)?;
                if self.entities.get(&previous)?.attached.as_ref() == Some(entity) {
                    self.entities.get_mut(&previous)?.attached = None;
                }
            }
        }
        if !self.entities.active.contains(entity) {
            self.entities.activate(entity)?;
        }
        self.entities.player = Some(*entity);
        Ok(())
    }

    /// Borrows the requested context while validating model allocation lifetime.
    pub(crate) fn context(&self, entity: &EntityRef) -> Result<&ContextState> {
        match entity {
            EntityRef::System => Ok(&self.system),
            _ => Ok(&self.entities.get(entity)?.context),
        }
    }

    /// Mutably borrows script state without borrowing physical host state.
    pub(crate) fn context_mut(&mut self, entity: &EntityRef) -> Result<&mut ContextState> {
        match entity {
            EntityRef::System => Ok(&mut self.system),
            _ => Ok(&mut self.entities.get_mut(entity)?.context),
        }
    }
}
