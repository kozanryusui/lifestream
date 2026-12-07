# Purpose

- Construct and redraw the Materia submenu surfaces.

# Responsibilities

- Render Materia details, stock, abilities, prompts, and exchange views.
- Own screen entities, clipped materials, and replaceable content regions.
- Derive visible content and cursor placement from typed screen state and resolved character data.

# Key Files

- [`spawn.rs`](./spawn.rs): screen and persistent entity construction.
- [`handles.rs`](./handles.rs): retained UI entity handles.
- [`change.rs`](./change.rs): typed redraw scopes selected from the active focus.
- [`refresh.rs`](./refresh.rs): content replacement and focus visibility.
- [`header.rs`](./header.rs): character and equipment summary.
- [`content.rs`](./content.rs), [`effects.rs`](./effects.rs), and [`detail.rs`](./detail.rs): materia details and effects.
- [`inventory.rs`](./inventory.rs): normal stock list.
- [`ability_list.rs`](./ability_list.rs) and [`check_grid.rs`](./check_grid.rs): Check surfaces and selected-ability status.
- [`exchange.rs`](./exchange.rs) and [`exchange_stock.rs`](./exchange_stock.rs): Exchange surfaces.
- [`cursor.rs`](./cursor.rs): active and retained-source cursor placement.

# Integration Links

- Materia screen: [`../README.md`](../README.md)
- Materia input: [`../input/README.md`](../input/README.md)
- UI framework: [`../../../../ui/README.md`](../../../../../lifestream-ui/src/README.md)
- Shared widgets: [`../../../widgets/README.md`](../../../widgets/README.md)
