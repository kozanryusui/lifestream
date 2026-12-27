# Purpose

World plugins load their required assets during boot and own scene entry, runtime,
and presentation systems. Accepted state lives in separate ECS resources for
terrain, actors, scripts, and presentation. Initialization installs fresh
logical resources, runs the first script pass, then restores actor control.
`WorldPhase` advances through `Load`, `InitVm`,
`InitAudio`, `InitEffects`, and `Ready`. An initialization
error leaves the current state unchanged. An accepted field handoff enters
`Exiting`.
The running state creates display entities and starts gameplay. The
simulation runs at 30 Hz; presentation interpolates at render FPS.
Ordinary table-backed field exits are checked before handoff. Vehicle travel and
Midgar Zolom pursuit run in accepted surface scenes.
Physical positions use Bevy Y-up vectors and angles use radians. Script and save
values convert at the scene boundary. Each visual entity carries
`WorldSceneEntity` and despawns when the world becomes inactive. Scene resources
remain stored during field gameplay and are replaced during the next world
initialization.
World autosaves retain memory, placement, and resource selection from the
running destination scene.

# Responsibilities

- Load required world families and display assets through their owning plugins.
- Own physical actors, terrain, movement, contacts, vehicle travel, and cameras.
- Run scripts against immediately queryable state and route other requests to owners.
- Present terrain, models, sky, navigation, dialog, audio, and fades from scene-owned state.
- Enter initialization from field, world, and save handoffs before gameplay.

# Key Files

- [mod.rs](lib.rs) registers the plugin and fixed phases.
- [lifecycle](lifecycle/mod.rs) loads family data and handles scene entry and exit.
- [vm](vm/mod.rs) hosts scripts; [session](session/mod.rs) owns physical actors; [entrance.rs](entrance.rs) refuses locked field entrances, redirects overridden ones, opens rider entrances to ridden chocobos and holds the state of the crater barrier.
- [vehicles](vehicles/README.md) owns boarding, placement, flight, and submarine travel; [chocobo](chocobo/mod.rs) owns route progress; [glacier](glacier/mod.rs) owns storms, snow, and guide poles; [zolom](zolom/mod.rs) owns marsh pursuit and trail.
- [dialog.rs](dialog.rs), [audio](audio/mod.rs), and [fade.rs](fade.rs) own presentation resources.
- [frame.rs](frame.rs) owns the world UI camera: uniform logical pixels for navigation, fade, snow, and dialogs, with the compact map anchored to the window's bottom-right corner.
- [terrain](terrain/mod.rs), [render](render/mod.rs), [model](model/mod.rs), [sky](sky/mod.rs), [navigation](navigation/mod.rs), and [effects](effects/README.md) load and present their assets.

# Integration Links

- [Application field handoffs](../../../lifestream/src/integration/world.rs)
- [Engine guide](README.md)
- [Model rendering](../../lifestream-render/src/model/README.md)
- [Resource formats](../../lifestream-formats/src/world/README.md)
