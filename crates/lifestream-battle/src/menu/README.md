# Purpose

Own battle command focus and party status presentation.

# Responsibilities

- Project ready actors, learned spells, inventory and targets into menu choices.
- Emit command intents through battle admission.
- Advance resource display samples on the fixed battle clock.
- Present status rows, command windows, target cursors, the selection pointer and status markers above actors.

# Key Files

- [mod.rs](mod.rs) registers pause and input handling.
- [state/mod.rs](state/mod.rs) owns focus transitions and intent submission.
- [catalog.rs](catalog.rs) projects learned spells and available inventory entries.
- [projection.rs](projection.rs) derives choices from combat state.
- [hud/sample.rs](hud/sample.rs) advances resource and gauge samples.
- [hud/panel/mod.rs](hud/panel/mod.rs) presents party names and resource digits.
- [hud/bars.rs](hud/bars.rs) presents resource intervals and gauge fills.
- [hud/lists.rs](hud/lists.rs) presents list cells, costs and stock.
- [hud/help.rs](hud/help.rs) presents focused descriptions and recipient names.
- [hud/label.rs](hud/label.rs) presents `TARGET` labels above targetable enemies.
- [hud/pointer.rs](hud/pointer.rs) draws the `MARK.DAT` pointer above the command window owner or the Manipulate target.
- [hud/status_marker.rs](hud/status_marker.rs) draws Sleep and Silence icons and Death Sentence and Numb countdowns above actors.

# Integration Links

- [Battle ownership](../README.md)
- [UI toolkit](../../../lifestream-ui/src/README.md)

Fixed selection declares its actor, scene and resource reads through Bevy system
parameters. Input collection pipes semantic requests into the selection system.
Offscreen inspection invokes the same system through Bevy's cached runner.

All targeting defaults to group mode while the selected spell has remaining
uses. Page navigation buttons switch individual/group mode during targeting.
The list footer displays MP cost and remaining All uses; target hands follow
each selected recipient. Inspection accepts `--menu-input TICK:scope`.
