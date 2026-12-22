//! Party and character-state opcode handlers.
//!
//! Opcodes in this module manage the player's party composition and
//! character-state values:
//!
//! - **Party**: `PRTYP`/`PRTYM`/`PRTYE` add, remove, or replace members.
//!   `SPTYE`/`GTPYE` transfer field party IDs between persistent slots and
//!   script operands. Menu ordering stays independent of field ordering.
//!   `MMBUD`/`MMBLK`/`MMBUK` control character availability and lock state.
//!   Field party slots hold script identities. Availability, locks and the
//!   menu party hold real ones, which [`FF7Memory::seat`] translates.
//! - **HP/MP**: `HPUP`/`HPDWN`/`MPUP`/`MPDWN` modify character stats.
//!   `HMPMAX1`/`HMPMAX2`/`HMPMAX3` restore HP/MP to maximum.

use crate::command::{
    AnimationCommand, AnimationPlaybackMode, EntityCommand, FieldRotation, InterpolationCurve,
    MoveTarget, MovementCommand, MovementSpeed, PartyCommand,
};

use crate::current_context::CurrentContext;
use crate::entity::EntityIndex;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::runtime::{
    FollowerTurn, JoinChoreography, JoinFollower, PartyChoreography, PartyChoreographyKind,
    PartyChoreographyShared, SplitChoreography, SplitFollower,
};
use crate::script::ScriptPriority;
use lifestream_types::FrameDuration;

/// Animation id selected for walking during party follower movement.
const PARTY_CHOREOGRAPHY_WALK_ANIMATION: u8 = 1;
/// Animation id selected for running during party follower movement.
const PARTY_CHOREOGRAPHY_RUN_ANIMATION: u8 = 2;
/// Raw field-model animation id selected after party follower movement completes.
///
/// Party choreography movement uses explicit looped walk/run animations, so
/// follower completion must request raw animation id `0` before any final turn
/// or visibility change can leave the follower stationary.
const PARTY_CHOREOGRAPHY_IDLE_ANIMATION: u8 = 0;
/// Raw fp8 movement speed threshold where party choreography switches from walk to run.
const PARTY_CHOREOGRAPHY_RUN_THRESHOLD: u32 = 0x601;
/// Turn duration in frames used by party choreography helpers.
const PARTY_CHOREOGRAPHY_TURN_FRAMES: u16 = 0x10;
/// Turn phase that ends when the engine reports a turn of
/// [`PARTY_CHOREOGRAPHY_TURN_FRAMES`] requested in the same VM frame.
///
/// The requesting frame counts down once and the engine reports the turn
/// after its last step, so the turn ends `0x10 + 1` VM frames later.
const PARTY_CHOREOGRAPHY_TURN: FollowerTurn = FollowerTurn::Turning {
    remaining_frames: PARTY_CHOREOGRAPHY_TURN_FRAMES + 1,
};

/// Opcode kind that owns an active party choreography.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartyChoreographyOpcode {
    /// JOIN opcode choreography.
    Join,
    /// SPLIT opcode choreography.
    Split,
}

