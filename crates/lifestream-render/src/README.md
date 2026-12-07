# Purpose

Draw models, order the render layers and capture renderer output.

# Responsibilities

- Convert model geometry, materials, textures and motion assets for Bevy.
- Order cameras and render layers and remove unused camera passes.
- Capture offscreen output for development inspectors.
- Apply the window and anti-aliasing preferences.

# Key Files

- [lib.rs](lib.rs) exposes rendering modules.
- [model](model/README.md) owns model conversion and materials.
- [layer.rs](layer.rs) orders render layers and UI planes; [camera_passes.rs](camera_passes.rs) removes unused camera passes.
- [capture/mod.rs](capture.rs) writes inspector images.
- [graphics.rs](graphics.rs) applies the graphics preferences to the window and the window cameras; [`lifestream-ui` camera.rs](../../lifestream-ui/src/camera.rs) letterboxes the cameras to the game area of the selected aspect ratio.

# Integration Links

- [Core contracts](../../lifestream-app/src/README.md)
- [UI toolkit](../../lifestream-ui/src/README.md)
- [Application](../../../lifestream/src/README.md)
- [Field UI adapter](../../lifestream-field/src/ui/mod.rs)
- [World UI adapter](../../lifestream-worldmap/src/ui.rs)
