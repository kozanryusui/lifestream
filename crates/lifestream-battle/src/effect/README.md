# Purpose

Actions with no effect selector use actor-owned result cues and completion.
Indexed selectors load their definitions and assets through the effect runtime.

This directory owns the effect engine: fixed execution, dispatch from action
effect keys and presentation asset conversion. The definitions live in
the [effect definitions](../../../lifestream-battle-visuals/src/README.md) crate, which
builds against [authoring.rs](../authoring.rs).
Actor and result presentation supply requests and invocation bindings.

# Responsibilities

- Load script-declared assets at runtime and bind named entries to behaviors.
- Run behavior tick code on the 30 Hz fixed clock and bind the operations it starts.
- Execute model streams, mesh clips, sprites, particles, trails, lines, points and polygons, submit sounds and reveal results.
- Retain root return, visual drainage and audio drainage through scoped ECS ownership.

# Key Files

- [behavior.rs](behavior.rs) defines `EffectBehavior`, branch handles, timelines and timing helpers.
- [recipe/mod.rs](recipe/mod.rs) defines anchors, recipes and result slots.
- [recipe/operation.rs](recipe/operation.rs) defines `EffectOperation` and its numeric checks.
- [schema.rs](schema.rs) defines scripts, named entries and loaded definitions.
- [runtime/cursor.rs](runtime/cursor.rs) calls behaviors on the invocation clock and collects their operations.
- [runtime/invocation/mod.rs](runtime/invocation/mod.rs) binds operations to assets and placement, submits presentation work and cancels failed effects.
- [runtime/invocation/anchors.rs](runtime/invocation/anchors.rs) samples invocation placement, actor points and saved anchor slots. Indexed action effects place the invocation at the target-mask center ([dispatch/binding.rs](dispatch/binding.rs)): the midpoint of the targets' native placement X and Z ranges at native Y 0.
- [runtime/binding.rs](runtime/binding.rs) binds placement and action occurrence authority.
- [runtime/result.rs](runtime/result.rs) holds action continuation, forwards failures and retires action-bound owners.
- [runtime/completion.rs](runtime/completion.rs) latches return and drainage until caller teardown.
- [runtime/deadline.rs](runtime/deadline.rs) bounds invocation lifetimes and force-completes stalled effects with a warning.
- [lock.rs](lock.rs) holds battle timers and refuses recipient confirmation for `EffectOperation::LockBattle` leases; `LockSelection` leases leave the timers running.
- [marker.rs](marker.rs) presents screen markers; [mesh/mod.rs](mesh/mod.rs), [particle/mod.rs](particle/mod.rs), [trail/mod.rs](trail/mod.rs), [line/mod.rs](line/mod.rs), [polygon/mod.rs](polygon/mod.rs), [lightning/mod.rs](lightning/mod.rs), [capture/mod.rs](capture/mod.rs) and [sprite/sequence.rs](sprite/sequence.rs) own the finite visual controllers.
- [recipe/quad_trail.rs](recipe/quad_trail.rs) defines quad trails whose definition builders rebuild textured or untextured quads from a per-frame anchor sample history; [trail/quads.rs](trail/quads.rs) samples, rebuilds and writes them once per battle frame.
- [recipe/line.rs](recipe/line.rs) defines pixel-width line pools: endpoint samples or seeking segments in anchor, camera-facing or span space; [line/mod.rs](line/mod.rs) ages them and draws constant-width quads.
- [recipe/point.rs](recipe/point.rs) defines constant-size screen point pools under particle motion, fields and retirement bounds; [point.rs](point.rs) moves them and draws flat squares or corner triangles.
- [recipe/shard.rs](recipe/shard.rs) defines shard pools of actor-posed joint mesh faces; [shard.rs](shard.rs) updates them through their path and rewrites their meshes once per battle frame.
- [recipe/polygon.rs](recipe/polygon.rs) defines untextured triangle and quad pools with per-corner color, screen offsets and an optional fixed view distance; [polygon/mod.rs](polygon/mod.rs) ages them and draws Gouraud-shaded triangles.
- [recipe/screen_layer.rs](recipe/screen_layer.rs) defines screen layers: textured or flat quads in logical viewport pixels per battle frame, placed as given, scrolled by view angles or with projected rows; [screen_layer.rs](screen_layer.rs) draws them in the battle background pass, ordered by raw screen depth with backdrop meshes.
- [asset/script/mod.rs](asset/script/mod.rs) declares asset sources; [asset/mesh/mod.rs](asset/mesh/mod.rs) and [asset/sprite/mod.rs](asset/sprite/mod.rs) convert them.
- [dispatch/mod.rs](dispatch/mod.rs) loads indexed definitions for action effect keys and starts their invocations.
- [asset/table.rs](asset/table.rs) declares the typed mesh, sprite and position tables and their macros.
- [geometry/clip.rs](geometry/clip.rs) reveals source faces against a shape-weight limit; [mesh/point.rs](mesh/point.rs) places mesh clips in model point frames.
- [common/impacts/mod.rs](common/impacts/mod.rs) and [common/appearance/mod.rs](common/appearance/mod.rs) own the common impacts and casting appearances.
- [control/mod.rs](control/mod.rs) receives actor effect requests and owns continuation holds.

