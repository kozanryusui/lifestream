# Purpose

- Render horizontal menu gauges and character-stat underbars through the UI toolkit.

# Responsibilities

- Draw experience, Limit, HP, and MP gauges from semantic styles and values.
- Own gauge materials and full-Limit color animation.
- Publish retained fill widths and colors for battle presentation.

# Key Files

- [`mod.rs`](./mod.rs): Semantic gauge styles and `LifestreamUi` drawing methods.
- [`draw.rs`](./draw.rs): Framed gauges and character-stat underbars.
- [`effect.rs`](./effect.rs): Full-Limit color-cycle component and update system.
- [`material.rs`](./material.rs): Framed gauge material and plugin registration.
- [`material.wesl`](./material.wesl): Palette-indexed frame sampling and gauge fill composition.

# Integration Links

- Parent UI module: [`../README.md`](../README.md)
- Party menu renderer: [`../../menu/party/README.md`](../../../lifestream-menu/src/party/README.md)
- Battle menu: [`../../battle/menu/README.md`](../../../lifestream-battle/src/menu/README.md)
