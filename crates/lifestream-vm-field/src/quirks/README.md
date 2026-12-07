# Purpose

- Store compatibility quirks that the field VM detects from script-visible state.
- Keep hardcoded script-memory addresses out of opcode dispatchers.

# Responsibilities

- Detect field-specific exceptions in script execution and memory state.
- Apply VM-owned adjustments and emit typed requests for host-owned effects.
- Retain runtime latches needed to avoid repeating transition-driven behavior.

# Key Files

- [`mod.rs`](./mod.rs) - Module boundary for VM compatibility quirks.
- [`music.rs`](./music.rs) - Field-name gates for music playback dispatch suppression, `MUSIC` request skips, and init-time audio stops.
- [`player_control.rs`](./player_control.rs) - Field `sbwy4_6` first-tick movement-control reset latch and host command.
- [`rain_lines.rs`](./rain_lines.rs) - Bank 5 address `0x83` bit `7` trigger for field rain-line particles.

# Integration Links

- Parent module: [`../README.md`](../README.md)
- Host commands: [`../command/README.md`](../command/README.md)
- Opcode dispatchers: [`../dispatchers/README.md`](../dispatchers/README.md)