# Integration Links

- [Battle guide](../README.md)
- [Effect definitions](../../../lifestream-battle-visuals/src/README.md)
- [Impact adapter](../presentation/impact/timeline.rs) selects common entries and releases cosmetic owners after drainage.
- [Battle inspector](../mechanics/inspect/mod.rs) plays indexed effects through the production runtime.
- [Arena fades](../arena/fade.rs) and [actor fades](../actor/appearance/fade.rs) own the effect leases that darken or tint the arena and actors, hide the stage sky and replace the stage with a backdrop.

## Writing effects

An effect is an `EffectScript`: a name, its asset sources and named entries.
Each entry holds a static behavior value that the runtime clones for every
invocation. The behavior's `tick` runs once per unpaused fixed tick from age
zero and returns `Flow::Return` when its root flow ends (`Flow::until(done)`
selects it from a condition); visual and audio tails continue under the
invocation owner.

Definitions live in `lifestream-battle-visuals` and import these types from
[`lifestream_battle::authoring`](../authoring.rs). A new operation, recipe or
asset type that definitions name must be `pub`, with `pub` fields and
constructors, and reachable through that module; runtime items stay `pub(crate)`.

Asset sources and blended recipes declare the original's blend mode as an
`EffectBlend` (descriptor meshes as a `MeshBlend`), never a Bevy `AlphaMode`.
Read the mode from the element's descriptor flags (low three bits) or, for
packets, from the stream they route to; [asset/blend.rs](asset/blend.rs)
derives the material. The original fades by scaling RGB, so the declared
blend decides whether a fade disappears (additive) or turns black.

`tick` starts operations through branch handles from `EffectContext::branch`.
A branch selects the result recipient and emitter body index that bind the
operation. Operations bind in start order after `tick` returns, so later
operations in a tick see the slots, fields and models that earlier ones publish.
`Branch::start_all` starts a list of operations in order. Diagnostics report
the source line that started an operation.

- Declare recipes as constants and use struct update syntax over `DEFAULT`
  values and constructors such as `MeshRecipe::DEFAULT`, `EffectAnchor::frame`
  and `SoundRecipe::center`. Recipes with owned data cannot use a constructor
  call as a constant's update base; start from the `DEFAULT` constant instead.
- Use `births` for interval emitters and `EffectContext::recipient_ages` and
  `recipients_done` for staggered recipient branches.
- Draw the original's line packets with `EffectOperation::Lines`: compute
  each segment's endpoints and raw colors (`byte / 255`) per battle frame at
  birth and start a frame's births as one pool. `PIXEL_LINE_WIDTH` matches the
  original's one-window-pixel lines.