handlers!(
    self;
    /// Bind a playable character to this entity slot.
    ///
    /// Keeps both the emitted [`EntityCommand::SetEntityPC`] and the VM's
    /// internal character-to-entity map in sync. The field leader (first
    /// field party slot) receives a control command in script execution order.
    /// Camera mode remains unchanged.
    ///
    /// Party-targeting opcodes resolve the binding against current field slots.
    ///
    /// Non-leader characters become hidden, pass-through, and non-interactive
    /// unless a later script opcode changes those states.
    PC {character: CharacterId}  {
        let entity = self.entity_idx();
        let [leader, _, _] = self.memory().field_party_members();
        let is_party_leader = leader == *character;
        self.character_bindings_mut()
            .bind(*character, entity.clone());

        if is_party_leader {
            self.set_current_playable_entity(Some(entity.clone()));
            self.send_movement(MovementCommand::SetControllableEntity { entity: entity.clone() });
        }

        self.send_entity(EntityCommand::SetEntityPC {
            entity: entity.clone(),
            character: *character,
            is_party_leader,
        });

        if !is_party_leader {
            self.send_entity(EntityCommand::SetEntityVisibility {
                entity: entity.clone(),
                visible: false,
            });
            self.send_movement(MovementCommand::SetEntitySolid {
                entity: entity.clone(),
                solid: false,
            });
            self.send_entity(EntityCommand::SetModelInteractive {
                entity,
                interactive: false,
            });
        }
    },

    /// Reads the character occupying a menu party slot.
    GetPc {bank: Bank, party_slot: PartySlot, address: u8}  {
        let character = match party_slot {
            PartySlot::First => self.memory().party_first(),
            PartySlot::Second => self.memory().party_second(),
            PartySlot::Third => self.memory().party_third(),
        };

        let raw = match self.memory().seat(character) {
            CharacterId::None | CharacterId::Blocked => 0xff,
            character => character.to_raw(),
        };
        self.write_u8(bank.id(), *address, raw);
    },

    /// Add a character to the active party and emit [`PartyCommand::PartyChanged`].
    PrtyP {character: CharacterId}  {
        let member = self.memory().seat(*character);
        self.memory().set_character_available(&member, true);
        // PRTYP refreshes control even when the character is already present.
        let mut party = self.memory().field_party_members();
        let already_present = party.iter().any(|member| member == character);
        if already_present {
            finish_party_change(self);
            return;
        }
        // Try adding the character into the first free slot.
        for member in &mut party {
            if matches!(member, CharacterId::None) {
                *member = *character;
                self.memory().set_field_party_members(party);
                finish_party_change(self);
                return;
            }
        }
        // Force the character into the last slot.
        party[2] = *character;
        self.memory().set_field_party_members(party);
        finish_party_change(self);
    },

    /// Remove a character from the active party and emit [`PartyCommand::PartyChanged`].
    ///
    /// The cleared field slot stays empty, preserving survivor positions.
    PrtyM {character: CharacterId}  {
        let mut party = self.memory().field_party_members();
        for member in &mut party {
            if member == character {
                *member = CharacterId::None;
            }
        }

        self.memory().set_field_party_members(party);
        finish_party_change(self);
    },

    /// Applies field party ordering, retaining members in `0xff` operand slots.
    PrtyE {first: CharacterId, second: CharacterId, third: CharacterId}  {
        self.memory().replace_field_party([*first, *second, *third]);
        finish_party_change(self);
    },

    /// Sets character availability for party selection from a non-inverted switch.
    /// Zero disables availability; nonzero enables it through [`BinarySwitch`].
    MmbUd {setting: BinarySwitch, character: CharacterId}  {
        let character = self.memory().seat(*character);
        self.memory()
            .set_character_available(&character, setting.enabled());
    },

    /// Lock a character on the PHS screen (cannot be moved by the player).
    MmbLk {character: CharacterId}  {
        let character = self.memory().seat(*character);
        self.memory().set_character_locked(&character, true);
    },

    /// Unlock a character on the PHS screen.
    MmbUk {character: CharacterId}  {
        let character = self.memory().seat(*character);
        self.memory().set_character_locked(&character, false);
    },

    /// Read a party member's full position (X/Y/Z/walkmesh) by slot index.
    /// Writes zeroes when the party slot or entity cannot be resolved.
    Pxyzi {xy_banks: BankPair, zt_banks: BankPair, party_slot: PartySlot, x_address: u8, y_address: u8, z_address: u8, walkmesh_address: u8}  {
        let (x, y, z, walkmesh) = self
            .party_entity_from_slot(party_slot)
            .and_then(|entity| self.entity_position(&entity))
            .map(|position| (position.x, position.y, position.z, position.walkmesh))
            .unwrap_or((0, 0, 0, 0));

        self.write_i16(xy_banks.high(), *x_address, x);
        self.write_i16(xy_banks.low(), *y_address, y);
        self.write_i16(zt_banks.high(), *z_address, z);
        self.write_u16(zt_banks.low(), *walkmesh_address, walkmesh);
    },

    /// Separate the party into independent walkers at specified positions.
    Split {x1_y1_banks: BankPair, d1_x2_banks: BankPair, y2_d2_banks: BankPair, x1: i16, y1: i16, d1: u8, x2: i16, y2: i16, d2: u8, speed: u8}  {
        if continue_party_choreography(self, PartyChoreographyOpcode::Split, *speed) {
            return;
        }

        let x1 = self.memory().read_i16(x1_y1_banks.high(), *x1);
        let y1 = self.memory().read_i16(x1_y1_banks.low(), *y1);
        let d1 = self.memory().read_u8(d1_x2_banks.high(), *d1);
        let x2 = self.memory().read_i16(d1_x2_banks.low(), *x2);
        let y2 = self.memory().read_i16(y2_d2_banks.high(), *y2);
        let d2 = self.memory().read_u8(y2_d2_banks.low(), *d2);

        let mut split = SplitChoreography {
            shared: party_choreography_shared(self),
            followers: [
                split_follower(self.party_entity_from_slot(&PartySlot::Second), x1, y1, d1),
                split_follower(self.party_entity_from_slot(&PartySlot::Third), x2, y2, d2),
            ],
        };

        start_split_choreography(self, &mut split, *speed);
        if advance_split_choreography(self, &mut split) {
            finish_party_choreography(self, &split.shared);
        } else {
            let owner = self.entity_idx();
            let priority = self.priority();
            let opcode_pc = self.executing_pc();
            store_party_choreography(
                self,
                owner,
                priority,
                opcode_pc,
                PartyChoreographyKind::Split(split),
            );
        }
    },

    /// Merge split party members back into the leader's position.
    Join {speed: u8}  {
        if continue_party_choreography(self, PartyChoreographyOpcode::Join, *speed) {
            return;
        }

        let mut join = JoinChoreography {
            shared: party_choreography_shared(self),
            followers: [
                join_follower(self.party_entity_from_slot(&PartySlot::Second)),
                join_follower(self.party_entity_from_slot(&PartySlot::Third)),
            ],
        };

        start_join_choreography(self, &mut join);
        if advance_join_choreography(self, &mut join, *speed) {
            finish_party_choreography(self, &join.shared);
        } else {
            let owner = self.entity_idx();
            let priority = self.priority();
            let opcode_pc = self.executing_pc();
            store_party_choreography(
                self,
                owner,
                priority,
                opcode_pc,
                PartyChoreographyKind::Join(join),
            );
        }
    },

    /// Applies bank-resolved field party ordering using the `PRTYE` sentinel rules.
    /// Invalid character bytes are mapped to [`CharacterId::None`] to avoid
    /// invalid party member values.
    SPtyE {first_banks: BankPair, second_banks: BankPair, first_character: u8, second_character: u8, third_character: u8}  {
        let first_raw = self.memory().read_u8(first_banks.high(), *first_character);
        let second_raw = self.memory().read_u8(first_banks.low(), *second_character);
        let third_raw = self.memory().read_u8(second_banks.high(), *third_character);

        let first_character = CharacterId::from_raw(first_raw).unwrap_or(CharacterId::None);
        let second_character = CharacterId::from_raw(second_raw).unwrap_or(CharacterId::None);
        let third_character = CharacterId::from_raw(third_raw).unwrap_or(CharacterId::None);

        self.memory().replace_field_party([first_character, second_character, third_character]);
        finish_party_change(self);
    },

    /// Writes field party IDs to script memory, encoding empty slots as `0xff`.
    GtPyE {first_banks: BankPair, second_banks: BankPair, first_character: u8, second_character: u8, third_character: u8}  {
        let [first_member, second_member, third_member] = self.memory().field_party_members().map(|member| {
            match member {
                CharacterId::None | CharacterId::Blocked => 0xff,
                character => character.to_raw(),
            }
        });

        self.write_u8(first_banks.high(), *first_character, first_member);
        self.write_u8(first_banks.low(), *second_character, second_member);
        self.write_u8(second_banks.high(), *third_character, third_member);
    },

    /// Restore HP/MP to maximum for active party members.
    /// Unused in FF7; the original runs the `HMPMAX3` handler.
    HmpMax1 {}  {
        warn_state!(self, "unused opcode executed");
        self.send_party(PartyCommand::SetHpMaxParty);
    },

    /// Restore HP/MP to maximum for active party members.
    /// Unused in FF7; the original runs the `HMPMAX3` handler.
    HmpMax2 {}  {
        warn_state!(self, "unused opcode executed");
        self.send_party(PartyCommand::SetHpMaxParty);
    },

    /// Restore HP/MP to maximum for active party members.
    HmpMax3 {}  {
        self.send_party(PartyCommand::SetHpMaxParty);
    },

    /// Fully restore HP and MP for all characters (not just active party).
    Mhmmx {}  {
        self.send_party(PartyCommand::FullHealAll);
    },

    /// Increase party member's HP.
    HpUp {bank: Bank, party_slot: PartySlot, value: u16}  {
        let value = self.memory().read_u16(bank.id(), *value);
        self.send_party(PartyCommand::IncreaseHp {
            party: *party_slot,
            value,
        });
    },

    /// Decrease party member's HP.
    HpDwn {bank: Bank, party_slot: PartySlot, value: u16}  {
        let value = self.memory().read_u16(bank.id(), *value);
        self.send_party(PartyCommand::DecreaseHp {
            party: *party_slot,
            value,
        });
    },

    /// Increase party member's MP.
    MpU {bank: Bank, party_slot: PartySlot, value: u16}  {
        let value = self.memory().read_u16(bank.id(), *value);
        self.send_party(PartyCommand::IncreaseMp {
            party: *party_slot,
            value,
        });
    },

    /// Decrease party member's MP.
    MpD {bank: Bank, party_slot: PartySlot, value: u16}  {
        let value = self.memory().read_u16(bank.id(), *value);
        self.send_party(PartyCommand::DecreaseMp {
            party: *party_slot,
            value,
        });
    },
);

