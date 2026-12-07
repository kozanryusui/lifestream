# World Effects

## Purpose

This directory owns world particles and actor shadows. The world scene owns their
lifetimes; render entities display the current simulation samples.

## Responsibilities

- Define named particle clips, palette rows, blend modes, and frame behavior.
- Define script burst motion and emit walking effects from physical actors.
- Load particle and shadow artwork during boot and attach their state to world scenes.
- Advance particles and recurring emitters during fixed world ticks.
- Present particles and ground shadows with scene-owned render assets.

## Key Files

- [Module entry](mod.rs) defines effect kinds and shared frame types.
- [Bursts](bursts/mod.rs) define and emit script-selected patterns.
- [Clips](clips/mod.rs) define particle atlas frames and behavior.
- [Particle state](particle.rs) advances clip playback and motion.
- [Plugin](plugin.rs) loads assets and applies script requests; [render](render/mod.rs) and [shadows](shadow/mod.rs) own display entities.

## Integration Links

- [World module](../README.md) orders fixed phases and scene acceptance.
- [World models](../model/mod.rs) select actor-specific effect rules.