- Draw the original's history ribbons, sheets and tubes with
  `EffectOperation::QuadTrail`: name the anchors to sample once per battle
  frame and implement `QuadTrailBuilder` with the original's window, section
  and color rules. `TrailQuad::strip` joins two sections; `ramp_step` and
  `mix_raw` reproduce the stepped `0x1000 / n` color ramps;
  `QuadTrailFrame::view` gives the fixed-clock camera pose for the
  original's depth rejection of single quads. Keep
  `EffectOperation::Trail` for plain interpolated ribbons.
- Draw the original's screen point packets (rectangles `0x60/0x62`, dots
  `0x68/0x6a`) with `EffectOperation::Points`: sample each point's offset,
  velocity and per-frame colors at birth; `PointShape` sets the size in
  logical pixels (half the packet's window pixels) and `PointMotion` reuses
  the particle integrators and an optional field slot.
- Draw the original's untextured triangle and quad packets with
  `EffectOperation::Polygons`: compute each polygon's corners per battle
  frame at birth. A corner is a point in the anchor's axes or in camera axes
  (`PolygonSpace::Facing`) plus a logical-pixel screen offset (Y down) that
  keeps the point's depth; `PolygonRecipe::distance` moves every corner to a
  fixed view distance, as the original's screen packets do.
  `PolygonSpace::View` places corners in the rendered camera's local space,
  so screen-coordinate packets in front of the scene keep their screen
  positions while the camera moves. Quads use the original's strip order:
  triangles `0, 1, 2` and `1, 3, 2`.
- Use `PointSelection::SourceAttachment` when the original reads a
  recipient's model point through the acting actor's point selector.
- Draw the original's screen packets behind the stage and every model with
  `EffectOperation::ScreenLayer`: compute each battle frame's quads in
  logical viewport pixels at birth and give the raw screen depth. Camera-local
  meshes at a forced screen depth use `MeshMotion::Backdrop`, optionally with
  their own projection center and focal length.
- Draw the stage's ground shadow below a moving object with an
  `EffectAsset::Shadow` mesh: black with vertex alpha `0x60` (`0xff` at the
  center), alpha-blended and unlit; the recipe supplies placement and scale.
- Keep ground-level effect geometry (shadows, ground strips, ground polygons)
  at the original's native Y 0 without a lift. The stage draws 10 native units
  lower, as in the original, so this geometry passes the depth test.
- Frame headings follow the original's center yaw: with the `(x, -y, -z)`
  conversion, frame-local Bevy +Z is native -Z. Check which way the
  original's native +Z points before choosing the frame heading (Hades needs
  a frame that faces away from the caster).
- Bend a tessellated quad's row boundaries along X with `QuadWave::Strip`;
  `MeshSample::shape` scales the amplitude and `MeshSample::phase` sets the
  top boundary's phase. `QuadWave::StripRows` also places the row boundaries
  at listed height fractions, for rows of unequal texel height.
- `EffectOperation::Pan` turns the scene about the eye in camera axes, as a
  view-space rotation applied after the camera program.
- Break meshes apart with `EffectOperation::Fragments`. `FragmentFloor`
  lands or bounces faces, `SpinOrder` selects the turn order and
  `FragmentFade::Additive` draws additively with an intensity curve;
  `FragmentFade::Switched` turns additive at a recipe age. The original fades
  pieces by scaling RGB toward black, which reads as a fade-out only while
  they draw additively. When the
  original moves its polygons by rules the fields cannot express (keyed
  release delays, group transforms, per-record state), implement
  `FragmentPath` with a static value: it receives every face centroid and
  returns each face's poses in mesh-local axes. `FragmentRecipe::scale`
  scales the faces and their poses about the snapshot origin, for geometry
  that the original sizes per recipient.
- Switch a fragment face between the original's opaque and semitransparent
  packets (such as commands `0x24/0x26` and `0x2c/0x2e`) by implementing
  `FragmentPath::draws`: each pose carries a `FragmentBlend`, and the face
  draws additively on `FragmentBlend::Additive` frames and with the split's
  material blend on the others. Mix the fading packet RGB with
  `FragmentPose::darkness`.
- Hide an auxiliary model, or its textured polygon groups by ordinal, over
  model ages with `ModelRecipe::hidden`; hold its motion frame with
  `ModelRecipe::frozen`. Model points keep publishing while hidden.