/// Emits party-change commands and reassigns control to the new leader entity.
///
/// Party membership opcodes update field party slots after `PC` has bound
/// character ids to field entities. Field `nivgate`, entity 2, script 1
/// changes the party to Cloud with `PRTYE` after entity 6 has already run
/// `PC Cloud`, so the VM must refresh both party-slot lookups and the
/// controllable entity when slot 0 changes.
fn finish_party_change(context: &mut CurrentContext<'_, '_>) {
    context.memory().reconcile_menu_party_from_field();
    context.send_party(PartyCommand::PartyChanged);

    let Some(leader_entity) = context.party_entity_from_slot(&PartySlot::First) else {
        return;
    };

    context.set_current_playable_entity(Some(leader_entity.clone()));
    context.send_movement(MovementCommand::SetControllableEntity {
        entity: leader_entity,
    });
}

/// Continues an active party choreography when the current opcode owns it.
fn continue_party_choreography(
    context: &mut CurrentContext<'_, '_>,
    expected: PartyChoreographyOpcode,
    speed: u8,
) -> bool {
    let Some(choreography) = context.take_party_choreography() else {
        return false;
    };

    let owner_matches = choreography.owner == context.entity_idx()
        && choreography.priority == context.priority()
        && choreography.opcode_pc == context.executing_pc();
    let PartyChoreography {
        owner,
        priority,
        opcode_pc,
        kind,
    } = choreography;

    match (expected, kind) {
        (PartyChoreographyOpcode::Join, PartyChoreographyKind::Join(mut join)) if owner_matches => {
            if advance_join_choreography(context, &mut join, speed) {
                finish_party_choreography(context, &join.shared);
            } else {
                store_party_choreography(
                    context,
                    owner,
                    priority,
                    opcode_pc,
                    PartyChoreographyKind::Join(join),
                );
            }
        }
        (PartyChoreographyOpcode::Split, PartyChoreographyKind::Split(mut split))
            if owner_matches =>
        {
            if advance_split_choreography(context, &mut split) {
                finish_party_choreography(context, &split.shared);
            } else {
                store_party_choreography(
                    context,
                    owner,
                    priority,
                    opcode_pc,
                    PartyChoreographyKind::Split(split),
                );
            }
        }
        (_, kind) => {
            warn_state!(
                context,
                "party choreography blocked by active choreography owned by another context or opcode"
            );
            store_party_choreography(context, owner, priority, opcode_pc, kind);
        }
    }

    true
}

