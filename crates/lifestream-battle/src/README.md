# Purpose

Own battle mechanics, actor/effect execution and formation presentation.

# Responsibilities

- Prepare formation resources for source encounters and development handoffs.
- Build arena presentation and actor-owned combat values.
- Advance commands and scripts in 15 Hz battle frames, and menus and timers at 30 Hz.
- Interpolate actors, effects, cameras and HUD values for rendering; only `mechanics` reads the live combat state, and presentation reads actor values through `DisplayedActor`.
- Retire scene entities after the application restores source ownership.

# Key Files

- [lib.rs](lib.rs) registers lifecycle and fixed execution and exposes the handoff contracts.
- [lifecycle.rs](lifecycle.rs) advances session lifetime and retires scene roots.
- [encounter.rs](encounter.rs) prepares source encounters with their entry rules.
- [entry.rs](entry.rs) loads formation assets for encounters and the viewer and builds the accepted scene from them.
- [mechanics.rs](mechanics.rs) groups the combat rules and owns the live combat state; [mechanics/settle.rs](mechanics/settle.rs) is the only path from live values to the display levels.
- [mechanics/catalog/mod.rs](mechanics/catalog/mod.rs) holds the boot-time battle catalog, selects formations and resolves split assets.
- [arena/mod.rs](arena/mod.rs) prepares stage geometry and materials.
- [actor/mod.rs](actor/mod.rs) prepares motion catalogs, skeletons and actor stream execution.
- [mechanics/action/mod.rs](mechanics/action/mod.rs) prepares mechanics, resolves hits and retains ordered results.
- [menu/mod.rs](menu/mod.rs) projects readiness and recipients and emits player command intents.
- [message/mod.rs](message/mod.rs) schedules actor and formation text and owns its timed display.
- [mechanics/outcome/mod.rs](mechanics/outcome/mod.rs) coordinates ending, reward proposals and checked growth.
- [mechanics/wave.rs](mechanics/wave.rs) replaces defeated enemies with the following formation of a chained battle.
- [mode.rs](mode.rs) holds the special battle mode (timed, Battle Square, final duel) and its state on the scene root.
- [mechanics/square/mod.rs](mechanics/square/mod.rs) runs Battle Square rounds, the handicap reels and the points.
- [presentation/mod.rs](presentation/mod.rs) schedules result delivery and interpolates presentation.
- [presentation/resources.rs](presentation/resources.rs) owns the displayed actor values at their hit and action-end levels.
- [camera/mod.rs](camera/mod.rs) owns action cameras and effect-scoped view offsets.
- [camera/frame.rs](camera/frame.rs) fits the 320 by 240 battle frame into the window: uniform scale, top and bottom UI anchors, scene sub-view and the battle UI camera.
- [effect/mod.rs](effect/mod.rs) owns the effect engine: dispatch, asset conversion, fixed execution and presentation.
- [authoring.rs](authoring.rs) exposes the effect script API; the [effect definitions](../../lifestream-battle-visuals/src/README.md) crate builds the Limit, Magic, summon, item, throw and enemy effects against it.
- [viewer.rs](viewer.rs) requests development presentation and handles return.
- [mechanics/inspect/mod.rs](mechanics/inspect/mod.rs) captures stages without a window server.

# Integration Links

- [Application handoff adapter](../../../lifestream/src/integration/battle.rs)
- [Core](../../lifestream-app/src/README.md)
- [Renderer](../../lifestream-render/src/README.md)
- [Game ownership](../../lifestream-app/src/game/README.md)

Use `--field farm --battle-handoff-ticks 30` for a development round trip lasting
30 battle ticks. Add `--battle-viewer 100` to display formation 100's stage during the
round trip. Omit the tick option to keep the viewer open until Escape.

