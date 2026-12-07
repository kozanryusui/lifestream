# Lifestream domain language

Lifestream describes the assets, scripts, and gameplay of Final Fantasy VII.
The authoring terms below distinguish editable game content from its native
containers and runtime instances.

## Assets and authoring

**Asset catalog**:
A collection of editable game definitions and their references. An installation
can supply a catalog, and a mod can change or extend it.

**Asset definition**:
The content that describes an asset independently of the scene instances that
use it.

**Asset identity**:
A stable name for a definition within a catalog namespace. It is distinct from
the asset's display name and its native numeric identity.

**Native identity**:
The numeric ID or resource name by which the PC game addresses content.

**Mod project**:
A catalog together with the target release, edits, and allocation decisions
needed to produce a mod.

**Compatibility profile**:
The supported content rules and limits of a particular game release.

## Fields and models

**Field**:
An explorable location with a background, camera, walkmesh, entities, scripts,
and local resource bindings.

**Field entity**:
A script owner in a field. It can control a model, an interaction, or scene logic.

**Field model binding**:
A field's selection of a model definition, animation slots, scale, and lighting.

**Animation clip**:
A sequence of poses for a compatible skeleton. Its apparent action depends on
the model, playback range, speed, and scene context.

**Location annotation**:
A named point or region used to describe a scene. It can associate a visual
feature with field placement and a walkmesh triangle.

## Battles

**Battle collection**:
A native scene record that groups enemy definitions, formations, attack records,
cameras, and AI programs.

**Formation**:
An encounter definition that selects an arena and places enemy actors with
startup rules.

**Enemy definition**:
An enemy's statistics, rewards, resistances, actions, and AI. The same native
enemy ID can have differing definitions in different battle collections.

**Battle actor**:
A party member or enemy instance participating in a battle.

**Attack definition**:
The mechanical and presentation settings for an attack.

**Action binding**:
An enemy definition's association of an attack with actor choreography and a
camera selection.

**Actor choreography**:
A model's program that coordinates motion, placement, presentation, result
delivery, and completion during a battle action.

**Battle arena**:
The geometry and presentation resources that form a battle's environment.

**Effect definition**:
The behavior that presents a battle or scene effect. Existing effects can be
referenced by mods; adding executable behavior is a separate change.
