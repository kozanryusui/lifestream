# Purpose

- Own game-menu transition flow between field or world gameplay and menu UI.
- Keep menu requests outside field VM action dispatch after the request has been typed.
- Preserve gameplay scene state while modal menu flows run.
- Use `GameMenuState` as the scheduling authority for transition, name-entry, shop, and party-menu systems.

# Responsibilities

- Own screen transitions and publish gameplay pause and completion requests.
- Route physical and tutorial input to the active screen.
- Host party, scripted, tutorial, save-browser, graphics-options and plugin option-list sessions.
- Coordinate screen cleanup and common presentation resources.

# Key Files

- [save_host.rs](./save_host.rs): script-requested Save pause, fade, and completion lifecycle.
- [save_browser/](./save_browser/README.md): Continue file selection, saved previews, scrolling, feedback, and gameplay handoff.
- [feedback.rs](./feedback.rs): 60 Hz message opening, dwell, dismissal, and closing clocks.
- [mod.rs](lib.rs) registers menu scheduling and screen hosts for field requests.
- [`state.rs`](./state.rs), [`request.rs`](./request.rs), and [`transition.rs`](./transition.rs) - Accepted lifecycle types, request handling, and fixed-frame advancement.
- [host.rs](host.rs) defines menu requests, completion and reveal feedback, and scheduling sets.
- [title/](./title/README.md) and [game_over.rs](./game_over.rs) - Title screen and game over screen.
- [options/](./options/README.md) - Graphics options opened from the title and from Config.
- [`option_list/`](./option_list/mod.rs) - Data-driven option pages that plugins open, with [`text_entry.rs`](./text_entry.rs) for their text rows.
- [`fade.rs`](./fade.rs), [`mount.rs`](./mount.rs), and [`close.rs`](./close.rs) - Shared fade requests, scripted screen construction, and party closure.
- [`name_entry/`](./name_entry/README.md) - Character name-entry state, layout, rendering, input, and commit behavior.
- [`shop/`](./shop/README.md) - Shop data, state machine, transactions, layout, rendering, and input behavior.
- [`party/`](./party/README.md) - Party top-menu geometry, authoritative rendering, selector state, Order mutations, and uncapped animation/input.
- [`widgets/`](./widgets/README.md) - Character-state summary presentation shared by party-menu screens.

# Integration Links

- Parent source overview: [`../README.md`](README.md)
- Application menu adapter: [integration/menu](../../../lifestream/src/integration/menu/mod.rs)
- World menu eligibility: [world/menu](../../lifestream-worldmap/src/menu.rs)
- Field state owner: [`../field/README.md`](../../lifestream-field/src/README.md)
- Field VM UI dispatcher: [`../field/vm/action/ui.rs`](../../lifestream-field/src/vm/host/ui.rs)
- UI fade overlays: [`../ui/fade/README.md`](../../lifestream-ui/src/fade/README.md)
- UI toolkit types: [`../ui/README.md`](../../lifestream-ui/src/README.md)
- Shared memory helpers: [`../../../state/src/README.md`](../../lifestream-state/src/README.md)
