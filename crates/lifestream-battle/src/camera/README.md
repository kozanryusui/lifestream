# Purpose

Own action camera execution and smooth battle view publication.

# Responsibilities

- Select the formation's camera bank and convert scene and actor camera metadata.
- Bind action actors and ordered result occurrences to camera coordinate recipes.
- Advance finite lane instructions, snapshot motion, live attachment tracking and polar motion at 30 Hz.
- Publish interpolated camera poses and release camera ownership on completion or failure.
- Compose effect-owned program views, eye/focus offsets, view rotations and focal lengths over the action view.

# Key Files

- [scene.rs](scene.rs) owns camera catalogs, formation poses and fixed view samples.
- [actor.rs](actor.rs) converts model camera factors, height and header anchors.
- [runtime/mod.rs](runtime/mod.rs) owns action-scoped eye and focus lane state.
- [runtime/advance.rs](runtime/advance.rs) starts programs and releases continuation.
- [present.rs](present.rs) presents the same interpolated view on both render passes.
- [modifier/mod.rs](modifier/mod.rs) owns finite effect-scoped offset, rotation and focal-length tracks.
- [words/mod.rs](words/mod.rs) executes typed effect camera programs.

# Integration Links

- [Battle ownership](../README.md)
- [Camera parser](../../../lifestream-formats/src/battle/camera/mod.rs)

Each action chooses a lane pair by action sequence modulo three. The executor
binds that pair's typed operations to scene actors, preserving repeated occurrence
slots in mapped actor selection. Snapshot motion captures endpoints; tracking
retains point identities and samples their fixed coordinates on every tick.

Pause and actor camera gates hold execution. Fixed camera settings retain the
formation view while action camera clocks run to completion. Terminal lanes wait
for their finite motion workers before releasing action continuation. Invalid
indices, durations, coordinates and instruction budgets log and cancel camera
playback. Camera failure leaves combat presentation eligible to continue.

Mandatory action views and stage `0x4e` override the Fixed setting. Recipient
selection without a battle lock overrides both: programs keep running while the
view blends toward the formation pose. Stage policy
stays local to scene presentation and leaves saved settings intact.

Rendering interpolates fixed translation and unit rotation endpoints on every
frame. A finished program moves to the scene root and holds its view: an action
camera until its action retires, a preset until the next camera selection, and
the victory camera until the battle ends. Without a held view, scene publication
blends eye and focus toward the selected formation pose. A finished word camera
leaves its last view on the rig, so that blend starts from it. Embedded effect word programs supply absolute views
before additive offsets. Executable preset scripts (`presets.rs`) open the
battle from the scene root with the formation's pre-battle selector, and actor
opcode `0xb9` restarts the scope camera on a preset. An action camera program
replaces the opening camera. The victory camera runs the bank's result scripts on the scene root.

Effects start finite eye and focus offset tracks in Bevy world units. Samples
repeat at 30 Hz for the declared duration. Presentation adds their interpolated
contributions over the action camera. Track world rotations then roll the
view: the world, eye and focus turn together and the camera aims with world up,
so a half turn shows the scene upside down. The view's focus distance interpolates
alongside its translation and rotation. Pause holds current samples; scope
cancellation or exhaustion removes the contribution. Invalid composed views log
and retire the affected track. Offset tails have their own lifetime after effect
root return and leave action camera continuation unchanged.

Word programs convert native coordinates during effect loading. Runtime maintains
independent eye and focus clocks and advances eye before focus at 30 Hz. Programs
support holds, coordinate changes, linear and distance motion, acceleration and
shaped and bent interpolation. Lanes can attach to auxiliary model points; their
offsets keep the program's frame axes. Word programs decode after fixed
model-point publication. Rendering interpolates translation, rotation and focus
distance. A terminator, finite cap, owner cancellation or fault removes the view.
Conflicting word controllers for a scene log and retire together. Duration-table
references report missing bindings during loading. Focal commands latch on the
word camera; focal tracks override them, and removal of both restores the
default focal length `0x200`.
