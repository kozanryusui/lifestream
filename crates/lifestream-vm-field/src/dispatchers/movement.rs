//! Entity movement, walking, and turning opcode handlers.
//!
//! This module covers opcodes that drive entity placement, movement, and orientation.

use crate::command::{
    EntityCommand, FieldRotation, InterpolationCurve, LadderKey, MoveTarget, MovementCommand,
    MovementSpeed,
};

use crate::current_context::CurrentContext;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::ratio::Ratio;
use crate::wait_condition::{JumpWaitTarget, MoveWaitTarget, WaitCondition};
use lifestream_types::FrameDuration;

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Places the current entity; a `None` coordinate keeps its value.
    fn place_current_entity(&mut self, x: i16, y: i16, z: Option<i16>, walkmesh: Option<u16>) {
        self.send_movement(MovementCommand::SetEntityPosition {
            entity: self.entity_idx(),
            x,
            y,
            z,
            walkmesh,
        });
    }
}

handlers!(
    self;
    /// Enable or disable player movement control.
    UC {setting: InvertedBinarySwitch}  {
        self.apply_user_control(setting.enabled());
        self.send_movement(MovementCommand::MovementControl {
            enabled: setting.enabled(),
        });
    },

    /// Toggle whether this entity has a physical collision body.
    Solid {setting: InvertedBinarySwitch}  {
        self.send_movement(MovementCommand::SetEntitySolid {
            entity: self.entity_idx(),
            solid: setting.enabled(),
        });
    },

    /// Set the collision (push) radius for this entity (8-bit version).
    ///
    /// The raw operand is scaled by `field_scale` to produce a radius
    /// in field world units.
    SlidR {bank: Bank, radius: u8}  {
        let raw = u16::from(self.memory().read_u8(bank.id(), *radius));
        self.current_entity_mut().set_collision_radius(raw);
        let radius = f32::from(raw) * self.field_scale();
        self.send_movement(MovementCommand::SetCollisionRadius {
            entity: self.entity_idx(),
            radius,
        });
    },

    /// Set the collision (push) radius for this entity (16-bit version).
    /// Unused in FF7. Correct behavior is unknown.
    SldR2 {bank: Bank, radius: u16}  {
        warn_state!(self, "unused opcode executed");
        let raw = self.memory().read_u16(bank.id(), *radius);
        self.current_entity_mut().set_collision_radius(raw);
        let radius = f32::from(raw) * self.field_scale();
        self.send_movement(MovementCommand::SetCollisionRadius {
            entity: self.entity_idx(),
            radius,
        });
    },

    /// Set the interaction (talk) radius for this entity (8-bit version).
    ///
    /// The raw operand is scaled by `field_scale` to produce a radius
    /// in field world units.
    TalkR {bank: Bank, radius: u8}  {
        let raw = self.memory().read_u8(bank.id(), *radius);
        let radius = f32::from(raw) * self.field_scale();
        self.send_entity(EntityCommand::SetTalkRadius {
            entity: self.entity_idx(),
            radius,
        });
    },

    /// Set the interaction (talk) radius for this entity (16-bit version).
    ///
    /// The raw operand is scaled by `field_scale` to produce a radius
    /// in field world units.
    TlkR2 {bank: Bank, radius: u16}  {
        let raw = self.memory().read_u16(bank.id(), *radius);
        let radius = f32::from(raw) * self.field_scale();
        self.send_entity(EntityCommand::SetTalkRadius {
            entity: self.entity_idx(),
            radius,
        });
    },

    /// Set absolute movement speed for this entity.
    ///
    /// The raw speed value is scaled by `field_scale` to produce a raw
    /// fp8 speed, then converted to field units per second at 30 FPS.
    MSped {bank: Bank, speed: u16}  {
        let value = self.memory().read_u16(bank.id(), *speed);
        let speed = f32::from(value) * self.field_scale() * (30.0 / 256.0);
        self.send_movement(MovementCommand::SetMovementSpeed {
            entity: self.entity_idx(),
            speed,
        });
    },

    /// Enables or disables slip. Raw 1 = enabled, raw 0 = disabled.
    /// Slip limits the player's wall-sliding collision angle to 33.75°.
    Slip {setting: BinarySwitch}  {
        self.send_movement(MovementCommand::SetSlipState {
            entity: self.entity_idx(),
            enabled: setting.enabled(),
        });
    },

    /// Walk toward target with collision. Blocks until arrival.
    /// Auto-selects walk or run animation based on speed threshold.
    Move {banks: BankPair, x: i16, y: i16}  {
        let resolved_x = self.memory().read_i16(banks.high(), *x);
        let resolved_y = self.memory().read_i16(banks.low(), *y);
        let target = MoveTarget::Position { x: f32::from(resolved_x), y: f32::from(resolved_y) };
        self.send_movement(MovementCommand::MoveEntity {
            entity: self.entity_idx(),
            target,
            speed: MovementSpeed::Entity,
            facing_locked: false,
            animation_suppressed: false,
        });
        self.wait_movement(MoveWaitTarget::Position { x: resolved_x, y: resolved_y });
    },

    /// Walk toward target with collision and locked facing. Blocks until
    /// arrival. The entity's visual facing direction is not updated by
    /// collision sliding. Does not auto-select walk/run animation.
    CMove {banks: BankPair, x: i16, y: i16}  {
        let resolved_x = self.memory().read_i16(banks.high(), *x);
        let resolved_y = self.memory().read_i16(banks.low(), *y);
        let target = MoveTarget::Position { x: f32::from(resolved_x), y: f32::from(resolved_y) };
        self.send_movement(MovementCommand::MoveEntity {
            entity: self.entity_idx(),
            target,
            speed: MovementSpeed::Entity,
            facing_locked: true,
            animation_suppressed: true,
        });
        self.wait_movement(MoveWaitTarget::Position { x: resolved_x, y: resolved_y });
    },

    /// Walk toward target with collision but without auto-selecting
    /// walk/run animation. Facing direction updates normally (unlike
    /// CMOVE). The script is responsible for setting up any animation
    /// before the move. Blocks until arrival.
    FMove {banks: BankPair, x: i16, y: i16}  {
        let resolved_x = self.memory().read_i16(banks.high(), *x);
        let resolved_y = self.memory().read_i16(banks.low(), *y);
        let target = MoveTarget::Position { x: f32::from(resolved_x), y: f32::from(resolved_y) };
        self.send_movement(MovementCommand::MoveEntity {
            entity: self.entity_idx(),
            target,
            speed: MovementSpeed::Entity,
            facing_locked: false,
            animation_suppressed: true,
        });
        self.wait_movement(MoveWaitTarget::Position { x: resolved_x, y: resolved_y });
    },

    /// Move toward another entity's current position. The host
    /// re-evaluates the target entity's position and collision radius every
    /// frame, providing dynamic chase/follow behavior. If the target has no
    /// known position, the opcode is skipped without yielding.
    ///
    /// The original game checks arrival in squared space:
    /// `threshold = (own_radius + target_radius)^2 + 0x1000`.
    /// The `0x1000` (4096) constant adds slack so entities stop before
    /// visually overlapping. We pass a pre-computed arrival slack
    /// (`sqrt(4096) * field_scale`) so the host can recompute the full
    /// stop distance each frame using current collision radii.
    MovA {entity: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        if self.entity_position(&target_entity).is_none() {
            self.continue_now();
            return;
        };
        // sqrt(4096) * field_scale — pre-computed arrival slack in field units.
        let arrival_slack = 4096_f32.sqrt() * self.field_scale();

        let wait_target = MoveWaitTarget::Entity { entity: target_entity.clone() };
        self.send_movement(MovementCommand::MoveEntity {
            entity: self.entity_idx(),
            target: MoveTarget::Entity { entity: target_entity, arrival_slack },
            speed: MovementSpeed::Entity,
            facing_locked: false,
            animation_suppressed: false,
        });
        self.wait_movement(wait_target);
    },

    /// Move toward a party member's current position. The host
    /// re-evaluates the target entity's position and collision radius every
    /// frame, providing dynamic chase/follow behavior. If the party slot
    /// cannot be resolved or the target has no known position, the opcode
    /// is skipped without yielding.
    ///
    /// Uses the same arrival slack as [`MovA`]: the original game checks
    /// `(own_radius + target_radius)^2 + 0x1000` in squared raw units.
    PMovA {party_slot: PartySlot}  {
        let Some(target_entity) = self.party_entity_from_slot(party_slot) else {
            self.continue_now();
            return;
        };
        if self.entity_position(&target_entity).is_none() {
            self.continue_now();
            return;
        };
        // sqrt(4096) * field_scale — pre-computed arrival slack in field units.
        let arrival_slack = 4096_f32.sqrt() * self.field_scale();

        let wait_target = MoveWaitTarget::Entity { entity: target_entity.clone() };
        self.send_movement(MovementCommand::MoveEntity {
            entity: self.entity_idx(),
            target: MoveTarget::Entity { entity: target_entity, arrival_slack },
            speed: MovementSpeed::Entity,
            facing_locked: false,
            animation_suppressed: false,
        });
        self.wait_movement(wait_target);
    },

    /// Parabolic jump to a target position. Blocks until landing.
    Jump {xy_banks: BankPair, th_banks: BankPair, x: i16, y: i16, walkmesh: i16, height: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let walkmesh = self.memory().read_i16(th_banks.high(), *walkmesh);
        let duration_frames = self.memory().read_u16(th_banks.low(), *height);
        let raw_walkmesh = u16::from_ne_bytes(walkmesh.to_ne_bytes());

        self.send_movement(MovementCommand::JumpEntity {
            entity: self.entity_idx(),
            x: f32::from(x),
            y: f32::from(y),
            walkmesh: raw_walkmesh,
            duration_frames,
        });
        self.wait_jump(JumpWaitTarget {
            x,
            y,
            walkmesh: raw_walkmesh,
        });
    },

    /// Start a ladder-climbing sequence. The entity moves vertically using
    /// the specified key for advancement.
    Lader {xy_banks: BankPair, zt_banks: BankPair, x: i16, y: i16, z: i16, walkmesh: u16, advance_key: LadderAdvanceKey, animation: u8, direction: u8, speed: u8}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let z = self.memory().read_i16(zt_banks.high(), *z);
        let walkmesh = self.memory().read_u16(zt_banks.low(), *walkmesh);
        let (forward_key, backward_key) = match advance_key {
            LadderAdvanceKey::DownUp => (LadderKey::Down, LadderKey::Up),
            LadderAdvanceKey::UpDown => (LadderKey::Up, LadderKey::Down),
            LadderAdvanceKey::RightLeft => (LadderKey::Right, LadderKey::Left),
            LadderAdvanceKey::LeftRight => (LadderKey::Left, LadderKey::Right),
        };
        self.send_movement(MovementCommand::ClimbLadder {
            entity: self.entity_idx(),
            x,
            y,
            z,
            walkmesh,
            forward_key,
            backward_key,
            animation: *animation,
            direction: FieldRotation::from_raw(*direction),
            speed: Ratio::from_reciprocal(u16::from(*speed), 1).as_f32(),
        });
        self.wait_ladder();
    },

    /// Set the entity's facing direction.
    Dir {bank: Bank, direction: u8}  {
        let resolved = self.memory().read_u8(bank.id(), *direction);
        self.send_movement(MovementCommand::SetEntityDirection {
            entity: self.entity_idx(),
            direction: FieldRotation::from_raw(resolved),
        });
    },

    /// Instantly face toward another entity's current position.
    ///
    /// The angle is computed once from both entities' positions. If either
    /// entity has no known position or both share the same XY, the opcode is
    /// skipped.
    DirA {entity: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let Some(rotation) = self.angle_toward(target_entity) else {
            return;
        };
        self.send_movement(MovementCommand::SetEntityDirection {
            entity: self.entity_idx(),
            direction: rotation,
        });
    },

    /// Instantly face toward the specified party character by character ID.
    ///
    /// The character is resolved via character bindings, falling back to
    /// the party leader (slot 0). The angle is computed once from both
    /// entities' positions. If the character cannot be resolved or positions
    /// are unavailable, the opcode is skipped.
    PDirA {character: CharacterId}  {
        let target_entity = self
            .character_bindings()
            .lookup(character)
            .cloned()
            .or_else(|| self.party_entity_from_slot(&PartySlot::First));

        let Some(target_entity) = target_entity else {
            return;
        };
        let Some(rotation) = self.angle_toward(target_entity) else {
            return;
        };

        self.send_movement(MovementCommand::SetEntityDirection {
            entity: self.entity_idx(),
            direction: rotation,
        });
    },

    /// Read a party member's facing direction by party slot index.
    Pgtdr {bank: Bank, party_slot: PartySlot, address: u8}  {
        let direction = self
            .party_entity_from_slot(party_slot)
            .map(|entity| self.entity_direction(&entity).raw())
            .unwrap_or(0);

        self.write_u8(bank.id(), *address, direction);
    },

    /// Read another entity's facing direction into a memory address.
    GetDir {bank: Bank, entity: u8, address: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let direction = self.entity_direction(&target_entity).raw();
        self.write_u8(bank.id(), *address, direction);
    },

    /// Lock or unlock the entity's facing direction against movement input.
    ///
    /// A non-zero operand locks it. Scripted turns still rotate the entity.
    FcFix {setting: BinarySwitch}  {
        self.send_movement(MovementCommand::SetEntityRotatableState {
            entity: self.entity_idx(),
            locked: setting.enabled(),
        });
    },

    /// Rotate to an explicit facing value.
    TurnGen {
        bank: Bank,
        rotation: u8,
        turn_side: TurnSide,
        duration: u8,
        interpolation: TurnInterpolation,
    }  {
        let rotation = self.memory().read_u8(bank.id(), *rotation);
        let duration = FrameDuration(u16::from(*duration));
        let motion = match interpolation {
            TurnInterpolation::Linear => InterpolationCurve::Linear,
            TurnInterpolation::Cosine => InterpolationCurve::Cosine,
        };

        self.send_movement(MovementCommand::TurnEntity {
            entity: self.entity_idx(),
            direction: FieldRotation::from_raw(rotation),
            turn_side: *turn_side,
            duration,
            motion,
        });
        self.wait(WaitCondition::turn());
    },

    /// TURN: Turns from the current facing to a 16-bit target that is not
    /// wrapped to one turn.
    ///
    /// The target counts 256 steps per turn, so values outside `0..=255` add
    /// full turns: stock target `0x400` spins four times. The sign of
    /// `target - facing` selects the direction.
    Turn {
        bank: Bank,
        target: u16,
        duration: u8,
        interpolation: TurnInterpolation,
    }  {
        let target = self.memory().read_i16(bank.id(), *target as i16);
        let duration = FrameDuration(u16::from(*duration));
        let motion = match interpolation {
            TurnInterpolation::Linear => InterpolationCurve::Linear,
            TurnInterpolation::Cosine => InterpolationCurve::Cosine,
        };

        self.send_movement(MovementCommand::TurnEntity {
            entity: self.entity_idx(),
            // The final facing is the target wrapped to one turn.
            direction: FieldRotation::from_raw(target as u8),
            turn_side: TurnSide::Unwrapped(target),
            duration,
            motion,
        });
        self.wait(WaitCondition::turn());
    },

    /// Turn toward another entity. The target angle is computed once from both
    /// entities' current positions and does not update during the turn.
    /// Uses cosine interpolation, matching the original game.
    TurA {
        entity: u8,
        duration: u8,
        turn_side: TurnSide,
    }  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let Some(rotation) = self.angle_toward(target_entity) else {
            return;
        };

        let duration = FrameDuration(u16::from(*duration));
        self.send_movement(MovementCommand::TurnEntity {
            entity: self.entity_idx(),
            direction: rotation,
            turn_side: *turn_side,
            duration,
            motion: InterpolationCurve::Cosine,
        });
        self.wait(WaitCondition::turn());
    },

    /// Turn toward a party slot. The party slot and target angle are resolved
    /// in the VM so the host does not need party-slot or entity awareness.
    /// The target angle is computed once and does not update during the turn.
    /// Uses cosine interpolation, matching the original game.
    PTurA {party_slot: PartySlot, duration: u8, turn_side: TurnSide}  {
        let Some(target_entity) = self.party_entity_from_slot(party_slot) else {
            return;
        };
        let Some(rotation) = self.angle_toward(target_entity) else {
            return;
        };

        let duration = FrameDuration(u16::from(*duration));
        self.send_movement(MovementCommand::TurnEntity {
            entity: self.entity_idx(),
            direction: rotation,
            duration,
            turn_side: *turn_side,
            motion: InterpolationCurve::Cosine,
        });
        self.wait(WaitCondition::turn());
    },

    /// Block until the current turn operation completes.
    /// All turn-related opcodes already block by default so this does nothing.
    /// We perform a no-op so we don't lock progress.
    TurnW {}  {
    },

    /// Place the entity using X/Y/Z, without explicit walkmesh triangle.
    Xyz {xy_banks: BankPair, z_banks: BankPair, x: i16, y: i16, z: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let z = self.memory().read_u16(z_banks.high(), *z);
        let z = i16::from_ne_bytes(z.to_ne_bytes());

        self.place_current_entity(x, y, Some(z), None);
    },

    /// Place the entity using X/Y and walkmesh triangle, without explicit Z.
    Xyi {xy_banks: BankPair, walkmesh_banks: BankPair, x: i16, y: i16, walkmesh: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let walkmesh = self.memory().read_u16(walkmesh_banks.high(), *walkmesh);

        self.place_current_entity(x, y, None, Some(walkmesh));
    },

    /// Place the entity at an absolute position and walkmesh.
    Xyzi {xy_banks: BankPair, zt_banks: BankPair, x: i16, y: i16, z: i16, walkmesh: u16}  {
        let resolved_x = self.memory().read_i16(xy_banks.high(), *x);
        let resolved_y = self.memory().read_i16(xy_banks.low(), *y);
        let resolved_z = self.memory().read_i16(zt_banks.high(), *z);
        let resolved_walkmesh = self.memory().read_u16(zt_banks.low(), *walkmesh);
        self.place_current_entity(
            resolved_x,
            resolved_y,
            Some(resolved_z),
            Some(resolved_walkmesh),
        );
    },

    /// Write an entity's X/Y/Z/walkmesh position to memory.
    ///
    /// If the target entity has no known position, writes zeroes.
    Axyzi {xy_banks: BankPair, zt_banks: BankPair, entity: u8, x_address: u8, y_address: u8, z_address: u8, walkmesh_address: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let (x, y, z, walkmesh) = self
            .entity_position(&target_entity)
            .map(|position| (position.x, position.y, position.z, position.walkmesh))
            .unwrap_or((0, 0, 0, 0));

        self.write_i16(xy_banks.high(), *x_address, x);
        self.write_i16(xy_banks.low(), *y_address, y);
        self.write_i16(zt_banks.high(), *z_address, z);
        self.write_u16(zt_banks.low(), *walkmesh_address, walkmesh);
    },

    /// Write an entity's X/Y position to memory.
    ///
    /// If the target entity has no known position, writes zeroes.
    GetAxy {banks: BankPair, entity: u8, x_address: u8, y_address: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let (x, y) = self
            .entity_position(&target_entity)
            .map(|position| (position.x, position.y))
            .unwrap_or((0, 0));

        self.write_u16(banks.high(), *x_address, x as u16);
        self.write_u16(banks.low(), *y_address, y as u16);
    },

    /// Write an entity's walkmesh ID into memory.
    GetAi {bank: Bank, entity: u8, address: u8}  {
        let target_entity = self.to_entity_index(usize::from(*entity));
        let walkmesh = self
            .entity_position(&target_entity)
            .map(|position| position.walkmesh)
            .unwrap_or(0);

        self.write_u16(bank.id(), *address, walkmesh);
    },

    /// Shift the entity's visual position by an offset.
    ///
    /// Movement type controls whether the offset is instant, linear, or cosine.
    Ofst {xy_banks: BankPair, zs_banks: BankPair, movement: OffsetMovementType, x: i16, y: i16, z: i16, duration: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let z = self.memory().read_i16(zs_banks.high(), *z);
        let duration = self.memory().read_u16(zs_banks.low(), *duration);
        let duration = FrameDuration(duration);

        let movement = match movement {
            OffsetMovementType::Instant => {
                self.current_entity_mut().runtime.completion.display_offset_complete = true;
                OffsetMovementType::Instant
            }
            OffsetMovementType::Linear(_) => {
                self.current_entity_mut().runtime.completion.display_offset_complete = false;
                OffsetMovementType::Linear(duration)
            }
            OffsetMovementType::Cosine(_) => {
                self.current_entity_mut().runtime.completion.display_offset_complete = false;
                OffsetMovementType::Cosine(duration)
            }
        };

        self.send_movement(MovementCommand::SetEntityDisplayOffset {
            entity: self.entity_idx(),
            movement,
            x,
            y,
            z,
        });
    },

    /// Block until the current display offset animation completes.
    OfstW {}  {
        if !self.current_entity().runtime.completion.display_offset_complete {
            self.wait(WaitCondition::display_offset());
        }
    },

    /// Lock or unlock a walkmesh to prevent/allow entity traversal.
    IdLck {walkmesh: u16, setting: BinarySwitch}  {
        self.send_movement(MovementCommand::SetWalkmeshCollisionState {
            walkmesh: *walkmesh,
            enabled: setting.enabled(),
        });
    },
);
