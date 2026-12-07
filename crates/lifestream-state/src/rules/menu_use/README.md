# Purpose

- Validate menu actions and coordinate atomic character effects and resource charges.

# Responsibilities

- Resolve item and spell eligibility, targeting, costs, and effects from authoritative character data.
- Apply beneficial effects and resource costs as guarded memory transactions.
- Expose inspection and execution outcomes to menus without owning presentation.

# Key Files

- [spell.rs](./spell.rs): borrowed learned ability, menu effect, and targeting policy resolution.
- [mod.rs](./mod.rs): source and target contracts, rejection reasons, and read-only availability.
- [item.rs](./item.rs): stack and context validation, item recovery, persistent effects, and field requests.
- [execute.rs](./execute.rs): spell formulas, current-state revalidation, and checked writeback.
- [recovery.rs](./recovery.rs): living HP/MP restoration and revival without requiring a caster.

# Integration Links

- [Game state](../../README.md)
- [Character state](../../../../../lifestream-state/src/character_state/README.md)
- [Memory transaction](../../../../../lifestream-state/src/character/recovery.rs)
- [Magic screen](../../../../../lifestream-menu/src/party/magic/README.md)

# Validation

- Potion maps to fixed living-HP recovery; Phoenix Down maps to recipient-maximum revival.
- Megalixir maps to living HP/MP recovery across the party with an item charge once.
- Tent adds a save-point availability rule before the same recovery and charge.
- Item dispatch must supply explicit effect definitions and context restrictions; battle effects do not imply menu usability.
- Recheck identities and resource availability at execution; pass all results and cost to memory together.
