# Purpose

- Edit saved game settings and application audio/input preferences while field gameplay is paused.

- Editable MenuSettings exclude PHS membership and reserved configuration bytes.
# Responsibilities

- Edit memory-owned game settings and application-owned audio and input preferences.
- Own option selection, nested editors, previews, and binding capture.
- Render configuration feedback while leaving settings application to consumers.
- Open the graphics options with Assist on the root rows and pause Config input while they are open.

# Key Files

- [selection.rs](./selection.rs): typed rows, color channels, corners, and input devices.
- [refresh.rs](./refresh.rs): region invalidation and incremental presentation updates.
- [input.rs](./input.rs), [navigation.rs](./navigation.rs), and [state.rs](./state.rs) own selection, timing, and mutation.
- [render.rs](./render.rs), [root.rs](./root.rs), [editors.rs](./editors.rs), and [bindings.rs](./bindings.rs) draw windows and contents.
- [choices.rs](./choices.rs) resolves typed saved options.

# Integration Links

- [Party menu](../README.md)
- [Application preferences](../../../../lifestream-app/src/preferences.rs)
- [Graphics options](../../options/README.md)
- [Memory](../../../../lifestream-state/src/README.md)
