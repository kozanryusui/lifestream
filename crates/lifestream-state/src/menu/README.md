# Purpose

- Resolve memory-backed menu policy and presentation values.

# Responsibilities

- Resolve menu availability, restrictions, and persistent category unlocks.
- Expose saved values needed by menu presentation.
- Prepare restored menu and party state for gameplay without owning UI interaction.

# Key Files

- [policy.rs](./policy.rs): Party-menu command identities, availability, and bank defaults.
- [display.rs](./display.rs): Saved display values, location text, gil, colors, and gauge conditions.
- [magic.rs](./magic.rs): Materia-based Magic category latches and gameplay preparation.
- [restriction.rs](./restriction.rs): Flashback restrictions for party mutations.

# Integration Links

- [Memory source overview](../README.md)
- [Character operations](../character/README.md)
- [Script banks](../script/README.md)