/// Stores active party choreography and retries the current opcode.
fn store_party_choreography(
    context: &mut CurrentContext<'_, '_>,
    owner: EntityIndex,
    priority: ScriptPriority,
    opcode_pc: usize,
    kind: PartyChoreographyKind,
) {
    context.set_party_choreography(PartyChoreography {
        owner,
        priority,
        opcode_pc,
        kind,
    });
    context.retry_current_opcode_and_yield();
}

/// Builds shared party choreography state from the current VM context.
fn party_choreography_shared(context: &CurrentContext<'_, '_>) -> PartyChoreographyShared {
    PartyChoreographyShared {
        leader: context.party_entity_from_slot(&PartySlot::First),
    }
}

/// Applies global state changes shared by SPLIT and JOIN startup.
fn start_party_choreography(
    context: &mut CurrentContext<'_, '_>,
    shared: &PartyChoreographyShared,
) {
    context.set_movement_control_enabled(false);
    context.send_movement(MovementCommand::MovementControl { enabled: false });

    if let Some(leader) = &shared.leader {
        context.send_movement(MovementCommand::SetEntitySolid {
            entity: leader.clone(),
            solid: false,
        });
    }
}

/// Restores global state shared by SPLIT and JOIN completion.
fn finish_party_choreography(
    context: &mut CurrentContext<'_, '_>,
    shared: &PartyChoreographyShared,
) {
    // Completion enables movement from the last `UC` setting, which a `UC` of
    // another script may have changed meanwhile.
    let enabled = context.user_control_enabled();
    context.set_movement_control_enabled(enabled);
    context.send_movement(MovementCommand::MovementControl { enabled });

    if let Some(leader) = &shared.leader {
        context.send_movement(MovementCommand::SetEntitySolid {
            entity: leader.clone(),
            solid: true,
        });
    }
}

