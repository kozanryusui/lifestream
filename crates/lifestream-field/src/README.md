# Field System Implementation

This directory contains the implementation of the field system for the Lifestream project, which handles the pre-rendered background areas where most of the game's exploration and story take place.

## Purpose

Coordinate exploration scenes and their script-driven events.

## Responsibilities

- Prepare and validate destination scenes before activating field gameplay.
- Own field loading, pause, transitions, and scene cleanup.
- Coordinate backgrounds, models, cameras, animation, and movies.
- Drive movement, collision, interactions, triggers and random encounters from player and script input.
- Run the field VM and synchronize host state in fixed-frame order.

## Key Components

The field system consists of several interdependent modules:

- **Background Rendering**: Displays the pre-rendered background images
- **Palette Source**: Resolves active background palettes through the field VM before tile conversion
- **Visibility Source**: Resolves conditional background tile visibility through field VM background-state updates
- **Model Management**: Loads and animates field models (characters, NPCs, etc.)
- **KAWAI Model Effects**: Applies script-controlled model effects such as `KAWAI/01` TRNSP, `KAWAI/02` AMBNT, `KAWAI/03` LTMAT, `KAWAI/06` LIGHT, `KAWAI/07` LTMATP, `KAWAI/0A` SBOBJ, `KAWAI/0D` SHINE, and `KAWAI/FF` RESET in the field model pipeline
- **Quirk Catalog**: Keeps field-specific compatibility behavior under explicit `quirks::...` call paths, including field-model scale fallbacks, model render gates, background presentation adjustments, field clear colors, LINE gates, `KAWAI/08` and `KAWAI/09` shallow-water sprites and tints, `md1stin` opening BGM timing, and `midgal` rain-line density and mesh generation
- **Entity Integration**: Stores field VM entity tokens, current walkmesh triangle ids, and entity-domain runtime state on spawned field-model entities
- **Animation Runtime**: Initializes field models to stable poses, applies VM-driven animation commands, samples clips through Bevy's free-running animation systems, and finalizes one-shot completion plus delayed loop restoration in the fixed field frame.
- **Movement Runtime**: Applies VM movement commands, player input, and scripted movement solving in the fixed field frame on each model's `FieldBody`, and finalizes scripted movement completion after the VM tick before the next movement step.
- **Camera System**: Keeps the active field camera pose fixed while moving the logical camera window used by both 3D geometry and background tiles. Camera script command application runs in the fixed field frame, while free-running systems drive continuous scroll, shake, view-height, and projection updates. The field view keeps uniform logical pixels: the `320x224` render view covers frame rows `0..224` of the centered `320x240` UI frame, larger windows show more of the field, the scroll clamp keeps the visible area inside the field bounds, and the field mask blacks out the window outside the field rectangle. Field windows, helpers and fades draw on the field UI frame camera at the same scale.
- **Movie Runtime**: Loads field movie camera packet files, drives movie camera poses from wall-clock time, decodes VP8 movie frames, suppresses background tiles for one-shot movies, renders movie frames as a screen-filling field surface with field-camera depth, and restores final visuals after map-jump transition selection.
- **Map Systems**: Owns map-jump transition requests, immediate movie-completion transitions, and walkmesh geometry for the loaded field.
- **Walkmesh Implementation**: Controls where characters can walk
- **Walkmesh Traversal**: Keeps movement on explicit adjacent walkmesh triangles instead of relying on later reassignment
- **Debug Visualization**: Shows walkmesh borders, occupied triangles, model collision-radius circles, current-frame blocked-border rectangles, entity-owned line triggers, background tile IDs, the game moment, a VM entity debug menu, and an assigned-model runtime debug menu through field debug toggles when the app runs with `--debug`
- **Field Trigger System**: Evaluates FLD map exit, background trigger, and entity-owned line triggers against the player-controlled entity using the current collision radius. Trigger output is suppressed while movement control disables user movement.
- **Blocking-Wall Highlight**: Colors the wall that blocked movement in red in the field debug visualization for the current frame
- **VM Integration**: Owns the field VM, the required `FF7Memory` resource loaded during `AppState::LoadRequiredResources`, and the authoritative fixed 30 Hz field frame
- **Field Input Status**: Stores field-local movement-control, `MENU2`, and modal ownership permissions; arbitrates the player Menu press before other fixed field input; gates player movement, dialog confirmation, and VM-script input; and leaves physical keyboard and gamepad mapping to the global player input layer.
- **Field Helper Overlays**: Draws player hand, exit-arrow, and map-arrow helpers through GUI atlas resources, with player toggle state, script suppression, and map-display mode owned by field runtime state.
- **VM State Sync**: Writes engine-visible state into the field VM from fixed-frame owner systems
- **Script Host**: Applies field script commands per domain through `FieldHost` and routes them into subsystem-specific events before later fixed-frame apply systems run
- **Background Visibility Updates**: Applies VM background-state changes and trigger-driven writes before later gameplay work
- **Script Execution**: Runs field scripts to control events and interactions
- **Field State**: Manages the current state of the field and its entities
- **Field Map List**: Loads `maplist` during `AppState::LoadRequiredResources` and exposes map-id to field-name resolution for map-jump transitions.
- **Field Load Metadata**: Stores the field archive and a prepared destination VM containing its raw `maplist` id until initialization installs the active VM.
- **Field Scene Scope**: Tags field-owned Bevy entities with `FieldSceneEntity` so entering `FieldPhase::Exit` removes the current map's camera, background, models, triggers, line entities, and runtime effect entities through Bevy state-scoped cleanup.
- **Load-Time Initialization**: Reinitializes field-local runtime resources at the start of each data-loaded pass so movement, input, animation, camera, background, and VM state do not keep entity references or latches from the previous map. Input permissions and movement-control state reset before startup script command application, allowing init-time movement-control commands to remain authoritative.
- **Load-Boundary Message Cleanup**: Clears transient field messages before the data-loaded startup pass starts and after startup systems consume messages for the loaded field.
- **Map-Jump Transition**: Stores the target field data and optional player spawn request before selecting a fade-controlled or immediate transition, holds the outgoing scene in `FieldPhase::Paused` through `FieldDeparture`, enters `FieldPhase::Exit` after fade completion or immediate transition, and then starts `FieldPhase::Load`. Explicit transition spawn requests apply facing during the data-loaded startup pass after init script calls have assigned the player-controlled entity, while X/Y/walkmesh placement and projected Z apply only when destination init scripts leave movement control enabled.
- **Startup Field Spawn**: Uses command-line field loading to place the player-controlled entity at the center of a requested walkmesh triangle with raw direction `0`.
- **Autosave Hook**: Marks accepted map jumps so the save module captures destination memory and player placement when the new field becomes ready.

