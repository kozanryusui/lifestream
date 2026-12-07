# Purpose

Own timed battle messages and action labels emitted by actor and formation scripts.

# Responsibilities

- Retain messages in a display FIFO until their fixed countdowns finish.
- Expand numbers, actor names and kernel text references when commands start.
- Hold action scheduling at explicit message barriers until display drains.
- Present centered text and message tint, giving queued messages priority over action labels.
- Release an automatic turn after its last queued command completes.

# Key Files

- [mod.rs](mod.rs) owns selected messages and their countdowns.
- [text.rs](text.rs) resolves substitutions against scene and persistent state.
- [hud.rs](hud.rs) publishes window visibility, tint and text.
- [action/mod.rs](action/mod.rs) owns delayed action labels and their scope-bound lifetime.

# Integration Links

- [Battle ownership](../README.md)
- [Command scheduling](../mechanics/turn/command.rs)
- [AI admission](../mechanics/ai/admit.rs)