Capture an idle stage with
`cargo run -p lifestream-battle --example battle_stage --features dev-tools -- --data-path ./ff7 --formation 100 --output debug/battle-stage-100.png`.
Add `--tick 120 --fraction 0.5` to inspect an interpolated stage pose. Use
`--list-stages` without `--output` to find a formation for each stage.
The viewer supports all six arena styles. Arena and actor tracks advance in
15 Hz battle frames; presentation interpolates their transforms. Inspector
`--tick` values count 30 Hz fixed ticks, two per battle frame. Add `--model 461 --motion 0`
to capture Cloud's base motion at the battle origin; `--close-up` selects a nearby
development camera. `--points` prints fixed and interpolated model-point positions
and checks their agreement at fraction 1. The interactive viewer uses
`--battle-model 461 --battle-motion 0`. These options inspect model playback;
add `--battle-actors` to display the occupied enemy slots. Offscreen capture uses
`--actors`; model packages share geometry while each actor owns its material
state. Add `--battle-party` to include the persistent active party. Offscreen
capture uses `--party 0,1,2` to select physical party slots from kernel initial
loadouts; 254 leaves a slot empty. Party snapshots retain resolved equipment,
materia, stats and abilities. Equipped weapons share their body's frame clock
and publish fixed and interpolated attachment poses. Use `--model 461 --weapon 0`
or `--battle-model 461 --battle-weapon 0` for a selected weapon preview.
Offscreen `--motion-once` holds the selected clip's final pose. Add
`--actor-stream 0 --points` to a model preview to execute its instruction stream
and report the cursor, wait counter and invocation identity. Unsupported operations
stop that invocation and fail the inspection with a diagnostic. Stream-driven
weapon selection follows the body clip.
Kernel initial records retain Young Cloud and Sephiroth in the future Cait Sith
and Vincent slots; use model previews 466 and 473 to inspect those normal models.
Ground shadows use the common source mesh, actor dimensions and stage floor
height. They follow placement on the fixed clock and interpolate for display.
Formation actors own live vitals, combat stats, statuses and defense categories.
Party snapshots retain starting loadouts. Add `--points` to check resource bounds,
AI lane bindings and party projections alongside the presentation diagnostics.
ATB runs two 60 Hz timer steps per 30 Hz fixed tick and retains readiness until
command submission. `--seed 7 --tick 150 --points` reports gauges and queues.
Offscreen timer inputs include `--battle-speed 128`, `--atb-mode wait`,
`--selection` and `--paused`. The interactive viewer accepts `--battle-seed`.
Command inspection uses `--command defend --command-actors 0,1,2` to submit
ready party actors at tick 150. Attack, Magic and Item take `--command-targets`;
Magic takes `--command-magic` and Item takes `--command-item`. Magic requires a learned spell. Use `--command magic --command-magic 30 --command-actors 0 --command-targets 3` for initial Cloud's Ice. Add `--stop-at 150 --resume-at 160` to inspect
deferral, or `--kill-at 151` to inspect cancellation and item returns.
Admission applies Defend and reserves available items. Selected Item preparation
consumes the reservation. Magic preparation checks casting status and debits live MP once before recipient normalization. Resolution commits Attack, Magic and Item status/resource changes.
The paid MP shows when the action ends.
`--points`
reports class queues, active ownership, ordered result identities and before/after snapshots alongside stock totals. Playback selects command choreography after AI reactions and transfers results from the scene outbox into an action scope. The scope retains source invocation identity, ordered results, actor-relative target bindings and the source's release boundary. Result cues deliver frozen recipient streams and create scope-owned number, sound, impact and disappearance requests. Displayed statuses change at delivery; displayed HP/MP commit after four resource-worker updates. Source release and recipient reaction leases retain separate completion boundaries. Result numbers use bitmap sprites, sampled world attachments and an interpolated eleven-update bounce. Result sounds submit finite, overlapping voices with stereo pan sampled from the presented recipient attachment.