## Key Files

- [save.rs](./save.rs): checked native-save placement from the controlled model while paused.

- **[mod.rs](./lib.rs)**: Field plugin assembly, load state, field-scene ownership scope, and fixed-frame schedule ordering.
- **[data.rs](./data.rs)**: `load_field`, the one load path of field files, and the `FieldDataTransforms` that field patches register.
- **[body.rs](./body.rs)**: `FieldBody`, the fixed-tick position, walkmesh triangle and facing of each field model, which field scripts read and write through the host, and the `Update` pass that draws the bodies interpolated between ticks.
- **[helpers/README.md](./helpers/README.md)**: Field helper overlay state, entity spawning, projection, and script command integration.
- **[map/README.md](./map/README.md)**: Map-jump transition handling, destination spawn placement, and walkmesh loading.
- **[debug/README.md](./debug/README.md)**: Field debug visualization plugins for walkmeshes, movement-blocking walls, model collision circles, and entity-owned line triggers.
- **[animation/README.md](./animation/README.md)**: Runtime field animation systems outside raw model loading
- **[entity/README.md](./entity/README.md)**: Field entity component and entity-domain script command application
- **[quirks/README.md](./quirks/README.md)**: Field-specific compatibility constants and behavior checks
- **[vm/README.md](./vm/README.md)**: Documentation for field VM ownership and tick flow
- **[movie/README.md](./movie/README.md)**: Field movie playback, movie camera packet loading, and field-scene composition.

