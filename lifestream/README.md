# Lifestream Game Engine

This crate contains the main game implementation for the Lifestream project, a reimplementation of Final Fantasy 7 using the Bevy 0.20 game engine in Rust.

## Purpose

The `lifestream` crate:
- Implements the core game functionality
- Provides the Bevy integration layer
- Starts the game executable with Clap command-line parsing and stdout logging
- Translates parsed game data into playable content
- Handles rendering, input, audio, and game logic

## Architecture

The crate is organized into several modules:

- **field**: Implementation of the field system (exploration areas)
  - **background**: Rendering of pre-painted field backgrounds
  - **camera**: Field camera management
  - **movie**: Field movie playback state, WebM stream inspection, VP8 frame upload, movie camera packets, and composition controls
  - **model**: Field model loading and animation
  - **vm**: Field VM ownership, memory setup, and 30 fps script stepping
- **menu**: Field-to-menu transition ownership, menu pause state, and menu completion signaling
- **main_screen**: Boot main screen with the background and New Game selection
- **player_input**: Global semantic player and debug input state with configurable keyboard and gamepad bindings
- **save**: Lifestream autosave loading and writing for map transitions, plus startup field loading from executable CLI arguments
- **battle**: Combat system implementation (TBD)
- **world**: World map implementation (TBD)
- **menu**: Game-menu transition and modal pause systems

## Design Philosophy

The Lifestream engine:
- Uses Bevy ECS for game architecture
- Maintains a clean separation between game data and logic
- Translates raw formats into game-specific types
- Does not allow implementation details to leak back into data format definitions

## Game Systems

The engine implements several key systems from the original game:
- Field exploration and event system
- Map-transition autosaves stored as `.las` files
- Field VM integration with shared FF7 memory
- Battle mechanics
- Character progression
- World map navigation
- Menu and inventory management
- Materia and equipment systems

## Related Components

- **[Formats](../crates/lifestream-formats/README.md)**: Provides parsers for game data
- **[VFS](../crates/lifestream-vfs/README.md)**: Virtual file system for accessing game assets
- **[Tools](../tools/README.md)**: Inspection, generation and smoke test commands
