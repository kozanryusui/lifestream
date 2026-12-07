# Purpose

- Render fullscreen fade overlays for each supported game context
  and coverage range without coupling fade rendering to any context.
- Mirror FF7's `FADE` / `NFADE` semantics: timed alpha and additive
  ramps with channel inversion variants, instant clear and
  instant-black profiles, and per-context completion signaling.

# Responsibilities

- Own independent fade layers for field effects and engine transitions.
- Sample fade color and progress and render overlays at their assigned depths.
- Sample fades between fixed ticks; the layer owners report completion in fixed-frame order,
  tagged with the `FadeOwner` of the fade so each requester waits only for its own fades.

# Render Order

Field fades draw through the field UI camera and cover the field rectangle,
which the field sets as the overlay region; outside a field they fill the window.
The menu fade fills the 320 by 240 frame through the menu UI camera, whose
viewport is the frame. The semantic
[`UiPlane`](../../../lifestream-render/src/layer.rs) and z band assigned to each [`FadeLayer`](./mod.rs)
select the camera and the depth inside that camera pass. [`FadeLayer::FieldVm`](./mod.rs)
uses `UiPlane::Field` at `SCRIPT_FADE_Z` so VM fades cover field
content without covering dialog and clock windows.
[`FadeLayer::FieldOverlay`](./mod.rs) uses `UiPlane::Field` at
`OVERLAY_FADE_Z` so map transitions and menu
entry transitions cover field windows too. [`FadeLayer::MenuOverlay`](./mod.rs)
uses `UiPlane::Menu` at `MENU_FADE_Z` so menu exit and entry
fades cover menu UI while the field remains hidden by the field overlay.
The menu fade uses logical depth 500, above party-window titles and prompts
whose depth bands extend beyond 400.

# Key Files

- **[mod.rs](./mod.rs)**: `FadePlugin`, `FadeLayer`, `FadeOwner`, `FadeMessage`,
  `FadeRequestMessage`, `FadeCompletionMessage` and the `FadeSystems`
  sets. Map-transition and field-load fade-in requests have their own
  variants so script-owned fades, engine load fade-ins, and completed
  fade-outs use separate automatic fade gates. The field and menu crates
  apply the requests of their layers and advance them by a 30 Hz frame per
  fixed tick.
- **[state.rs](./state.rs)**: `FadeColor`, `FadeRequest`,
  the imported `contracts::FadeProfile`, `TimedFadeKind`, and the
  `FadeState` machine that resolves an FF7-style fade into per-frame
  primary and modulation samples. The state machine keeps visual progress
  separate from fixed-frame completion finalization. It also keeps the
  overlay's logical RGB so chained `NFade*` requests lerp from the
  previously held color.
  Type 1 and type 2 midrange color fades set a modulation selector that
  later type 1 and type 2 fades keep using until cleanup, field-load
  reset, or a solid-black type 1/2 request. The selected path uses the
  background modulation formula as a field-scene multiply overlay.
  The modulation sample is stored separately from the primary alpha or
  additive overlay because solid-black type 1/2 fades clear the selector
  for branch selection but leave the existing scene modulation visible
  while the black alpha quad ramps in. Field `tin_3`, entity 14
  (`"ballet"`), script 7 relies on this when the black type-2 fade at
  offset `0x05c9` starts over the red/pink alert modulation.
  Types 5 and 6 submit progress-scaled RGB on the additive pipeline.
  Types 9 and 10 submit fixed RGB on the additive pipeline while their
  progress counter still controls fade completion.
  For type 12 (`NFadeMultiply`), Lifestream reproduces the PSX
  renderer by submitting `(1 - R, 1 - G, 1 - B)` on a multiply
  pipeline. The PC port's renderer for this type is broken (it packs
  only the lerped red channel into the alpha slot of a black alpha
  quad, discarding green and blue), so Lifestream uses the PSX
  behavior that scripts appear to be authored against.
- **[material.rs](./material.rs)**: `FadeOverlayMaterial`, a custom
  `Material2d` whose `specialize` hook switches the pipeline blend
  state between standard alpha, additive, and multiply operations.
- **[overlay.rs](./overlay.rs)**: `FadeOverlay` component, fullscreen
  quad spawn helper, semantic z assignment, and the per-frame system that
  samples each fade between fixed ticks and pushes its primary and
  modulation samples into material handles. The multiply quad renders below the alpha/additive quad inside
  the same fade layer so type 1/2 scene modulation remains visible under
  later black alpha fades.
- **[fade_overlay.wesl](./fade_overlay.wesl)**: Vertex and fragment
  stages. The vertex stage maps the 2x2 overlay mesh onto the overlay
  region in NDC, which is the whole camera viewport by default. The entity
  transform z supplies both the transparent 2D sort key and projected depth.
  A fixed clip-space depth of zero would fail the reversed-depth comparison
  wherever opaque UI meshes have written nearer depth. The fragment stage emits
  the uniform color; the blend mode comes from the pipeline.

# Integration Links

- **[../README.md](../README.md)**: UI module overview.
- **[Field fade owner](../../../lifestream-field/src/ui/fade.rs)**:
  Applies field layer requests, advances the field layers and reports
  completion to the field VM.
- **[Field VM host](../../../lifestream-field/src/vm/host/mod.rs)**:
  Converts script fade commands into `FadeMessage`.
- **[Menu fade owner](../../../lifestream-menu/src/fade.rs)**:
  Applies and advances the menu overlay.
- **[Field fade quirks](../../../lifestream-field/src/quirks/fade.rs)**:
  Field-local fade cancellation predicates consumed by the field fade
  layer.
