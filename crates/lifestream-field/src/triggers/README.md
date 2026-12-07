# Field Triggers System

This directory contains field trigger systems for Lifestream. It handles FLD map-section exit lines, FLD background trigger lines, and VM-authored entity line triggers.

## Purpose

The field triggers system:
- Evaluates every trigger line through the shared `FieldTrigger` component.
- Uses the player's collision radius instead of a fixed trigger distance.
- Emits field map-jump messages with target field and an explicit spawn block when the player crosses an exit line while remaining inside trigger proximity, field input status allows player movement, and automatic exits are enabled.
- Writes background state changes back into the field VM from FLD background trigger behavior modes.
- Emits background trigger sound requests when a trigger changes its background-state bit.
- Stores entity-owned line-trigger geometry and enable state received from the field VM.
- Stores entity-owned SLIP flags so movement can reduce the next player walkmesh-border retry limit while the player is near a slip-enabled line.

## Responsibilities

- Own exit, background, and entity-line trigger geometry and state.
- Evaluate interactions after movement using current field permissions.
- Request map transitions, background changes, and field scripts.
- Apply script-driven trigger updates and release geometry on field teardown.

## Key Components

- **mod.rs**: Main module entry point and system registration
- **trigger.rs**: Generic `FieldTrigger` component with geometry, evaluation mode, edge caches, and evaluated trigger state
- **line_math.rs**: Shared segment projection, line-side crossing, and facing helpers used by both static FLD triggers and VM line entities
- **player.rs**: Shared player snapshot helper for trigger evaluation
- **exit.rs**: Field exit trigger handling that converts FLD exit destinations into `FieldMapJumpMessage` requests owned by [`../map/jump.rs`](../map/jump.rs), with VM-driven automatic-exit control.
- **background.rs**: Background trigger payload and VM background-state writes driven from `FieldTrigger`
- **line_entity.rs**: Entity-owned trigger payload, local trigger messages, geometry apply system, and trigger detection

## Technical Details

FF7's FLD map triggers have specific characteristics:
- Exit and background trigger records are finite 3D line segments.
- FLD map trigger checks run for the player-controlled entity, not for every field model.
- Proximity uses the player's current collision radius and the squared 3D distance to the projected point on the segment.
- Projections outside the finite segment do not activate the trigger.
- Crossing is only reported when the previous and current player samples are both inside the trigger radius.
- FLD exit activation is gated by field input status and VM-driven automatic-exit control. Trigger geometry still evaluates while player input is disabled so line-side caches stay aligned with scripted player movement.
- FLD background trigger writes and entity-owned line trigger requests are also gated by field input status.
- Background trigger activation also requires the player to stand on the projected point or face the nearest point within `0x40` raw FF7 angle units.
- Background behavior modes `0`/`2`/`4` set the background-state bit while active, and modes `1`/`3`/`5` clear it while active.
- Background behavior modes `2`/`3` write the opposite state while away after that trigger has requested its active state during the current field load.
- Background behavior modes `4` and `5` only revert while away on the non-positive side of the trigger line after that trigger has requested its active state during the current field load.
- Background trigger sounds use the FLD trigger sound preset, route through FF7 sound-driver command `0x20`, and therefore target sound-effect channel `#1`. They only fire when the trigger changes the background-state bit.
- Background triggers compare requested state against the field VM's current background-state byte. Startup state is not inferred from the behavior mode, so a trigger that clears an already-clear bit does not play its sound.
- Background triggers do not apply idle away-state writes while the player stands still.
- Background triggers do not apply away-state writes before their active condition has been observed.
- Entity-owned line triggers skip evaluation while the player is in jump or ladder movement because those movement modes bypass FF7's normal line-trigger path.
- Entity-owned line triggers read talk edges from the fixed-frame input snapshot. Cross, contact, talk, and `SLIP` require player movement input. Stationary near, enter, and leave requests remain active during VM movement lock on normal fields.
- Fields `ropest`, `sango3`, `las3_3`, `jetin1`, and `sbwy4_6` suppress stationary LINE evaluation while VM movement control is locked. Their position cache still follows the player so unlocking does not report a cross spanning the locked interval.
- Entity-owned line contact triggers fire only from frames where the player root position changed. Stationary line checks keep near, enter, leave, and talk state active without retriggering contact.
- Entity-owned line trigger enable state is separate from model talk interactability, so field `colne_6`, entity `18`, script `0` can disable the hidden model while leaving its `BLINE` line interaction active.

The implementation stores shared geometry and evaluated state in `FieldTrigger` and lets each trigger family consume only the fields it needs.
Generic trigger evaluation is ordered after fixed-frame movement resolution so crossing checks use the current field frame's resolved player position.
Entity-owned trigger visualization is registered by [`../debug/triggers.rs`](../debug/triggers.rs) and uses the shared walkmesh debug-display state.

## Integration Points

The triggers system integrates with:
- The movement system for detecting player position
- The script system for executing triggered events
- The field state management for scene transitions
- The background system through background-visibility messages emitted after VM updates
- The game state for conditional trigger activation
