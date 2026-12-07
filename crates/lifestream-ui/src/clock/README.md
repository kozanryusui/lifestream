# Purpose

- Render field countdown clocks and decimal counters inside dialog windows.

# Responsibilities

- Show clock glyphs in the window that the dialog host opened for the clock.
- Refresh displayed digits from timer state.
- Rebuild counter digits from the counter state of each dialog slot.

# Key Files

- mod.rs: clock state; systems.rs: clock request and timer updates; render.rs: glyph spawning; number.rs: counter state and glyphs; resource.rs: atlas metadata.

# Integration Links

- Parent subsystem documentation: [README](../README.md)
- Dialog host: [dialog](../dialog/README.md)