Common impacts use timed sprite births, sampled attachments and camera-facing geometry. Red, axis and spin disappearances interpolate actor and shadow tint, apply their pose operations, then hide the actor after fourteen or sixteen mutations. Long disappearances run a red fade, an independently timed shake and two screen flashes. Actor streams can select an explicit mode and enable its sound cue. Model visibility fades use the scene wait preset and preserve display eligibility. Ground flashes sample four alternating model points and leave expanding eight-frame sprite tails. Delayed model-relative flashes rotate local positions by actor placement when their unpaused delays expire. Camera-relative placement and sprite growth update on each render frame. Effect/camera execution remains under implementation. Unsupported contextual mechanics produce explicit action failures.
Party row changes toggle the live row flag in normal, preemptive and back-attack
layouts. Typed actor responses move the recipient, play its row motion, update
its horizontal home and return to model-defined idle. Existing transform samples
interpolate the movement; program faults release through actor recovery.
`--kill-target-at 150` applies Death to requested recipients before preparation.
`--replace-target 3 4` marks actor 3 unavailable and redirects its selection to actor 4.
`--target-hp 100 --target-mp 0` sets requested recipient resource points at submission, clamped to their maxima, for healing and lethal-damage inspection.
`--actor-mp 0 --actor-mp-at 160` changes acting MP before command processing at tick 160, allowing queued-cast cost checks. Spell support counters initialize from the starting loadout. All group casts consume a use after casting admission; single-target casts preserve it. Other cast-changing support mechanics remain under implementation.

`--actor-cover 1 100` assigns actor 1 a guaranteed Cover chance at tick one for
interception inspection. Party construction normally derives this chance from
equipped materia. Cover redirects eligible physical results and binds both actors
to the recipient's response; interrupted responses restore their home positions.

Status durations consume the eligible 60 Hz steps published by ATB advancement.
Stop and Paralysis use the scene base clock; actor clocks decay Barrier, Magic
Barrier, Sleep, Regenerate, Dual Drain, Shield and Peerless. Expiry publishes
displayed status changes before command preparation. Numb uses the secondary
clock and becomes Petrify on expiry. Poison repeats class-3 self-target damage
every ten actor-clock units, applying maximum HP divided by 32 through Poison
elemental defenses. Status commands preserve ATB readiness. Death Sentence queues
its kernel attack after sixty secondary-clock units. Its DEATHDAT effect remains
under implementation.

Regen and Dual Drain accumulate signed HP progress on eligible timer steps.
They cancel when combined. Idle command boundaries commit the pending HP and
publish its display change; action playback retains pending deltas. Lethal drain
dispatches self-death scripts and enemy disappearance through the AI owner.

Status transitions keep KO HP at zero and filter active statuses through base
protection. Petrify entry removes incompatible statuses. Revival clears the death
reaction latch and restores maximum HP if no recovery amount was supplied. Hit
resolution stabilizes snapshots before later hits; AI changes use a fixed pass
before duration clocks and publish stabilization changes through the status queue.
Sleep, Stop, Petrify and Paralysis entry clear Manipulate and its control link.
Immobilized ready party actors leave menu focus until the hold ends. Captivity
mode 1 holds ATB and applies periodic drain; mode 2 permits status clocks and
ATB progress. Confusion and Berserk route party readiness to automatic weapon
commands. Berserk replaces ordinary queued party work before costs are spent.
Death-script command `0x25` starts an enemy disappearance under the ordinary result
scope. Party requests finish without model work. The enemy response publishes its
snapshot, starts the model-selected fade and releases after its workers drain.

Displayed Haste doubles idle motion cadence; Slow advances on alternate ticks.
Stop, Petrify and Paralysis freeze idle poses. Action and reaction invocations
retain normal motion advancement until they return to idle. Explicit pause
preserves actor instruction and motion clocks; rendering interpolates fixed poses.
The common status response uses engine instructions and releases after its short
wait. Unimplemented executable response selectors abort with a logged error.

Status appearance reads displayed status bits. Color priority and pulse phase
drive fixed tint samples; rendering interpolates them beneath appearance-worker
tint on body and weapon materials. Pulse clocks hold during explicit pause.
Small shrinks the body and weapon to half size over sixteen visual ticks and
grows them on removal. Reversal starts at the current size; explicit pause holds
the scale. Model points publish after the scale change for effect attachments.
Actor-sized effect meshes and radial placement use that root's world scale.

