# Purpose

- Implement the player-opened party menu session while the field scene is paused.

# Responsibilities

- Own the party-menu session, command selection, and active submenu.
- Coordinate panel animations, internal transitions, and input readiness.
- Route player and tutorial input through the same screen handlers.
- Present game-owned state and delegate authoritative changes to game transactions.
- Clean up screens and report session closure to the parent lifecycle.

# Key Files

- [save.rs](./save.rs): native Save browser host and party transition anchors.
- [outcome.rs](./outcome.rs): typed action results and host requests.
- [presentation.rs](./presentation.rs): party snapshots for active screen presentation.
- [region.rs](./region.rs): screen-owned drawing regions keyed by presentation inputs.
- [layers.rs](./layers.rs): named content planes independent of title-window depth.
- [../feedback.rs](../feedback.rs): message opening, dismissal, and closing timing.
- [quit.rs](./quit.rs) and [quit_icon.rs](./quit_icon.rs): modal exit confirmation and warning geometry.
- [item/](./item/README.md): item use, Arrange, Key Items, and field-resumption requests.
- [magic/](./magic/README.md): Magic, Summon, Enemy Skill, target selection, and menu spell casting.
- [status/](./status/README.md): statistics, commands, equipment, and affinity inspection.
- [`mod.rs`](./mod.rs): plugin registration, update ordering set, and close-completion message.
- [`command.rs`](./command.rs): command order, labels, and row placement.
- [`context.rs`](./context.rs): typed active-screen projections with input gating.
- [`layout.rs`](./layout.rs): native `640x480` menu geometry and slide duration.
- [`render.rs`](./render.rs): screen and window ownership.
- [`mounted.rs`](./mounted.rs): active-screen UI ownership and Main window, content, cursor, and transition-label handles.
- [`rows.rs`](./rows.rs) and [`character.rs`](./character.rs): authoritative party portrait and screen-specific experience and Limit gauge drawing.
- [`game/`](../../../lifestream-app/src/game/README.md): persistent memory and catalog-aware transactions that commit derived vitals.
- [`overview.rs`](./overview.rs): command, time, gil, and location drawing.
- [`panel_animation.rs`](./panel_animation.rs): four-panel slide attachment.
- [`state.rs`](./state.rs): session transitions, retained Main selection, and active-screen state.
- [`input.rs`](./input.rs): uncapped input, sounds, and Order mutations.
- [`helpers.rs`](./helpers.rs): selector wrapping and occupied-party cycling.
- [`cursor.rs`](./cursor.rs): cursor positions, visibility, and real-time blinking.
- [`lifecycle.rs`](./lifecycle.rs): opening and closing animation completion handling.
- [`transition.rs`](./transition.rs): host overlay progression and input gating.
- [`mount.rs`](./mount.rs): destination construction and inbound transitions; each screen owns its `unmount` operation.
- [`transition_command.rs`](./transition_command.rs): selected command-label motion and transition-time label visibility.
- [`transition_overlay.rs`](./transition_overlay.rs): black-overlay and command-window transition animation setup.
- [`equip/`](./equip/README.md): high-resolution Equip submenu implementation.
- [`materia/`](./materia/README.md): Materia, Check, Arrange, Trash, and Exchange submenu implementation.
- [`limit/`](./limit/README.md): Limit Set, Check, confirmation, and timed feedback.

# Integration Links

- Parent menu lifecycle: [`../mod.rs`](mod.rs)
- UI framework: [`../../ui/README.md`](../../../lifestream-ui/src/README.md)
- Shared menu widgets: [`../widgets/README.md`](../widgets/README.md)
- UI window subsystem: [`../../ui/window/README.md`](../../../lifestream-ui/src/window/README.md)
- Memory domain: [`../../../../state/src/README.md`](../../../lifestream-state/src/README.md)