/// Builds JOIN follower state from one resolved party slot.
fn join_follower(entity: Option<EntityIndex>) -> JoinFollower {
    match entity {
        Some(entity) => JoinFollower::active(entity),
        None => JoinFollower::complete(),
    }
}

/// Starts the turn phase for every active JOIN follower.
fn start_join_choreography(context: &mut CurrentContext<'_, '_>, join: &mut JoinChoreography) {
    start_party_choreography(context, &join.shared);

    let leader_position = join
        .shared
        .leader
        .clone()
        .and_then(|leader| context.entity_position(&leader));
    let Some(leader_position) = leader_position else {
        for follower in &mut join.followers {
            follower.turn = FollowerTurn::Complete;
            follower.movement_started = true;
            follower.movement_complete = true;
        }
        return;
    };

    for follower in &mut join.followers {
        let Some(entity) = follower.entity.clone() else {
            continue;
        };
        let Some(direction) = join_turn_direction(
            context,
            entity.clone(),
            leader_position.x,
            leader_position.y,
        ) else {
            follower.turn = FollowerTurn::Complete;
            continue;
        };

        context.send_movement(MovementCommand::TurnEntity {
            entity,
            direction,
            turn_side: TurnSide::Closest,
            duration: FrameDuration(PARTY_CHOREOGRAPHY_TURN_FRAMES),
            motion: InterpolationCurve::Linear,
        });
        follower.turn = PARTY_CHOREOGRAPHY_TURN;
    }
}

/// Advances active JOIN followers and returns whether the choreography completed.
fn advance_join_choreography(
    context: &mut CurrentContext<'_, '_>,
    join: &mut JoinChoreography,
    duration_frames: u8,
) -> bool {
    for follower in &mut join.followers {
        let Some(entity) = follower.entity.clone() else {
            continue;
        };

        follower.turn.advance();

        if matches!(follower.turn, FollowerTurn::Complete) && !follower.movement_started {
            start_join_follower_movement(
                context,
                join.shared.leader.clone(),
                follower,
                entity.clone(),
                duration_frames,
            );
        }

        if follower.movement_started
            && !follower.movement_complete
            && consume_movement_completion(context, entity.clone())
        {
            follower.movement_complete = true;
            play_party_follower_idle_animation(context, entity.clone());
            context.entity_mut(&entity).set_interactive(false);
            context.send_entity(EntityCommand::SetEntityVisibility {
                entity: entity.clone(),
                visible: false,
            });
            context.send_movement(MovementCommand::SetEntitySolid {
                entity: entity.clone(),
                solid: false,
            });
            context.send_entity(EntityCommand::SetModelInteractive {
                entity,
                interactive: false,
            });
        }
    }

    join.followers.iter().all(JoinFollower::is_complete)
}

