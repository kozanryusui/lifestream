# Purpose

- Edit the graphics and language preferences in a screen with the Config layout.
- Open above the title screen and above Config, which hosts it on Assist.

# Responsibilities

- Own the Options windows, row selection, and input while `OptionsMenu` exists.
- Write display mode, aspect ratio, resolution, anti-aliasing and language changes to `Preferences` immediately. The next scene change applies a language; selecting one without installed files opens a message box.
- Offer only resolutions of the aspect ratio that fit the primary monitor and anti-aliasing levels that the GPU supports.
- Show the row of `OptionsExtraRow` above Language and report OK on it with `OptionsExtraRowActivated`.
- Close on Cancel; the hosts skip their input while the screen is open.

# Key Files

- [mod.rs](./mod.rs): screen state, opening, scheduling, and choice ranges.
- [input.rs](./input.rs): navigation, value changes, and closing.
- [render.rs](./render.rs): help text, rows, and hand cursor.

# Integration Links

- [Menu overview](../README.md)
- [Title screen](../title/README.md)
- [Config](../party/config/README.md)
- [Application preferences](../../../lifestream-app/src/preferences.rs)
- [Graphics consumers](../../../lifestream-render/src/graphics.rs)
