# Purpose

- Resolve owned character states from memory snapshots and gameplay definitions.

# Responsibilities

- Resolve memory snapshots and catalog definitions into character state for gameplay and presentation.
- Calculate effective attributes, vitals, abilities, and combat affinities without mutating memory.
- Calculate EXP thresholds, base-stat growth and equipped AP progression from saved snapshots.
- Report invalid character data and supply derived-vital calculations to game transactions.

# Key Files

- [mod.rs](./mod.rs): character state and combat values.
- [resolve.rs](./resolve.rs): snapshot extraction, catalog validation, and normalization.
- [stats.rs](./stats.rs): equipment bonuses, materia modifiers, caps, and HP/MP exchange.
- [growth/mod.rs](./growth/mod.rs): integer EXP, base-stat growth and materia mastery with result notices.
- [materia.rs](./materia.rs): owned progression, learned effects, and connected sockets.
- [ability_state.rs](./ability_state.rs): effective MP costs, target policy, All, Quadra Magic, and linked support.
- [abilities.rs](./abilities.rs): learned abilities, command replacement, and command cells.
- [affinities.rs](./affinities.rs): equipment and linked materia attack/defense contributions.

# Integration Links

- [Source overview](../README.md)
- [Memory snapshots](../character/record.rs)
- [Catalog](../catalog/README.md)
- [Explicit transactions](../../../lifestream-app/src/game/README.md)
