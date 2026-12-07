# Purpose

- Own script bank access, persistent clocks, and field-host runtime values.

# Responsibilities

- Validate bank identities and centralize literal-bank and signed-width handling.
- Reset temporary field variables on transitions without replacing persistent memory.
- Store disc selection, previous-map identity, and battle outcome for host and script consumers.
- Advance game clocks while retaining fractional accumulator bytes for serialization.

# Key Files

- [bank.rs](./bank.rs): Bank identities and width-aware reads and writes.
- [runtime.rs](./runtime.rs): Disc selection, field resets, previous-map identity, and battle outcome.
- [clock.rs](./clock.rs): Persistent game-clock reset and advancement.
- [countdown.rs](./countdown.rs): Countdown timer bytes in bank 1.
- [variables.rs](./variables.rs): Named script variables that engine systems read and write.
- [minigame.rs](./minigame.rs): Bike minigame course selection and results.

# Integration Links

- [Memory source overview](../README.md)
- [Persistent snapshots](../persistence/README.md)
- [Field party](../party/README.md)
