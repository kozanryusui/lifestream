# Field Movement System

This directory contains the implementation of the field movement system for the Lifestream project, which handles character movement in field scenes, including player control and NPC pathfinding.

## Purpose

The field movement system:
- Processes player input for character movement
- Handles collision detection with walls and obstacles
- Manages character movement speed and animations
- Controls NPC movement patterns and pathfinding (TBD)
- Integrates with the walkmesh for proper navigation
- Initializes movement-control, control-rotation, animation-map, and VM direction-authority resources at the start of the data-loaded pass before init script calls apply.

## Responsibilities

- Own player and scripted movement, turning, jumps, and ladder traversal.
- Resolve movement against walkmesh and entity collision constraints.
- Arbitrate movement control and coordinate locomotion animation.
- Synchronize authoritative positions and completion with the field VM.
- Write positions and facing to [`FieldBody`](../body.rs) on the fixed tick and expose movement outcomes for triggers and diagnostics.

## Key Files

- **[mod.rs](./mod.rs)**: Main module entry point and system registration
- **[collision.rs](./collision.rs)**: Routed collision-state application plus default solid-state constant for `FieldEntity`
- **[controller/mod.rs](./controller/mod.rs)**: Scripted `MoveEntity` controller runtime with support for fixed-position targets (MOVE, CMOVE) and dynamic entity targets (MOVA, PMOVA) that re-evaluate the target entity's position every frame, per-controller speed-source selection, fixed-frame movement solving, exact-target snap arrival for coordinate moves with closest-floor walkmesh/Z resolution, VM movement completion, controller removal, animation handoff, and cancellation for higher-priority script preemption
- **[diagnostics.rs](./diagnostics.rs)**: Latched movement debug records for blocked borders and solver probes
- **[input.rs](./input.rs)**: Direct player-input handling that consumes [`FixedPlayerInput`](../../../lifestream-app/src/player_input/mod.rs) through field input status, inserts and removes active movement intent, mirrors movement-control state into field input status, retries held movement input after blocked movement, and clears player-owned movement when movement control is disabled in `VmApply` before later movement resolution can consume one stale locomotion frame. Uses the entity's `default_run_speed` instead of the MSped-authored `movement_speed`
- **[model.rs](./model.rs)**: Active player/input movement-intent component, fixed movement solver entry point with movement-quirk dispatch, and the fixed-frame VM facing writeback from [`FieldBody`](../body.rs).
- **[locomotion.rs](./locomotion.rs)**: Player locomotion animation map, script-animation handoff clearing, and saved-loop restore requests for stationary player control
- **[position.rs](./position.rs)**: Conversion between script entity positions and [`FieldBody`](../body.rs) positions, used by script placements and position reads
- **[slip.rs](./slip.rs)**: SLIP line-trigger state application and the frame-latched player walkmesh retry limit flag
- **[speed.rs](./speed.rs)**: Routed absolute movement-speed application
- **[solver/README.md](./solver/README.md)**: Per-frame movement solver split into focused submodules for walkmesh projection, probe-based walkmesh collision, entity probe collision, and result construction
- **[rotation.rs](./rotation.rs)**: Field-rotation conversion helpers plus routed movement-direction application. Direction commands carry a pre-resolved [`FieldRotation`] and set the body facing without interpolation.
- **[turn.rs](./turn.rs)**: Scripted turn runtime. Turn commands carry a pre-resolved [`FieldRotation`] target angle computed once by the VM. The fixed simulation steps the body facing a frame per tick and reports completion with the final direction.
- **[jump.rs](./jump.rs)**: Parabolic jump controller. The fixed simulation sets the jump up, moves the body a frame per tick, then lands it, assigns walkmesh ownership and reports completion; operation-control cancellation removes it.
- **[ladder.rs](./ladder.rs)**: Ladder climb controller for the LADER opcode. Player-controlled entities advance or reverse along the path via semantic direction input when field input status allows it. Non-player entities auto-advance in fixed simulation. Uses `isqrt(dx^2 + dy^2 + dz^2) / 4` fixed-frame steps in field-coordinate units. Fixed systems own ladder animation control, operation-control cancellation, and completion cleanup. Clears stale locomotion state when the ladder starts so held ladder directions immediately own animation playback. Blocks player input, scripted movement, and line triggers while active
- **[wall.rs](./wall.rs)**: Walkmesh collision-toggle message forwarding

## Technical Details

FF7's field movement has specific characteristics:
- Movement constrained by invisible walkmeshes
- Different movement speeds based on character state (walk/run)
- Automatic navigation around obstacles
- Integration with animation states for visual feedback

The implementation here converts these mechanics to work with Bevy's physics and animation systems.

## Integration Links

The movement system integrates with:
- The model system for animation state changes
- The walkmesh system for navigation constraints
- The input system for player control
- The camera system for proper movement direction
- The triggers system for detecting interaction areas
- The script system for scripted movement sequences 
- [Field README](../README.md)
- [Field Debug README](../debug/README.md)
- [Field Map README](../map/README.md)
- [Field Model README](../model/README.md)
- [Field VM README](../vm/README.md)
