# Purpose

- Provide the common UI toolkit for field, world, menu, battle and debug
  screens: cameras, resources, typed geometry, windows, text and drawing
  methods (`LifestreamUi`).
- Host the dialog windows of field and world scripts (`DialogHost`) and the
  fullscreen fade overlays.

# Responsibilities

- Own the common UI camera, resources, coordinate conversions, and drawing interfaces.
- Provide windows, text, cursors, gauges, and other presentation primitives.
- Run the dialog host and text playback on the fixed tick, and field clocks.
- Animate UI geometry, text effects, and layered fades.
- Apply memory-owned presentation settings without owning menu interaction state.

# System Ordering

The field and world adapters chain the dialog pipeline in their late fixed
phase:

1. `ui_apply_dialog_config` -- move and restyle visible windows after script changes
2. `ui_accept_dialog_requests` -- spawn or reuse the window of each requested slot
3. `ApplyDeferred` -- flush window roots before the advance reads them
4. `ui_advance_dialog_windows` -- grow or shrink windows by one frame and queue closures
5. `ApplyDeferred` -- flush pending text and closure markers
6. `ui_spawn_pending_text` -- lay out text when the window is open
7. `ApplyDeferred` -- flush the text streams
8. `ui_stream_text` -- spawn glyphs as the cursor advances, one frame per tick

In `Update`, `ui_interpolate_dialog_reveal` interpolates the window size, and
the field adapter applies clock requests and clock digits after the fixed
tick that opened the clock window. Only dialog windows open and close with a
reveal; other windows spawn open. The rainbow and flash glyph effects run in
`Update`.

# Key Files

- **[lib.rs](./lib.rs)**: `UiPlugin`, `LifestreamUi`, shared plugin composition,
  required resource loading, and cross-subsystem scheduling.
- **[dialog/](./dialog/README.md)**: `DialogHost` with its slots and fixed
  pipeline, `DialogWindow`, `AskState`, `PendingClose` and the field and
  world text rules.
- **[clock/](./clock/README.md)**: `ClockRequest`, clock content components,
  clock glyph spawning under `UiWindowContentRoot`, and countdown display
  updates for `MM:SS` timer windows. The dialog host opens clock windows at
  full size, so the timer appears without the open animation.
- **[atlas/](./atlas/README.md)**: `UiResourceAtlas`, the central indexed
  texture, palette texture, atlas dimensions, resource-band offsets, and
  palette-row material handles used by text, clock glyphs, cursors, numbers,
  and shop sprites.
- **[atlas sprites](./atlas/README.md)**: `UiAtlasUv`,
  `UiAtlasSprite`, `UiPaletteSprite`, and atlas quad mesh construction for
  indexed UI atlas sprites with bound palette materials.
- **[clip/](./clip/mod.rs)**: `UiClipRect`, the shared clip buffer and the
  mesh-tag system that clips window descendants to a centered rectangle.
- **[color/](./color/mod.rs)**: `UiColorMaterial`, the colored and textured
  quad material used for borders, sprites and rectangles, with window clipping.
- **[geometry/](./geometry/README.md)**: Resolution-specific point, size,
  rectangle, and displacement types plus conversion traits for logical UI
  coordinates.
- **[handles.rs](./handles.rs)**: Typed entity handles for screens, windows,
  text roots, cursors, and mutable color rectangles.
- **[window/](./window/README.md)**: Window identity, state, layout, entity
  construction, runtime operations, drawable surfaces, toolkit methods, and
  display-space background materials.
- **[animation/](./animation/README.md)**: Window phases, real-time
  interpolation, fixed-frame blink effects, and animation completion messages.
- **[gauge/](./gauge/README.md)**: Semantic experience, Limit, HP, and MP gauge
  drawing, real-time full-Limit effects, and framed gauge material rendering.
- **[gradient/](./gradient/README.md)**: Display-space per-corner gradient geometry
  used by window backgrounds and ordered stat-underbar rectangles, with
  blend-disabled opaque output, alpha composition, and additive composition.
- **[text/](./text/README.md)**: Plain, mutable, streamed, and effect-bearing
  bitmap text layout and rendering.
- **[atlas material](./atlas/README.md)**: `UiGlyphMaterial`,
  a 2D material that resolves indexed glyph atlas pixels through a palette
  texture and performs shader-side bilinear filtering after palette lookup.
- **[camera.rs](./camera.rs)**: `UiCamera` marker component plus
  orthographic camera setup for the shared UI render layer, and the
  `UiFrame` rules and frame camera that battle, world map and menu UI use for
  uniform logical pixels in any window. `UiFrame::field` fits the `320x224`
  field view (frame rows `0..224`) instead: scale `min(width / 320, height / 224)`,
  so the field, field movies and field windows fill the window height at 10:7
  or wider and share scale and position. `MenuUiCamera` is the frame camera
  for `UiPlane::Menu`. `FieldUiCamera` is the field frame camera for the
  field UI layers; it covers the window, so field fades fill it. Cameras with `FrameFit::Clip`, such as the menu UI
  camera and the title screen camera, get a viewport that clips their content
  to the frame, so full-screen fills are 320 by 240 and the backdrop keeps the
  rest of the window black. Window content, including streamed
  dialog glyphs, the ASK hand and clock glyphs, takes the render layer of its
  window root, so every part of a window draws on the window's camera.
