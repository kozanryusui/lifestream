# Purpose

- Implement the Limit submenu within the paused party-menu session.

# Responsibilities

- Present learned Limit attacks, descriptions, and character progression.
- Own Set, Check, confirmation, and feedback interaction.
- Commit accepted level changes through memory and coordinate transitions with the party host.

# Key Files

- [`mod.rs`](./mod.rs) - Update registration and screen exports.
- [`state.rs`](./state.rs) - Transient selectors and message lifetime.
- [`input.rs`](./input.rs) - Navigation, party cycling, and parent transitions.
- [`actions.rs`](./actions.rs) - Confirm/Cancel decisions and checked memory commits.
- [`render.rs`](./render.rs) - Window ownership, attack names, and descriptions.
- [`layout.rs`](./layout.rs) - Window rectangles and level-cursor geometry.
- [`header.rs`](./header.rs) - Character summary, portrait, and Limit gauge.
- [`cursor.rs`](./cursor.rs) - Active and blinking retained-command hands.
- [`confirmation.rs`](./confirmation.rs) - Warning text and Yes/No rows.
- [`message.rs`](./message.rs) - Timed feedback geometry and dismissal gate.

# Integration Links

- Parent session: [`../README.md`](../README.md).
- Limit transaction: [`memory/limit.rs`](../../../../lifestream-state/src/character/limit.rs).
- Attack catalog: [`catalog/limit.rs`](../../../../lifestream-state/src/catalog/limit.rs).