- Attach a mesh to a model point with `MeshMotion::Point`: `PointTracking::Live`
  follows the point frame, `PointTracking::Birth` keeps the birth frame
  (afterimages). Joint frames use Bevy-converted axes, so native point-local
  offsets convert to `(x, -y, -z) * 0.01`.
- Select the original's alternate mesh material (selector `0x21`) with
  `MeshRecipe::alternate`: on the listed clip ages the parts sample the
  alternate image and draw flat-shaded copies of their triangles.
- Give a mesh sample a full linear map with `MeshSample::linear` when the
  original's basis shears (columns normalized separately); it acts on
  mesh-local axes before the sample transform.
- Replay shape recurrences that read the mesh's previous mutable positions
  with `MeshMorph::Computed`: a function derives the shapes from the archive
  positions at load and shape weights select them.
- Cycle palette colors, as the original's palette writes on every frame do,
  with `SpriteSource::cycle`: the bank binds a palette key per rotation step
  and each one-frame birth selects the key of its frame.
- Commit a recipient that the original releases without a visual event with
  `EffectOperation::ReleaseRecipient`: no presentation, and recipients that
  the action removes (`EffectOutcome::removed`) leave the display on delivery.
- Break an actor's posed body into faces with `EffectOperation::Shards`: an
  `EffectAsset::Joints` source loads the joint meshes of a direct
  `ENEMYnnn.DAT` container, the pool poses them with the model points of the
  actor with the given original index and a `ShardPath` changes each face's
  native centroid, corners and white mix before every draw.
  `StageSelection::Index` and `FadeActors::Index` select an actor by its
  original index, as effects that address actor slots directly do.
- Draw the original's common RGB screen overlay with a per-frame color
  through `EffectOperation::ScreenColors`: list the normalized additive color
  of each battle frame; paused frames hold the color.
- Raise the original's terminal white overlay with
  `EffectOperation::ScreenWhiteout`: it holds on the scene root until the
  battle ends. Fade the music with `EffectOperation::MusicVolume`.
- Present battle state that outlives the effect with `EffectOperation::GrowActors`
  (a persistent model scale step per frame that composes with Small) and
  `EffectOperation::ActorVisibility` with `ActorVisibility::Vanish` (the actor
  stream's disappear fade with an explicit duration, owned by the action
  scope). `StageSelection::Others` selects a group without the source. Give
  the vanish a lease cap when the effect fades the actors in again itself: the
  lease keeps them vanished until `ActorVisibility::AppearLeased` fades them
  in, and shows them at once when the effect is canceled first (summon start
  and party restoration in `crates/lifestream-battle-visuals/src/summon/mod.rs`).
- Mirror a common impact row, as the standard actor visual code bit `0x100`
  does, with `ActorVisual::Impact { mirror: true, .. }`.
- Draw surfaces that the original recomputes on every update with
  `EffectAsset::Frames`: a build function returns textured quads and each
  frame's vertex positions and colors; the sample's shape weight selects the
  frame (`effect/asset/mesh/frames.rs`). Frames that also give per-vertex
  texture coordinates move the image mapping per frame, such as a captured
  image that contracts with its grid.
- Sprite quads of custom renderers that read the high extent bytes as the
  texture rectangle declare it with `sprite!(page; pos size / uv_size; uv)`;
  `effect_tables sprites --texture-extents` writes them.
