# Purpose

Own reward display progression, result input and gil/drop credit after battle ending.

# Responsibilities

- Admit input after panels open and advance displayed EXP from committed growth.
- Present windows, portraits, gauges and growth notices from fixed result state.
- Credit gil through a consumed remainder.
- Insert selected drops atomically and focus the failed row when capacity is insufficient.
- Publish completion for the source-return owner.

# Key Files

- [mod.rs](mod.rs) drives initialization, clocks and semantic input.
- [state.rs](state.rs) defines result phases and scene counters.
- [experience.rs](experience.rs) advances displayed EXP.
- [notices.rs](notices.rs) drives level, socket and mastered-copy clocks.
- [selection.rs](selection.rs) owns drop flags and cursor navigation.
- [credit.rs](credit.rs) applies gil and selected inventory rewards.
- [hud/mod.rs](hud/mod.rs) constructs windows and presents fixed result state.

# Integration Links

- [Ending](../mechanics/outcome/README.md)
- [Party transactions](../../../lifestream-app/src/game/party/README.md)