- **[resources/borders/](./resources/borders/README.md)**: Border piece texture loading and
  9-slice border spawning from high-resolution `btl_win_c_h.tex` source
  pixels.
- **[resources/font/](./resources/font/README.md)**: `GlyphMetrics`, font metric
  loading, and font atlas UV calculation on `GuiResources`.
- **[resources/font_color.rs](./resources/font_color.rs)**: `FontColor`
  mapping for text glyph palette selection.
- **[canvas.rs](./canvas.rs)**: `UiCanvas`, the top-left coordinate
  descriptor used by `LifestreamUi` drawing methods for boot screens and
  overlays without a chrome-bearing window. Canvases may keep content
  unparented or attach it to a caller-owned root.
- **[draw target](./draw/README.md)**: `UiDrawTarget`, the trait that lets
  `LifestreamUi` draw text, labels, rectangles, textured quads, and cursors
  into window surfaces and canvases with the same methods.
- **[lib.rs](./lib.rs)**: `LifestreamUi`, `UiPoint`, and `UiSize` live at
  the UI module root so menu, debug, and overlay callers can import the common
  toolkit vocabulary from one place.
- **[draw/](./draw/README.md)**: Low-level coordinate conversion, solid-quad
  spawning, and cursor-pair helpers. Regular callers should prefer
  `LifestreamUi` methods over spawning primitives by hand.
- **[text/](./text/README.md)**: Text layout, spawning, streaming, and
  visual effects for dialog windows and menu labels. Exposes
  `UiTextStyle`, `TextKerning`, and `spawn_ui_text` for draw helpers and
  specialized UI systems.
- **[resources/](./resources/README.md)**: `GuiResources`,
  `WindowBinResource`, `CursorResource`, battle-window atlas source texture
  loading, `ClockResource` metadata loading, and menu portrait image loading
  from VFS menu assets.
- **[text/layout/](./text/layout/README.md)**: Text layout engine. Converts
  resolved `Vec<Character>` into a flat `Vec<StreamAction>` for dialog
  streaming and exposes plain glyph-run layout for non-dialog screens.
  `TextKerning` selects whether glyph quad width and cursor advance use the
  metric width or metric width plus `1.0` logical UI pixel. Glyph positions
  and control codes (waits, clear, scroll) are interleaved so the streamer
  processes everything in order. Handles word-wrap, tabs, newlines, automatic
  page scrolls, and color changes.
- **[text/stream/](./text/stream/README.md)**: Just-in-time glyph spawning.
  `PendingText` buffers text until the window opens. `TextStream`
  walks the `StreamAction` list with a single cursor, spawning glyphs
  and executing control actions in order. `TextSpeed` resource
  stores the credit-based speed parameters (`chars_per_tick` and
  `cost_per_char`) derived from the game's global speed setting.
  Holding the permission-gated confirm button accelerates a per-window `scroll_speed`
  variable that grants bonus credits per tick and drives explicit
  scroll-out control codes. Handles confirm input (space key) for
  advancing wait-for-input pauses and closing interactable windows when
  text is done. Confirm input is ignored while the window is closing.
  Non-interactable windows skip confirm waits and stay open until an
  script closes them.
  Automatic page scrolls animate existing glyphs upward through a clipped
  text viewport before streaming continues.
- **[text/effects.rs](./text/effects.rs)**: Rainbow color cycling and
  flash blink systems. `RainbowGlyph` rotates through 8 font color
  materials. `FlashGlyph` toggles visibility on a 4-frame cycle.
- **[fade/](./fade/README.md)**: Fullscreen fade overlays. One overlay
  per supported `FadeLayer` drawing through a custom 2D material on the
  field UI or menu UI camera, with fixed-frame request and completion handling.

# Integration Links

- **[../README.md](../../lifestream-render/src/README.md)**: Source tree overview for the
  `lifestream` crate.
- **[../layer.rs](../../lifestream-render/src/layer.rs)**: Render layer definitions including
  the `Ui` layer.
- **[field script host UI](../../lifestream-field/src/vm/host/ui.rs)**: Applies
  field window commands to `DialogHost`.
- **[field UI adapter](../../lifestream-field/src/ui/mod.rs)**: Runs the
  dialog pipeline for fields and reports closures to the field VM.
- **[world UI adapter](../../lifestream-worldmap/src/ui.rs)**: Runs the
  dialog pipeline for world scenes.