- Reveal LMD faces with `ShapeSource::Clip`: the sample's shape weight is the
  limit of `ClipRule::Fan` (edge length from each triangle's third corner) or
  `ClipRule::Height` (mesh-local Y).
- Darken a shape cycle's faces toward black by depth with
  `ShapeSource::ShadedCycle`: each shape write mixes a face by its native
  depth below Y zero over the span, measured at its highest first-three corner.
- Draw joint meshes on an actor's moving skeleton in place of its model with
  a shard pool in `ShardPose::Live`: the faces pose again from the actor's
  model points before each draw and the path changes them afterward (ground
  clamps). Hide the actor's own meshes persistently with
  `EffectOperation::SuppressActors`, as the original's hide bit, and move its
  base height with `EffectOperation::LiftActors`; both outlast the effect.
- `EffectContext::formation` samples every formation actor, for effects that
  address fixed actor slots the action does not bind.
- `ShapeSource::Computed` builds LMD shapes from a function at load, for
  integer pose recurrences; `EffectOperation::FormationPose` selects the
  formation camera pose that the scene camera uses afterward.
- Capture through the original's fixed view transform with `CaptureView::Native`
  (native rows, translation and field of view in an anchor frame).
- Lay captured arena images on radial grids with `EffectAsset::Radial`: ring
  radii, image radii, vertex grays and a ring height rule give a shape pose
  per index. `StageLevel::relief` lifts actors by the same rule at their distance
  from the staging anchor (`StageRelief::Rings`), or by a definition function
  of age and distance (`StageRelief::Distance`). `StageShadow::Surface` keeps
  a staged actor's shadow at its root height, on a raised or sunken surface.
- Move a staged actor along a path that the behavior computes per tick with
  one-tick `StagePhase` entries: `StagePhase::shift` displaces the carried
  point in frame axes and the spin curves turn the actor (WEAPON4 throws).
- Save the tip sprite position that a lightning branch births with
  `EffectOperation::CaptureLightning` to start sprites there.
- Replace a word program's view for an age window with offsets from its
  preceding eye with `CameraProgramRecipe::drift`.
- Give a `FragmentPath` the invocation's lightning record points with
  `FragmentRecipe::sources`; `FragmentPose::texture_offset` moves a face's UVs.
  `FragmentSources::Offsets` gives it world offsets in mesh-local units, such
  as a world unit for faces that move by distances the recipe scale must not
  scale.
  `FragmentSources::Values` passes behavior-computed values unchanged, such as
  a displacement bank that several splits of a cast read and advance.
- Simulate the original's particle records in the behavior when their rules
  need integer state: start a single-sprite particle per record with
  `ParticleIntegrator::AnchorPath` (positions per draw in the anchor's axes),
  a `SpriteTrack` scale ratio per draw and `SpriteColor::Track` colors.
- Write effect-specific logic as ordinary functions in the effect's file. Add a
  shared controller or recipe field when several effects need it.
- Sprites face the camera by default. `SpriteRecipe::orientation` turns the
  quad by native Euler angles (converted to Bevy as `(x, -y, -z)`) in camera
  axes, in the anchor frame as a world sheet, along the particle velocity, or
  around a locked up axis toward the camera; angle rates change it with age.
  `SpriteOrientation::Track` takes behavior-computed angles per display frame.
  `TrackPlane::Upright` keeps track offsets in a yaw-only camera plane.
  `RadialSample::Depth` adds a camera-forward distance, so a camera-plane
  track offset and a depth place a sprite at a camera-local offset from the
  anchor's view position.
- `EffectSource::attachments` and `EffectRecipient::attachments` give the
  actors' attachment selector positions for paths computed in native units;
  `EffectRecipient::points` bounds `PointSelection::Index`.
- Model points publish on the update after a model birth; start operations that
  sample them one tick later. Image captures bind receivers from the next tick.
  A stage-history capture born on battle frame N holds the stage rendered for
  frame N: the copy waits for the next battle frame boundary and reads the
  last render before it. Start its receivers on frame N + 1 or later.
- `HistoryOrigin::Point` copies a stage-history region centered on a
  `ScreenPoint`, a world point projected through the shown camera and clamped
  to a pixel range. `ScreenOrigin::Projected` places a screen mesh at the same
  clamped point on every rendered frame, scaled toward the viewport center by
  `follow`; `FramesSource` meshes supply its per-age pixel geometry.
- `ModelRecipe::view` places a model's poses in the live camera's axes: the
  model follows the decoded camera program on every battle frame and its
  points publish in world space.
- `ParticleDistribution::Line` launches particles along the line from another
  anchor through their birth position, at a fixed speed or a share of the
  distance; `RadialSample::Stretch` scales a particle's view-depth offset from
  its birth position. `PointRecipe::texture` draws screen points with a
  region of a captured image.
- `EffectAnchor::eye` saves a camera-local point as a fixed world position;
  `EffectAnchor::lower` takes a saved slot's X/Z with the lower height of two
  slots. `EffectContext::actor_points` samples the bound actor slots like
  `recipient_points`, and `EffectRecipient::identity` gives the original's
  actor index (party 0..=2, enemies `4 + slot`); `rotation` is the base
  facing and `heights` the lowest and highest published model point.
  `EffectContext::source_angles` gives each attachment joint's raw Euler words in the
  published motion frame (Dynamite's hand tilt).
- `MeshMorph::Cycle` tables may hold entries past the highest shape index;
  those entries stay unused.
- `MeshMotion::Aim` follows the mesh anchor and turns a local axis toward a
  destination without the span's stretch, plus a world-axis offset.
- Sprite particles retire below a plane with `ParticleResponse::Retire`, and
  `ParticleRecipe::velocity_step` truncates birth velocities to whole native
  units per frame.
- `EffectOperation::ShareAnchor` saves a placement on the battle scene and
  `EffectAnchor::shared` reads it in a later invocation, such as a follow-up
  action's effect. A write replaces the slot; the values end with the scene.
- `EffectOperation::ShareFlags` sets and clears bits of the battle-scoped
  effect control word, and `EffectContext::shared_flags` reads it on later
  ticks of every invocation. A sequence that outlives its first action
  signals a follow-up action's effect through it (Satan Slam).
- `lifestream_battle_visuals::find_grouped` names the tree that replaces a key's script when the
  cast binds more than one result row; dispatch aliases in `lifestream_battle_visuals::find`
  play the start that an original start slot delegates to.
- `EffectContext::living` and `EffectAnchor::living` address the living
  targets bound when the effect starts, in ascending identity order.
  `ScreenMarker` draws a fixed-size texture region beside a followed actor
  point in logical viewport pixels.
- Start the actor gun-fire emitter (muzzle flashes, ground glows, shells) at
  a model point of an actor with `ActorVisual::Gunfire`; the invocation owns
  the emitter. `EffectContext::source_frames` gives the acting actor's published
  model point transforms, for local points that the original transforms by a
  model-point matrix.
- Start the scene's common actor visuals with `EffectOperation::ActorVisual`:
  a common impact table row at an anchor with the row multiplier
  (`ActorVisual::recipient_impact` for the branch recipient), the ground flash
  emitter for selected actors, or the `SEFFECT1` spark at a point.
- `EffectContext::camera` holds the camera eye and focus published before
  the tick. Definitions whose parts follow the moving camera start one-frame
  clips on every battle frame.
- The action continues when the effect root has returned or released and
  every part of the effect has ended. The original's next action waits until
  its primary effect task pool is empty, and almost every effect worker
  (owners, emitters, sprites, meshes, cameras, stage fades) runs in that pool.
  A part stops holding on the update of its last sample, as the original's
  worker retires on the call that draws its last frame; a new part controller
  implements `LastSample` (`runtime/result.rs`) and joins `HoldingParts`.
- `EffectContext::drained` reports that the root has released and the holding
  parts had ended by the previous update: the original's empty primary pool as
  an actor-pool guard reads it. A released root that waits for it models such
  a guard (Knights of the Round's party restoration).
- Bound every wait for a condition that the arena, another effect or the
  runtime supplies with `EffectContext::wait_expired`, and proceed when it
  expires; the original can wait forever. Count children and recipients from
  the bound recipient count, never from a fixed number. The runtime also
  force-completes an invocation 3600 battle frames after its birth or 300
  frames after its root returns while parts still hold
  ([runtime/deadline.rs](runtime/deadline.rs)).
  Start the original's closing stage fade as a lease and do not extend the
  root for the fade or for other parts that run on their own clocks.
- Wrap the operations of the original's actor-pool workers in
  `EffectOperation::detached`: their parts do not hold the action. The common
  actor visuals (`Impact`, `GroundFlash`, `Gunfire`, `Spark`) are detached
  already, and sounds never hold. A root that draws actor-pool children itself
  returns `Flow::Release` while only those children remain.
- Return `Flow::Release` when the original's owner continues in the actor
  pool: the root stops holding the action and the parts it starts on later
  ticks are detached. Parts started before the release still hold. Reveals
  after the release fault the invocation.
- Pick the sound voice from the original's dispatch mode: mode `0x20` and
  `0x28` (channel 1) are `EffectOperation::sound`, modes `0x29..0x2b` are
  `EffectOperation::Sound` with `SoundVoice::Channel` on channels 2..4, and
  group modes `0x21..0x23` are one `SoundVoice::Group` sound per sound of the
  group. A channel sound ends the earlier sound
  on its channel, also one of another effect or a result sound, so sounds that
  the original plays on one channel cut each other off; do not add stops for
  that. `EffectOperation::StopSound` is the original's sound zero on a channel.
  `SoundVoice::Loop` starts a channel 1 voice that repeats the sound
  atlas loop region until the next channel 1 sound, such a stop, the drainage
  of the other visuals or cancellation; use it for sounds with the atlas loop
  flag.
- Change shared scene state only through leases: `ArenaFade` (each
  `ArenaTarget`), `ActorFade`, `LeaseActors` (each `ActorLeaseKind`) and
  `StageActors` live beneath the invocation and restore the arena and actors
  when they expire or the effect is canceled. `ActorLeaseKind::FreezeStatus` is
  the original's party status presentation freeze: the selected actors keep their
  status color pulse phase, weight and color until the lease ends.
  `ArenaTarget::Modulate` is the original's stage color with a stage fade: it multiplies the arena by white mixed toward the
  color, so pass the stage RGB bytes `/ 255` and the weight
  `min(fade >> 4, 255) / 255`. Staging phases (`effect/recipe/staging/`) add
  actor-local turns, scale, model-point heights, per-phase shadow rules and a
  live follow point to the hinge path; a younger track of an actor supersedes
  older ones. `RetireRecipient` commits a recipient's result without
  presentation and removes it from display. A live actor
  fade replaces the actors' worker and status tints and their shadow alpha.
  Its `ActorFadeRecipe` lists a fade word write (`FadeWrite::Set`, raw Q12) or
  `FadeWrite::Hold` for each frame; on held frames a pulsing status steps the
  word by `0x80`, as in the original.
  A backdrop covers a viewport region: without a depth it hides the stage
  behind every model (`EffectOperation::hidden_stage` for stage flags), with a
  depth it hides everything beyond that view distance.
  `EffectOperation::hide_arena_meshes` hides the sky (`ArenaMeshes::Sky`, stage flag 4) or listed
  stage members (`ArenaMeshes::Members`) instead of removing arena geometry.
- `EffectContext::stage_angles` gives the arena tracks' rotation phases, for
  effects that wait for or follow the arena animation. `LmdGeometry::Package`
  loads a mesh section of a direct `STAGEnn.DAT` package; `FragmentFace::corners`
  gives fragment paths the face corners.

## Implemented common effects

| Effect | Definition | Notes |
| --- | --- | --- |
| Common impacts | [common/impacts](common/impacts/mod.rs) | 72 table rows of timed sprite births. |
| Casting appearances | [common/appearance](common/appearance/definitions.rs) | Expanding, rising, contracting and orbiting styles. |

## Inspection

The battle inspector plays effects through the production runtime:

- `--command` plays an effect through a real command, for example
  `--command summon --command-summon 2` for Ifrit.
- `--effect-override family:selector` runs an indexed effect with a selected
  command's action bindings; `--effect-fault-tick` cancels it through the
  production fault path; `--effect-stall-tick` adds a part that never ends to
  exercise the deadline. The inspector prints continuation hold, drainage,
  scope removal and battle lock changes per tick. `--camera-view` with `--camera-fixed` holds a
  chosen eye and focus while the effect plays.
- `--history-image` exports the stage history image.