AI preparation compiles party, enemy and formation arenas before scene entry and
retains scene attacks by logical identity, with enemy actor-stream and camera
bindings. Offscreen `--ai --actors --points` runs actor setup and ordinary turn
selection through the scheduler. Live statuses select main scripts or forced
default attacks; Manipulate suppresses automatic selection. Host reads and
writes use live actor state; persistent byte access uses field banks, and random
draws use the battle stream.
Requests retain priority, logical attack IDs, target masks and encoded text in an
outbox. Attack, Defend and target-script admission preserve scheduling class.
Target-script commands execute their kind for live recipients in lane order.
Scene attacks resolve loaded mechanics through casting, targeting and hit
application. Selected commands publish their bytes before actor command hooks. Resolved actions publish their
attack identity, flags and elements before ordered death and successful-hit
reactions. Actor-local idle and hurt selectors retain script requests for playback.
Formation scripts consume pending kinds after setup, automatic selection and
command completion while retaining actor-relative globals. Other commands, text
and state transfer remain under implementation. Script faults retain earlier
writes and outputs, log the failing lane, group, kind and counter, and disable
that script for the scene. Other invocations continue. Rejected outputs and
failed dispatch or message boundaries cancel their affected work and release
orphaned readiness holds through fixed recovery.
`--ai-status-write 3 16736 3 100` assigns actor 3's current HP through the live
script adapter before fixed execution. Arguments are actor identity, bit address,
width (0 bit, 1 byte, 2 word, 3 dword) and value. Unknown fields report errors.
AI diagnostics check resource projections against actor components.
Actors retain temporary attack, defense and evasion percentages beside their base
statistics. Successful additional effects cap each percentage at -100 through 100.
Ordered hits read effective values; AI reads and writes the base statistics.
Chocobuckle reads the saved escape/removal outcome count. Settled memory writeback
advances it once for escape or endings with every enemy absent/excluded, using
16-bit wrapping. Ordinary victories leave it unchanged.
`--ai-action 3 34 15 16 0` queues command 0x22, kind 15, targeting lane 4
through the live host with class zero before inspection ticks.
Common impact definitions run as behaviors through `effect/runtime/`.
Each starts its sprites at their table birth ages in table order. Cursors retain
the behavior state and clock, and the presentation adapter binds sampled anchors
and registered sprite assets.
Root return and sprite-tail retirement have separate lifetimes.

Target approaches use invocation-owned placement tracks. Their fixed samples
interpolate on each rendered frame. Individual approaches sample target-facing
distance and extent; group approaches use horizontal bounds and average facing
and size.

Command completion waits for source release, result delivery, resource commits,
recipient reactions and source placement tracks. Completed scopes retain cosmetic
tails until their children retire. Drain accumulates capped recipient amounts,
then commits separate acting-actor HP/MP results. `presentation/groups/` queues
those results and party completion changes after primary delivery and required work finish. Indexed effects
bind primary recipients. Display-only actor cues commit numbers and resources
without restarting reactions.
Phoenix's completion clears Death and restores party HP to maximum. Other-party
Limit filling sets their gauges to 255. Both produce after-action snapshots for
resource delivery; revival restarts requested idle without holding command completion.
`effect/control/` owns effect startup and continuation.
Weapon choreography supplies its own result cues. Delayed effect starts retain
continuation until startup; indexed effects require an executable definition.
`camera/` owns the actor instruction gate and selected-camera continuation.
A selected camera retains command ownership until camera execution releases it. Cancellation drops
the old scope, restores its actor invocations and synchronizes displayed combat
values while preserving newer invocations.
`--replace-actor-program 0 155 0` replaces actor 0's stream on tick 155.
`--command-repeat-tick 600` resubmits the selected intents through readiness admission.
`--release-actor-program 0 1 600` injects generation 1's release on tick 600 to inspect
stale release handling.

