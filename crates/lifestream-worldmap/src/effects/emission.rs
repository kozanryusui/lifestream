//! Owns world particles and recurring script emitters.
//!
//! [`WorldEffects`] retains particle and emitter state. Scripts request bursts
//! and recurring emission; fixed updates advance both for rendering.

use super::{particle::Particle, EffectKind};
use crate::{model::WorldModel, session::WorldSimulation, WorldMapKind};
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_state::HighwindModel;
use lifestream_vm_world::host::presentation::effect::{EmitterSlot, ScriptEffect};
use rand::rngs::SmallRng;
use std::num::NonZeroU8;

/// Maximum live and recently retired particles in a world scene.
const PARTICLE_LIMIT: usize = 32;

/// Retains a model-selected periodic burst until stopped or removed.
struct Emitter {
    /// Logical model selected on each fixed service tick.
    model: WorldModel,
    /// Validated script burst, including intentional no-op requests.
    kind: ScriptEffect,
    /// Positive period in 30 Hz world ticks.
    period: NonZeroU8,
    /// Ticks until the next emission; zero fires on the next service pass.
    countdown: u8,
}

/// Owns the two independently script-addressable emitter states.
#[derive(Default)]
struct Emitters {
    /// Emitter addressed by script slot zero.
    first: Option<Emitter>,
    /// Emitter addressed by script slot one.
    second: Option<Emitter>,
}

/// Owns live particles and periodic emitters for the current world scene.
/// The effect plugin creates it at scene entry and applies script requests before fixed advancement.
#[derive(Resource, Default)]
pub(crate) struct WorldEffects {
    /// Particle records advanced only during active world ticks.
    pub(super) particles: Vec<Particle>,
    /// Next scene-local render identity.
    pub(super) next_id: u64,
    /// Retired records unavailable until the next fixed service pass.
    pub(super) retired: usize,
    /// Periodic emitter slots selected by script IDs 0 and 1.
    emitters: Emitters,
    /// Active world ticks since scene entry, wrapping; selects the booster phases.
    pub(super) ticks: u32,
}

impl WorldEffects {
    /// Creates a particle from a named definition and world-space initial motion.
    pub(super) fn spawn(
        &mut self,
        kind: EffectKind,
        position: Vec3,
        velocity: Vec3,
        gravity: f32,
        heading: f32,
    ) -> Result<()> {
        if self.particles.len() + self.retired >= PARTICLE_LIMIT {
            return Ok(());
        }
        self.next_id = self
            .next_id
            .checked_add(1)
            .context("particle identity exhausted")?;
        self.particles.push(Particle::new(
            self.next_id,
            kind.definition(),
            position,
            velocity,
            gravity,
            heading,
        ));
        Ok(())
    }

    /// Configures a model-selected emitter; a zero or high-bit period disables it.
    pub fn repeat(
        &mut self,
        slot: EmitterSlot,
        kind: ScriptEffect,
        period: Option<NonZeroU8>,
        model: WorldModel,
    ) {
        let emitter = period.map(|period| Emitter {
            model,
            kind,
            period,
            countdown: 0,
        });
        match slot {
            EmitterSlot::First => self.emitters.first = emitter,
            EmitterSlot::Second => self.emitters.second = emitter,
        }
    }

    /// Stops a periodic emitter while keeping particles already emitted.
    pub fn stop(&mut self, slot: EmitterSlot) {
        match slot {
            EmitterSlot::First => self.emitters.first = None,
            EmitterSlot::Second => self.emitters.second = None,
        }
    }

    /// Advances particles, then services recurring emissions by model.
    pub(super) fn advance(
        &mut self,
        simulation: &WorldSimulation,
        family: &WorldMapKind,
        rng: &mut SmallRng,
        highwind: &HighwindModel,
    ) -> Result<()> {
        self.ticks = self.ticks.wrapping_add(1);
        self.walking(simulation, family)?;
        self.boosters(simulation, highwind)?;
        self.particles.retain(|particle| !particle.retired);
        self.retired = 0;
        for particle in &mut self.particles {
            if !particle.advance() {
                particle.retired = true;
                self.retired += 1;
            }
        }
        let mut pending = Vec::new();
        for slot in [&mut self.emitters.first, &mut self.emitters.second] {
            let Some(emitter) = slot else {
                continue;
            };
            if emitter.countdown > 1 {
                emitter.countdown -= 1;
                continue;
            }
            let Some(actor) = simulation
                .actors
                .values()
                .find(|actor| actor.model.as_ref() == Some(&emitter.model))
            else {
                *slot = None;
                continue;
            };
            emitter.countdown = emitter.period.get();
            pending.push((emitter.kind, actor.clone()));
        }
        for (kind, actor) in pending {
            let before = self.particles.len();
            self.burst(kind, &actor, &simulation.camera.mode, rng)?;
            for particle in self.particles.iter_mut().skip(before) {
                particle.visible = false;
            }
        }
        Ok(())
    }
}
