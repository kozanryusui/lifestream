//! Defines effect scripts, their named entries and loaded definitions.
//!
//! Scripts declare asset sources and named entries in static storage; each
//! entry holds a behavior value. Runtime loading turns a script into an
//! [`EffectDefinition`] whose entries start invocations by name. Operations
//! check their asset and actor bindings when they bind.

use crate::effect::{asset::script::EffectAsset, behavior::BehaviorTemplate};

use anyhow::{ensure, Context, Result};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Maximum named entries accepted within an effect definition.
const MAX_ENTRIES: usize = 64;

/// Declares an effect's asset sources and named entries.
pub struct EffectScript {
    /// Definition-owned diagnostic label, nonempty.
    pub name: &'static str,
    /// Script-owned asset sources loaded when runtime requests this effect.
    pub assets: &'static [EffectAsset],
    /// Definition-owned named entries, with 1..=64 unique names.
    pub entries: &'static [EffectScriptEntry],
}

/// Declares a named entry in a static effect script.
pub struct EffectScriptEntry {
    /// Definition-owned nonempty entry name, unique within its script.
    pub name: &'static str,
    /// Definition-owned behavior value cloned when an invocation starts.
    pub behavior: &'static dyn BehaviorTemplate,
}

impl EffectScriptEntry {
    /// Declares a script's sole `start` entry.
    pub const fn start(behavior: &'static dyn BehaviorTemplate) -> [Self; 1] {
        [Self {
            name: "start",
            behavior,
        }]
    }
}

/// Defines a named entry whose root return ends its execution.
pub(crate) struct EffectEntry {
    /// Authored nonempty entry name, unique within the owning definition.
    pub name: &'static str,
    /// Definition-owned behavior value cloned when an invocation starts.
    pub behavior: Arc<dyn BehaviorTemplate>,
}

/// Retains named effect entries.
///
/// Definitions contain no engine entities or mutable execution state. Root
/// return leaves emitted presentation tails with their invocation owner.
pub(crate) struct EffectDefinition {
    /// Definition-owned label used in loading and invocation diagnostics.
    pub name: String,
    /// Entries in authored order, bounded to 1..=64 entries.
    pub entries: Vec<EffectEntry>,
}

impl EffectDefinition {
    /// Loads a static script's entries.
    pub fn load(script: &'static EffectScript) -> Result<Self> {
        Self::new(
            script.name.to_owned(),
            script
                .entries
                .iter()
                .map(|entry| EffectEntry {
                    name: entry.name,
                    behavior: Arc::new(entry.behavior),
                })
                .collect(),
        )
    }

    /// Checks the definition name and entry names during construction.
    pub fn new(name: String, entries: Vec<EffectEntry>) -> Result<Self> {
        ensure!(!name.is_empty(), "effect definition has no name");
        ensure!(
            !entries.is_empty() && entries.len() <= MAX_ENTRIES,
            "effect {name} requires 1..={MAX_ENTRIES} entries"
        );
        let mut names = BTreeSet::new();
        for entry in &entries {
            ensure!(
                !entry.name.is_empty() && names.insert(entry.name),
                "effect {name} has an empty or duplicate entry name {:?}",
                entry.name
            );
        }
        Ok(Self { name, entries })
    }

    /// Resolves an authored entry name before its invocation begins.
    pub fn entry(&self, name: &str) -> Result<&dyn BehaviorTemplate> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.behavior.as_ref())
            .with_context(|| format!("effect {} has no entry {name:?}", self.name))
    }
}
