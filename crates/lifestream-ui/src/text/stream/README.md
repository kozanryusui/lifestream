# Purpose

- Drive field and world dialog text revelation, scrolling, selection, and glyph clipping on the fixed tick.

# Responsibilities

- Own dialog text revelation, scrolling, and choice selection.
- Coordinate pending text with window readiness and fixed player input; apply the field or world text rules.
- Clip visible glyphs and report text interaction outcomes.

# Key Files

- mod.rs: stream state; prepare.rs: pending text; update.rs: state machine; glyph.rs, scroll.rs, and clip.rs: rendering helpers.

# Integration Links

- Parent subsystem documentation: [README](../README.md)
