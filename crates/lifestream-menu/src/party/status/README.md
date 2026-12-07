# Purpose

- Inspect character statistics, commands, equipment, and affinities without mutations.

# Responsibilities

- Present character statistics, elements, statuses, equipment, and abilities.
- Own page navigation and party-member selection.
- Coordinate screen resources and transitions with the party host.

# Key Files

- [mod.rs](./mod.rs): typed page state and registration.
- [input.rs](./input.rs): read-only navigation and transition requests.
- [render.rs](./render.rs): window ownership, command grid, and refresh.
- [header.rs](./header.rs): character summary and progress.
- [overview.rs](./overview.rs): statistics and equipment.
- [affinities.rs](./affinities.rs): elemental and status affinity rows.

# Integration Links

- [Party host](../README.md)
- [Character state](../../../../lifestream-state/src/character_state/README.md)
- [UI toolkit](../../../../lifestream-ui/src/README.md)