/// Starts movement for one JOIN follower after its turn completes.
fn start_join_follower_movement(
    context: &mut CurrentContext<'_, '_>,
    leader: Option<EntityIndex>,
    follower: &mut JoinFollower,
    entity: EntityIndex,
    duration_frames: u8,
) {
    let leader_position = leader.and_then(|leader| context.entity_position(&leader));
    let follower_position = context.entity_position(&entity);
    let (Some(leader_position), Some(follower_position)) = (leader_position, follower_position)
    else {
        follower.movement_started = true;
        follower.movement_complete = true;
        return;
    };

    start_party_follower_movement(
        context,
        entity,
        follower_position.x,
        follower_position.y,
        leader_position.x,
        leader_position.y,
        duration_frames,
    );
    follower.movement_started = true;
}

/// Returns the facing angle from a JOIN follower toward the leader.
fn join_turn_direction(
    context: &CurrentContext<'_, '_>,
    follower: EntityIndex,
    leader_x: i16,
    leader_y: i16,
) -> Option<FieldRotation> {
    let follower_position = context.entity_position(&follower)?;
    let dx = i32::from(leader_x) - i32::from(follower_position.x);
    let dy = i32::from(leader_y) - i32::from(follower_position.y);
    FieldRotation::from_delta(dx, dy)
}

/// Builds SPLIT follower state from one resolved party slot.
fn split_follower(
    entity: Option<EntityIndex>,
    target_x: i16,
    target_y: i16,
    direction: u8,
) -> SplitFollower {
    match entity {
        Some(entity) => SplitFollower::active(entity, target_x, target_y, direction),
        None => SplitFollower::complete(),
    }
}

/// Starts the movement phase for every active SPLIT follower.
fn start_split_choreography(
    context: &mut CurrentContext<'_, '_>,
    split: &mut SplitChoreography,
    duration_frames: u8,
) {
    start_party_choreography(context, &split.shared);

    let leader_position = split
        .shared
        .leader
        .clone()
        .and_then(|leader| context.entity_position(&leader));
    let Some(leader_position) = leader_position else {
        for follower in &mut split.followers {
            follower.movement_complete = true;
            follower.turn = FollowerTurn::Complete;
        }
        return;
    };

    for follower in &mut split.followers {
        let Some(entity) = follower.entity.clone() else {
            continue;
        };

        context.send_movement(MovementCommand::SetEntityPosition {
            entity: entity.clone(),
            x: leader_position.x,
            y: leader_position.y,
            z: Some(leader_position.z),
            walkmesh: Some(leader_position.walkmesh),
        });
        start_party_follower_movement(
            context,
            entity,
            leader_position.x,
            leader_position.y,
            follower.target_x,
            follower.target_y,
            duration_frames,
        );
    }
}

/// Advances active SPLIT followers and returns whether the choreography completed.
fn advance_split_choreography(
    context: &mut CurrentContext<'_, '_>,
    split: &mut SplitChoreography,
) -> bool {
    for follower in &mut split.followers {
        let Some(entity) = follower.entity.clone() else {
            continue;
        };

        if !follower.movement_complete && consume_movement_completion(context, entity.clone()) {
            follower.movement_complete = true;
            play_party_follower_idle_animation(context, entity.clone());
            context.entity_mut(&entity).set_interactive(true);
            context.send_movement(MovementCommand::SetEntitySolid {
                entity: entity.clone(),
                solid: true,
            });
            context.send_entity(EntityCommand::SetModelInteractive {
                entity: entity.clone(),
                interactive: true,
            });
            context.send_movement(MovementCommand::TurnEntity {
                entity: entity.clone(),
                direction: FieldRotation::from_raw(follower.final_direction),
                turn_side: TurnSide::Closest,
                duration: FrameDuration(PARTY_CHOREOGRAPHY_TURN_FRAMES),
                motion: InterpolationCurve::Linear,
            });
            follower.turn = PARTY_CHOREOGRAPHY_TURN;
        }

        follower.turn.advance();
    }

    split.followers.iter().all(SplitFollower::is_complete)
}

