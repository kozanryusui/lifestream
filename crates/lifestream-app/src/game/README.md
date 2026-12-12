# Purpose

Own persistent game memory, world arrivals, the world map entrance shuffle and battle requests.

# Responsibilities

- Initialize memory and the item catalog from required kernel resources.
- Own the 30 Hz simulation clock, retain the New Game template and advance play time.
- Define the world arrival, the entrance shuffle and the battle request that scenes exchange.
- Route party memory changes through catalog-aware operations.
- Own native save filesystem access and browser/service contracts.

# Key Files

- [mod.rs](mod.rs) owns memory loading, replacement, and the play clock.
- [scene.rs](scene.rs) defines the world arrival.
- [encounter.rs](encounter.rs) defines the battle request of the field and the world map.
- [entrance.rs](entrance.rs) defines the entrance shuffle that the world map and the field exits apply.
- [cloud_loadout.rs](cloud_loadout.rs) retains Cloud's demonstration loadout; the transactions on party memory live in [`lifestream_state::rules`](../../../lifestream-state/src/rules/README.md).
- [save/mod.rs](save/mod.rs) exposes native filesystem access and browser/service messages.

# Integration Links

- [Source overview](../README.md)
- [Runtime catalog](../../../lifestream-state/src/catalog/README.md)
- [Menu consumers](../../../lifestream-menu/src/README.md)
- [Persistent memory](../../../lifestream-state/src/README.md)
