# Purpose

- Render the title screen that the scene director starts.
- Own the background, the `NEW GAME`, `NEW GAME+`, `Continue` and `Options` choices, and the hand cursor.
- Request the main-screen music and confirmation sound through the shared audio backend.
- Use a dedicated orthographic camera and render layer separate from dialog UI, clipped to the uniformly scaled 320 by 240 frame with black outside.

# Responsibilities

Normal boot reaches these choices after a press dismisses the
[attract sequence](../../../lifestream-credits/src/README.md). `--skip-intro`
opens them immediately. Returns from gameplay or ending credits also open
the choices without replaying attract.

- Own title artwork, music, choices, and input.
- Start New Game from the initialized memory template.
- Host Continue and New Game+ through the save browser and restore title state after cancellation. `Options` opens the graphics options above the title, which skips its input until they close. When a save qualifies, `right` and `left` on the `NEW GAME` row switch it to `NEW GAME+` and back; New Game+ starts the new game with the carried categories. The cursor starts on `Continue`; scripted runs with `--skip-intro` reach the save browser with a single `ok` press after the title appears, and an `up` or `down` press moves the cursor to `NEW GAME`.
- Start the first field through a `FieldEntry` request and hand off to field gameplay after successful loading.

# Key Files

- [continue_flow.rs](./continue_flow.rs): browser host, camera handoff, return fade, and New Game+ start.
- [`mod.rs`](./mod.rs) - Registers `MainScreenPlugin`, owns `TitlePhase`, and wires the schedule.
- [`state.rs`](./state.rs) - Handles loading, unloading, and `NEW GAME` transition into the initial field.
- [`menu.rs`](./menu.rs) - Defines menu entries and spawns their text roots and hand cursor with selection metadata through a shared UI canvas and `LifestreamUi`.
- [`input.rs`](./input.rs) - Handles cursor movement, semantic confirm input, selection messages, and confirmation sound playback.
- [`audio.rs`](./audio.rs) - Starts the main-screen music track during loading.
- [`background.rs`](./background.rs) - Loads `buster.tex` and spawns the cropped background quad.
- [`camera.rs`](./camera.rs) - Defines the main-screen camera, render layer, and `320x240` logical viewport clipped to the window frame through `FrameClip`.

# Integration Links

- Parent source overview: [`../README.md`](../README.md)
- Graphics options: [`../options/README.md`](../options/README.md)
- Menu labels: [`../../../lifestream-localization/src/README.md`](../../../lifestream-localization/src/README.md)
- Scene director: [`../../../lifestream/src/director.rs`](../../../../lifestream/src/director.rs)
- Save startup flow: [`../save/README.md`](../../../../lifestream/src/save/README.md)
- UI font resources: [`../ui/resources/font.rs`](../../../lifestream-ui/src/resources/font/mod.rs)
- UI atlas resources: [`../ui/atlas.rs`](../../../lifestream-ui/src/atlas/mod.rs)
- UI text spawning: [`../ui/text/README.md`](../../../lifestream-ui/src/text/README.md)
- UI canvases: [`../ui/canvas.rs`](../../../lifestream-ui/src/canvas.rs)
- UI toolkit types: [`../ui/README.md`](../../../lifestream-ui/src/README.md)
- Formats text encoding: [`../../../formats/src/common/text`](../../../lifestream-formats/src/common/text/mod.rs)
- UI cursor resources: [`../ui/resources/README.md`](../../../lifestream-ui/src/resources/README.md)
- VFS integration: [`../vfs/README.md`](../../../lifestream-app/src/vfs/README.md)
