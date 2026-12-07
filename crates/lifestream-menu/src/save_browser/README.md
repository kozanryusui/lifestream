# Purpose

- Browse native PC save containers for Continue, New Game+ and gameplay Save.

# Responsibilities

- Provide file and slot browsing for Continue, New Game+, Save, and scripted demonstrations. New Game+ lists only qualifying slots.
- Present saved previews without changing live gameplay memory.
- Own selection, scrolling, confirmations, the New Game+ carry-over window, and error feedback.
- Delegate loading and publication to the save service.
- Report cancellation or successful handoff to the host lifecycle.

# Key Files

- [saving.rs](./saving.rs): Save host entry, activation, cleanup, and write completion.
- [confirmation.rs](./confirmation.rs): Yes/No input, write requests, and prompt rendering.
- [carry_over.rs](./carry_over.rs): New Game+ category toggles and window rendering.
- [mod.rs](./mod.rs): registration, opening, and host outcomes.
- [state.rs](./state.rs): phases, decoded container, preview cache, and bounded navigation.
- [input.rs](./input.rs): semantic navigation and confirmation.
- [files.rs](./files.rs): file-read requests, preview interpretation, and New Game+ slot filtering.
- [update.rs](./update.rs): scrolling, fades, feedback timing, and load outcomes.
- [render.rs](./render.rs): headers, colors, and screen ownership.
- [grid.rs](./grid.rs): file-grid geometry and availability colors.
- [preview.rs](./preview.rs), [row.rs](./row.rs): clipped lists and saved row contents.
- [message.rs](./message.rs): transient error geometry.

# Integration Links

- [Menu ownership](../README.md)
- [Title host](../title/README.md)
- [Storage and activation](../../../../lifestream/src/save/README.md)
- [Drawing and clipping](../../../lifestream-ui/src/draw/README.md)