Battle selection supports Attack, Magic, Item, Defend, list and target navigation,
cancellation and ready actor switching with the Menu button. The command window ignores Cancel. Holding Switch blocks
window input and shows the panel fields that open windows hide. Start toggles pause on the fixed clock.
Selection emits intents through ordinary admission; recipient projection consumes
no random draws. Magic lists preserve configured cell order and show live MP costs.
Item lists preserve inventory order and show available stock. Target cancellation
returns to the selected entry without changing inventory.
Wait mode holds ATB during list and recipient selection and resumes at command
focus. Active mode continues ATB through these selections. Explicit pause holds
input, combat and resource display progress.
Recommended and Wait track an ordinary action's command prompt. Pending ordinary
work starts its timeout immediately; otherwise actor readiness starts it. The
timeout holds ATB after exceeding `0x4000` base units and clears on logical
command completion. Required playback retains the prompt; cosmetic tails continue.
Offscreen `--menu-input 150:confirm --menu-input 151:confirm` selects and submits
an attack. Requests accept up, down, left, right, confirm, cancel, switch, menu and help;
repeated options preserve order within a tick. Help requests toggle the saved
context-help preference. Context help centers kernel descriptions during
command/list focus and actor names during recipient focus. Command chrome, the
command hand, the projected target hand and pause indicator use the common UI toolkit. Target
projection reads interpolated model points each rendered frame. Party status rows
display names, animated HP/MP, interpolated ATB and result-published Limit values. Pause
holds resource progress and input while retaining selection presentation.
Enemy HP damage changes live Limit gauges using kernel level divisors and the
recipient's Fury/Sadness status. Result commits publish the amount to interpolated
HUD samples. Ending persists settled gauge amounts. Limit commands and additional
command families remain under implementation.
Outcome handling waits for required active work and priority-zero requests,
settles ordinary queues, runs end scripts and retains the normalized result.
A victory over a formation with a following formation skips the ending: the
wave transition constructs the next enemies in the running scene instead. In a
Battle Square battle a victory opens the handicap window first; offscreen
`--battle-square` starts the inspected formation in that mode.
Ending holds timers and player selection while end-script work and cosmetic
tails continue. Offscreen `--outcome` enables this boundary; `--outcome-flags`
and `--outcome-setup-flags` seed its script-visible inputs when AI is enabled.
Ending retains enemy EXP, AP, gil and ordered drop rolls. Eligible party actors
receive equipment-scaled AP and character EXP; available reserves receive half
EXP. Snapshot-checked growth commits mastery births with character records and
retains display intervals and notices for result presentation. Loadout-owned EXP
and gil factors are sampled before AP changes learned ranks.
Settled party HP/MP, Sadness/Fury and item stock commit before growth. Inventory
writeback checks the entry snapshot and waits for reservation owners to finish.
The [result controller](result/README.md) opens EXP panels, waits for input before
animating committed growth, then admits gil and drop selection. Gil consumes a
retained remainder; selected drops commit as an inventory batch. Capacity failures
retain selection so rewards can be left behind. Result windows present saved names
and portraits, interpolated EXP gauges, reward totals and scrolling drop selection.
Level-up and learned-materia notices follow the growth animation.
The application integration enters battles from field and world sources and
returns to the source the result selects.

# Screen layout

The battle keeps the original 320 by 240 screen as its logical frame and fits it
into the window (`camera/frame.rs`):

- Scale `s = min(window_width / 320, window_height / 240)`, the same on both axes.
- The frame is centered horizontally with its top at the window top.
- Top UI (messages, countdown, entry wipe) keeps frame coordinates and its distance to the window top. The pause window keeps its relative height: its center row 95 stays at 95/240 of the visible height (`RelativeAnchor`).
- Bottom UI (panel, command, list, help, Gil and reel windows) sits under a `BottomAnchor` root and keeps its distance to the window bottom.
- The scene fills the window with the 240-row view angle and its principal point at frame row 120; wider windows show more at the sides, taller windows more below.
- Battle UI draws through its own camera on `UiPlane::Battle`; reward screens, field and menu UI keep the shared UI camera. Scene cameras that stay alive during a battle, such as the world map sky, need their own `SceneLayer` IDs (`crates/lifestream-render/src/layer.rs`), or the battle UI camera draws their meshes.
