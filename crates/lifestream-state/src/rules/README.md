# Purpose

Apply catalog-aware changes to persistent party memory.

# Responsibilities

- Change the roster, inventory, equipment, and materia through checked operations.
- Apply menu recovery, character progression and shop transactions to persistent memory.
- Recompute affected character vitals before returning successful mutations.

# Key Files

- [mod.rs](mod.rs) defines the transaction modules.
- [derived.rs](derived.rs) commits character HP and MP after party changes.
- [growth/mod.rs](growth.rs) commits EXP, AP and born materia in a batch.
- [reward.rs](reward.rs) inserts selected battle drops atomically.
- [materia](materia/README.md) owns materia placement and exchange.
- [menu_use](menu_use/README.md) owns item and spell use outside battle.
- [shop.rs](shop.rs) owns checked purchases and sales.

# Integration Links

- [Game memory](../README.md)
- [Runtime catalog](../catalog/README.md)
- [Menu consumers](../../../lifestream-menu/src/README.md)
- [Cloud loadout retention](../../../lifestream-app/src/game/cloud_loadout.rs)
