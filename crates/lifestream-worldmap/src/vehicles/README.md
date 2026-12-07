# Purpose

Own world vehicle control, checked rider placement, and aircraft flight state.
Scripts decide when boarding and story transitions are eligible. The accepted
world scene owns physical positions and fixed tick motion.

# Responsibilities

- Select movement and terrain rules for Buggy, Tiny Bronco, Highwind, and Submarine.
- Retain the playable rider while a vehicle has control.
- Validate dismount and landing positions before changing control.
- Advance aircraft flight and submarine family changes on fixed world ticks.
- Derive vehicle display tilt without changing physical collision.

# Key Files

- [ground.rs](ground.rs) defines typed vehicle movement rules.
- [boarding.rs](boarding.rs) transfers control; [restore.rs](restore.rs) reconnects saved control at scene entry.
- [dismount.rs](dismount.rs) checks adjacent rider placement.
- [flight](flight/mod.rs) owns takeoff, flight, and landing phases.
- [submarine](submarine/mod.rs) owns dive, surface, and underwater motion.
- [presentation.rs](presentation.rs) derives model display angles.

# Integration Links

- [World guide](../README.md)
- [Physical simulation](../session/mod.rs)
- [Terrain resolver](../movement/mod.rs)
- [World VM host](../vm/mod.rs)