## Integration Points

The field system integrates with other parts of the Lifestream engine:
- Uses the VFS to load field assets
- Uses the standalone VM crates for field script execution and memory resources
- Translates format data into Bevy components
- Coordinates with the game state management
- Interfaces with input handling
- Connects to the battle system for encounter transitions
- Runs the authoritative field frame in `FixedUpdate` so state finalization, VM state sync, VM ticking, script command apply, movement, trigger detection, and input consumption share one 30 Hz cadence
- Applies script commands through the `FieldApply` schedule (entity definition, entity binding and subsystem apply, each followed by a flush). The fixed tick runs it after the VM tick and the field load runs it after the init call replay, so both read each message once.
- Queues completed-controller cleanup from fixed movement completion during `Simulation` so replacement scripted controllers are applied after completed controllers are removed.
- Follows the original frame order on the fixed tick: camera scroll, fade, trigger, dialog playback and window steps, and entity writeback run before the VM tick; turns, display offsets, movement, jumps, ladders, animation and the talk check run after it, so their completions reach the VM at the next tick.
- Combines the global [`FixedPlayerInput`](../../lifestream-app/src/player_input/mod.rs) snapshot with field-local input status so field systems read the same semantic button state while movement-control and modal-ownership policy stays field-local.
- Gives an accepted player Menu press party-menu ownership in the fixed input-arbitration set before movement, talk, trigger, dialog, or VM-script consumers can act on the same edge; writes the marker consumed by the later party-menu `on_message` run condition; then releases ownership when the menu resumes field gameplay so input runs beneath the return fade-in.
- Uses field-local input status to gate the field helper toggle with the same movement-control policy as player movement.
- Owns the current map's scene entities through `FieldSceneEntity`, which delegates despawn timing to `DespawnOnEnter(FieldPhase::Exit)` and lets Bevy remove child hierarchies recursively.
- Treats `FieldPhase::Load` entry as the field-local setup pass. Subsystems clear stale transient messages, overwrite their field-local resources, load content, flush spawned content, dispatch init script calls, apply initialization subsystem messages, place map-jump spawns, clear consumed load messages, and request `FieldPhase::Ready`.
- Treats `FieldPhase::Paused` as a modal phase where regular field systems stop running while fade overlays, map-jump transition checks, and modal UI systems can continue, with animation playback snapshots owned by the field module.
- Treats `FieldPhase::Exit` as a short transition phase where the outgoing scene is removed and pending map-jump resources select the next field load.
- Uses the serialized `FieldPhase::Load` startup pass as the load gate for background, camera, walkmesh, exit triggers, and background triggers.
- Uses the serialized `FieldPhase::Load` startup pass to spawn field helper overlay entities from raw map-section helper tables.
- Routes movie commands from the VM through the field movie runtime so movie camera playback and movie completion stay outside the VM dispatcher.
- Orders the remaining command flushes through `FieldFlushSystems` (content load, subsystem apply, presentation) so later systems query entities created by earlier phases.
- Keeps map-jump target data in resources during the transition. `FieldMapJumpPending` stores whether cleanup waits for fade completion or proceeds through an immediate transition, while `FieldMapJumpSpawn` stores pending facing and optional X/Y/walkmesh placement for the data-loaded startup pass. Spawn placement projects Z from X/Y on the selected walkmesh. Command-line field loading also uses `FieldMapJumpSpawn` to override init-script placement with a generated walkmesh-center position.
- Resets VM and field-model entity debug menu selection, pinned entities, and input capture when a map jump starts.
- Keeps accepted map-jump target resources available after the VM-apply command flush. The save module observes the map-jump message and marks the destination for capture when it becomes ready.
- Keeps the active field id in `FieldVM` after VM initialization. Transition opcodes write that VM-owned id into `FF7Memory` as the previous field id before the host replaces the VM during the next field load.

## Current Status

The field system implementation is focusing on:
1. Accurate background rendering with proper layer ordering
2. Correct field model positioning and animation
3. Basic camera functionality
4. Walkmesh traversal with explicit triangle transitions
5. Foundational script execution 