/// Consumes movement completion for an arbitrary entity.
fn consume_movement_completion(context: &mut CurrentContext<'_, '_>, entity: EntityIndex) -> bool {
    let completion = &mut context
        .entity_mut(&entity)
        .runtime
        .completion
        .movement_complete;
    if *completion {
        *completion = false;
        return true;
    }
    false
}

/// Starts movement and presentation for one visible party follower.
fn start_party_follower_movement(
    context: &mut CurrentContext<'_, '_>,
    entity: EntityIndex,
    start_x: i16,
    start_y: i16,
    target_x: i16,
    target_y: i16,
    duration_frames: u8,
) {
    context
        .entity_mut(&entity)
        .runtime
        .completion
        .movement_complete = false;
    context.entity_mut(&entity).set_interactive(false);
    context.send_entity(EntityCommand::SetEntityVisibility {
        entity: entity.clone(),
        visible: true,
    });
    context.send_movement(MovementCommand::SetEntitySolid {
        entity: entity.clone(),
        solid: false,
    });
    context.send_entity(EntityCommand::SetModelInteractive {
        entity: entity.clone(),
        interactive: false,
    });

    let (raw_speed, movement_speed) =
        party_choreography_movement_speeds(start_x, start_y, target_x, target_y, duration_frames);
    context.send_animation(AnimationCommand::PlayAnimation {
        entity: entity.clone(),
        animation: party_choreography_movement_animation(raw_speed),
        speed: 1.0,
        mode: AnimationPlaybackMode::Loop,
    });
    context.send_movement(MovementCommand::MoveEntity {
        entity,
        target: MoveTarget::Position {
            x: f32::from(target_x),
            y: f32::from(target_y),
        },
        speed: MovementSpeed::Override {
            speed: movement_speed,
        },
        facing_locked: false,
        animation_suppressed: true,
    });
}

/// Requests [`AnimationCommand::PlayAnimation`] for the party follower idle loop.
fn play_party_follower_idle_animation(context: &mut CurrentContext<'_, '_>, entity: EntityIndex) {
    context.send_animation(AnimationCommand::PlayAnimation {
        entity,
        animation: PARTY_CHOREOGRAPHY_IDLE_ANIMATION,
        speed: 1.0,
        mode: AnimationPlaybackMode::Loop,
    });
}

/// Returns the raw speed and field-units-per-second speed for party choreography movement.
fn party_choreography_movement_speeds(
    start_x: i16,
    start_y: i16,
    target_x: i16,
    target_y: i16,
    duration_frames: u8,
) -> (u32, f32) {
    let distance = party_choreography_distance(start_x, start_y, target_x, target_y);
    let frames = u32::from(duration_frames).max(1);
    let raw_speed = distance.saturating_mul(0x100) / frames;
    let movement_speed = distance as f32 * 30.0 / frames as f32;
    (raw_speed, movement_speed)
}

/// Returns integer 2D distance in FF7 field units.
fn party_choreography_distance(start_x: i16, start_y: i16, target_x: i16, target_y: i16) -> u32 {
    let dx = i64::from(target_x) - i64::from(start_x);
    let dy = i64::from(target_y) - i64::from(start_y);
    ((dx.saturating_mul(dx) + dy.saturating_mul(dy)) as f64).sqrt() as u32
}

/// Selects the party choreography movement animation from the raw speed threshold.
fn party_choreography_movement_animation(raw_speed: u32) -> u8 {
    if raw_speed < PARTY_CHOREOGRAPHY_RUN_THRESHOLD {
        PARTY_CHOREOGRAPHY_WALK_ANIMATION
    } else {
        PARTY_CHOREOGRAPHY_RUN_ANIMATION
    }
}
