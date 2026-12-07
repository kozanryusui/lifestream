# Purpose

- Implement Magic, Summon, and Enemy Skill inspection and menu spell casting.

# Responsibilities

- Present learned Magic, Summon, and Enemy Skill abilities using saved ordering and unlocks.
- Own ability browsing, recipient selection, and action feedback.
- Delegate menu casts to game transactions and refresh character presentation after success.
- Coordinate scrolling, input readiness, and transitions with the party host.

# Key Files

- [actions.rs](./actions.rs): screen actions producing [typed outcomes](../outcome.rs).
- [refresh.rs](./refresh.rs): region invalidation and incremental presentation updates.
- [state.rs](./state.rs): retained category, grid, target, and animation state.
- [input.rs](./input.rs): animation, host outcome handling, and presentation invalidation.
- [navigation.rs](./navigation.rs): grid boundaries and scroll initiation.
- [list.rs](./list.rs): configured spell ordering and clipped list drawing.
- [handles.rs](./handles.rs): entity and clipped-material ownership.
- [render.rs](./render.rs): window ownership and content replacement.
- [details.rs](./details.rs): effective MP and linked support information.
- [targets.rs](./targets.rs): recipient summaries and feedback windows.
- [animation.rs](./animation.rs): scrolling and cursor animation.

# Integration Links

- [Party session](../README.md)
- [Character resolution](../../../../lifestream-state/src/character_state/README.md)
- [Menu-use transactions](../../../../lifestream-app/src/game/party/menu_use/README.md)

# Validation

- Target hands remain above portraits on entry, row movement, All cycling, and refresh after casting.
- Character switching selects the retained snapshot for the occupied party slot.
- Selection, All toggling, scrolling, and insufficient-MP feedback preserve snapshots and transaction revisions.
- Successful self-casts and party casts refresh caster MP and recipient HP before drawing.
- Execution validates current memory independently of presentation snapshots.
