//! Checks result delivery requests and displayed actor snapshots.
//!
//! Offscreen diagnostics read presentation-owned values after the requested
//! fixed updates. Pending requests remain visible until their adapters consume
//! them; resource checks distinguish live combat points from displayed points.

use crate::{
    actor::{
        appearance::{
            fade::TintFadeLease,
            status::{StatusScale, StatusTint},
            ActorDisplay, ActorMotionOffset, ActorTint, DisappearanceMode, ModelAppearance,
        },
        auxiliary::AuxiliaryLifetime,
        placement::ActorExtent,
        staging::HiddenActors,
        substream::{RenderSubstream, TextureScroll},
    },
    combatant::{state::LiveVitals, ActorIdentity},
    effect::{
        common::{assets::ImpactAssets, impacts::ImpactCatalog, FlashAssets},
        runtime::{
            completion::EffectReturned,
            invocation::{EffectInvocation, EffectPlacement, SpriteOrigin},
            EffectCursor,
        },
        screen::ScreenFlash,
        sprite::{Billboard, SpriteAnimation, SpriteFrameVisibility, SpriteGrowth, SpriteSequence},
    },
    presentation::{
        action::ActionPlayback,
        appearance::{ActorShake, DisappearanceFade, DisappearanceRequest, ModelVisibilityFade},
        completion::PlaybackFinished,
        flash::{attachment::DelayedActorFlash, ground::GroundFlashEmitter},
        impact::{delayed::DelayedImpact, timeline::ImpactInvocation},
        numbers::state::NumberDisplay,
        resources::{DisplayedActor, ResourceCommit},
        reveal::{NumberRequest, ReactionLease, ResultImpact},
        sound::{delayed::DelayedSound, SoundAnchor, SoundRequest},
    },
};
use lifestream_media::audio::{SfxClip, SoundOrder, SoundVoice, VoiceMode};
use lifestream_render::model::ModelMaterial;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Checks request identities, recipient lifetimes and displayed resource bounds.
pub(super) fn report(world: &mut World) -> Result<()> {
    let mut programs = world.query::<&ImpactCatalog>();
    for programs in programs.iter(world) {
        println!("common effect programs: {}", programs.entries.len());
    }
    let mut finished = world.query::<&PlaybackFinished>();
    println!(
        "completed playback scopes: {}",
        finished.iter(world).count()
    );
    let mut flash_assets = world.query::<&FlashAssets>();
    for assets in flash_assets.iter(world) {
        ensure!(
            assets.frames.len() == 8,
            "actor-flash sequence differs from eight frames"
        );
        ensure!(
            world
                .resource::<Assets<ModelMaterial>>()
                .get(&assets.material)
                .is_some(),
            "actor-flash material is absent"
        );
        for frame in &assets.frames {
            ensure!(
                world.resource::<Assets<Mesh>>().get(frame).is_some(),
                "actor-flash mesh is absent"
            );
        }
    }
    let mut ground_emitters = world.query::<&GroundFlashEmitter>();
    for emitter in ground_emitters.iter(world) {
        ensure!(
            emitter.age < 4 && emitter.scale.is_finite(),
            "ground-flash emitter state is invalid"
        );
        println!(
            "ground-flash emitter: age={} scale={:?}",
            emitter.age, emitter.scale
        );
    }
    let mut delayed_flashes = world.query::<&DelayedActorFlash>();
    for worker in delayed_flashes.iter(world) {
        ensure!(
            worker.local.is_finite() && worker.scale.is_finite() && worker.radial.is_finite(),
            "delayed actor flash input is non-finite"
        );
        println!(
            "delayed actor flash: remaining={} local={:?} scale={:?} radial={}",
            worker.remaining, worker.local, worker.scale, worker.radial
        );
    }
    let mut actor_sprites = world.query::<(
        &SpriteAnimation,
        Option<&SpriteGrowth>,
        &Billboard,
        &Transform,
        &ChildOf,
    )>();
    for (animation, growth, billboard, pose, parent) in actor_sprites.iter(world) {
        if let Some(growth) = growth {
            ensure!(
                growth.previous.is_finite()
                    && growth.current.is_finite()
                    && growth.step.is_finite(),
                "sprite growth is non-finite"
            );
        }
        ensure!(
            world.get::<ActionPlayback>(parent.parent()).is_some(),
            "actor sprite action scope is absent"
        );
        println!(
            "actor sprite: frame={} scale={:?} presented={:?} anchor={:?} camera_offset={:?} radial={}",
            animation.frame, growth.map_or(billboard.scale, |growth| growth.current),
            pose.scale, billboard.anchor, billboard.offset, billboard.radial
        );
    }
    let mut model_fades = world.query::<&ModelVisibilityFade>();
    for fade in model_fades.iter(world) {
        println!(
            "model visibility fade: actor={:?} remaining={}",
            fade.actor, fade.remaining
        );
    }
    let mut shakes = world.query::<&ActorShake>();
    for shake in shakes.iter(world) {
        ensure!(
            shake.origin_z.is_finite(),
            "actor shake origin is non-finite"
        );
        ensure!(
            shake.remaining <= 64,
            "actor shake count exceeds its lifetime"
        );
        println!(
            "actor shake: actor={:?} remaining={} origin_z={}",
            shake.actor, shake.remaining, shake.origin_z
        );
    }
    let mut flashes = world.query::<&ScreenFlash>();
    println!("screen flashes: {}", flashes.iter(world).count());
    let mut auxiliaries = world.query::<(
        Entity,
        &AuxiliaryLifetime,
        &GlobalTransform,
        &InheritedVisibility,
    )>();
    for (entity, lifetime, transform, visible) in auxiliaries.iter(world) {
        println!(
            "auxiliary model {entity:?}: age={}/{} translation={:?} visible={}",
            lifetime.age,
            lifetime.ticks,
            transform.translation(),
            visible.get()
        );
    }
    let mut offsets = world.query::<(&ActorIdentity, &ActorMotionOffset)>();
    for (identity, offset) in offsets.iter(world) {
        ensure!(
            offset.translation.is_finite() && offset.rotation.is_finite(),
            "actor presentation motion offset is non-finite"
        );
        println!(
            "actor {} motion offset: translation={:?} rotation={:?}",
            identity.id.value, offset.translation, offset.rotation
        );
    }
    let hidden: Vec<_> = world
        .query::<&HiddenActors>()
        .iter(world)
        .flat_map(|lease| lease.actors.iter().cloned())
        .collect();
    let mut displays = world.query::<(Entity, &ActorIdentity, &ActorDisplay, &Visibility)>();
    for (entity, identity, display, visibility) in displays.iter(world) {
        ensure!(
            matches!(visibility, Visibility::Hidden)
                == (!display.eligible || display.suppressed || hidden.contains(&entity)),
            "actor display controls disagree with hierarchy visibility"
        );
        println!(
            "actor {} display: eligible={} suppressed={}",
            identity.id.value, display.eligible, display.suppressed
        );
    }
    let mut scrolls = world.query::<(&ActorIdentity, &TextureScroll, Has<RenderSubstream>)>();
    for (identity, scroll, running) in scrolls.iter(world) {
        println!(
            "actor {} texture scroll: offset={:?} running={running}",
            identity.id.value, scroll.offset
        );
    }
    let mut appearances =
        world.query::<(&ActorIdentity, &ModelAppearance, &ActorTint, &Visibility)>();
    for (identity, appearance, tint, visibility) in appearances.iter(world) {
        ensure!(
            tint.previous.is_finite() && tint.current.is_finite(),
            "actor tint sample is non-finite"
        );
        if let DisappearanceMode::Inactive { value } = &appearance.disappearance {
            ensure!(*value < 64, "actor disappearance selector exceeds six bits");
        }
        println!(
            "actor {} appearance: {:?} tint={:?} visibility={visibility:?}",
            identity.id.value, appearance.disappearance, tint.current
        );
    }
    let mut status_tints = world.query::<(&ActorIdentity, &StatusTint)>();
    for (identity, tint) in status_tints.iter(world) {
        ensure!(
            tint.previous.is_finite() && tint.current.is_finite(),
            "status tint sample is non-finite"
        );
        println!("actor {} status tint: {tint:?}", identity.id.value);
    }
    let mut leases = world.query::<&TintFadeLease>();
    for lease in leases.iter(world) {
        println!(
            "actor fade lease: age={}/{} actors={:?}",
            lease.age,
            lease.writes.len(),
            lease.actors
        );
    }
    let mut status_scales = world.query::<(&ActorIdentity, &StatusScale)>();
    for (identity, scale) in status_scales.iter(world) {
        println!("actor {} status scale: {scale:?}", identity.id.value);
    }
    let mut extents = world.query::<(&ActorIdentity, &ActorExtent)>();
    for (identity, extent) in extents.iter(world) {
        ensure!(extent.distance.is_finite(), "actor extent is non-finite");
        println!("actor {} extent: {}", identity.id.value, extent.distance);
    }
    let mut impact_assets = world.query::<&ImpactAssets>();
    for assets in impact_assets.iter(world) {
        let mut banks = BTreeMap::new();
        for ((bank, palette), frames) in &assets.bindings.frames {
            ensure!(!frames.is_empty(), "impact sprite has no frames");
            for frame in frames.iter() {
                for part in &frame.parts {
                    ensure!(
                        world.resource::<Assets<Mesh>>().get(&part.mesh).is_some(),
                        "impact mesh is absent"
                    );
                    ensure!(
                        world
                            .resource::<Assets<ModelMaterial>>()
                            .get(&part.material)
                            .is_some(),
                        "impact palette {palette} material is absent"
                    );
                }
            }
            if let Some(previous) = banks.insert(bank.0, frames.len()) {
                ensure!(
                    previous == frames.len(),
                    "impact palette bindings disagree on frame count"
                );
            }
        }
        for (bank, count) in banks {
            println!("impact resource C{:02}: {count} frames", bank + 1);
        }
    }
    let mut actors = world.query::<(&ActorIdentity, &LiveVitals, &DisplayedActor)>();
    for (identity, live, displayed) in actors.iter(world) {
        ensure!(
            displayed.snapshot.vitals.hp <= displayed.snapshot.vitals.hp_max
                && displayed.snapshot.vitals.mp <= displayed.snapshot.vitals.mp_max,
            "displayed resources exceed maxima"
        );
        println!(
            "actor {} displayed: HP {}/{} MP {}/{} status={:#010x}; live HP={} MP={}",
            identity.id.value,
            displayed.snapshot.vitals.hp,
            displayed.snapshot.vitals.hp_max,
            displayed.snapshot.vitals.mp,
            displayed.snapshot.vitals.mp_max,
            u32::from(&displayed.snapshot.statuses),
            live.0.hp,
            live.0.mp
        );
    }
    let mut commits = world.query::<(&ResourceCommit, &ChildOf)>();
    for (commit, parent) in commits.iter(world) {
        let action = world
            .get::<ActionPlayback>(parent.parent())
            .context("resource commit scope is absent")?;
        ensure!(
            action.resolved.id == commit.result.action,
            "resource commit belongs to another action"
        );
        ensure!(
            world.get::<DisplayedActor>(commit.actor).is_some(),
            "resource commit recipient is absent"
        );
        println!(
            "resource commit {:?}: remaining={} order={}",
            commit.result, commit.remaining, commit.order
        );
    }
    let mut numbers = world.query::<(&NumberRequest, &ChildOf)>();
    for (number, parent) in numbers.iter(world) {
        let action = world
            .get::<ActionPlayback>(parent.parent())
            .context("number request scope is absent")?;
        ensure!(
            action.resolved.id == number.result.action,
            "number request belongs to another action"
        );
        ensure!(
            world.get::<ActorIdentity>(number.target).is_some(),
            "number recipient is absent"
        );
        println!(
            "number request {:?}: target={:?} outcome={:?}",
            number.result, number.target, number.outcome
        );
    }
    let mut displays = world.query::<(&NumberDisplay, &Transform, &Visibility)>();
    for (number, transform, visibility) in displays.iter(world) {
        ensure!(
            number.age <= 11 && number.anchor.is_finite(),
            "number lifetime or attachment is invalid"
        );
        println!(
            "number display {:?}: age={} anchor={:?} screen-root={:?} visibility={visibility:?}",
            number.result, number.age, number.anchor, transform.translation
        );
    }
    let mut delayed_sounds = world.query::<&DelayedSound>();
    for worker in delayed_sounds.iter(world) {
        println!(
            "delayed actor sound: remaining={} sound={}",
            worker.remaining, worker.sound
        );
    }
    let mut sounds = world.query::<&SoundRequest>();
    for sound in sounds.iter(world) {
        match &sound.anchor {
            SoundAnchor::Actor { actor } => ensure!(
                world.get::<ActorIdentity>(*actor).is_some(),
                "sound recipient is absent"
            ),
            SoundAnchor::World { position } => {
                ensure!(position.is_finite(), "sound position is non-finite")
            }
            SoundAnchor::Fixed { pan } => {
                ensure!(pan.as_f32().is_finite(), "sound pan is non-finite")
            }
        }
        println!(
            "battle sound: anchor={:?} sound={} mode={:?}",
            sound.anchor, sound.sound, sound.mode
        );
    }
    let mut voices = world.query::<(&SoundVoice, &AudioPlayer<SfxClip>, &ChildOf)>();
    for (voice, player, parent) in voices.iter(world) {
        ensure!(
            world.get_entity(parent.parent()).is_ok(),
            "sound voice scope is absent"
        );
        let clip = world
            .resource::<Assets<SfxClip>>()
            .get(&player.0)
            .context("prepared sound voice clip is absent")?;
        ensure!(
            voice.mode != VoiceMode::Once || !clip.loops(),
            "finite sound voice retains loop metadata"
        );
        println!(
            "sound voice: sound={} mode={:?} looping={} pan={} sample-rate={} channels={} duration={:?}",
            voice.sound,
            voice.mode,
            clip.loops(),
            voice.pan.as_f32(),
            clip.sample_rate,
            clip.channel_count,
            clip.total_duration
        );
    }
    let mut impacts = world.query::<&ResultImpact>();
    for impact in impacts.iter(world) {
        ensure!(
            world.get::<ActorIdentity>(impact.target).is_some(),
            "impact recipient is absent"
        );
        println!(
            "result impact: target={:?} impact={}",
            impact.target, impact.impact
        );
    }
    let mut delays = world.query::<(&DelayedImpact, &ChildOf)>();
    for (delay, parent) in delays.iter(world) {
        ensure!(
            world.get::<ActionPlayback>(parent.parent()).is_some(),
            "delayed impact action scope is absent"
        );
        println!(
            "delayed impact: visual={:#04x} remaining={} owner={:?}",
            delay.visual, delay.remaining, delay.owner
        );
    }
    let mut timelines = world.query::<(
        &ImpactInvocation,
        Option<&EffectInvocation>,
        Option<&EffectCursor>,
        Option<&EffectReturned>,
        &EffectPlacement,
        &ChildOf,
    )>();
    for (impact, invocation, cursor, returned, placement, parent) in timelines.iter(world) {
        ensure!(
            world.get::<ActionPlayback>(parent.parent()).is_some(),
            "impact timeline action scope is absent"
        );
        if invocation.is_some() {
            let cursor = cursor.context("running impact has no effect cursor")?;
            ensure!(
                !cursor.finished() && returned.is_none(),
                "running impact has returned execution state"
            );
            let placement = &placement.captured;
            ensure!(
                placement.anchor.is_finite() && placement.radial.is_finite(),
                "impact timeline attachment is invalid"
            );
            println!(
                "impact timeline: visual={:#04x} next-age={} anchor={:?} radial={} mirrored={}",
                impact.visual,
                cursor.age,
                placement.anchor,
                placement.radial,
                placement.scale.x < 0.0
            );
        } else {
            ensure!(
                cursor.is_none() && returned.is_some(),
                "impact owner has no execution or return marker"
            );
            println!(
                "impact timeline: visual={:#04x} root-return=true",
                impact.visual
            );
        }
    }
    let mut sprites = world.query::<(&SpriteOrigin, &SpriteSequence, &ChildOf)>();
    for (origin, sequence, parent) in sprites.iter(world) {
        let Some(impact) = world.get::<ImpactInvocation>(parent.parent()) else {
            continue;
        };
        let scope = world
            .get::<ChildOf>(parent.parent())
            .context("impact owner has no action scope")?;
        ensure!(
            world.get::<ActionPlayback>(scope.parent()).is_some(),
            "impact sprite action scope is absent"
        );
        let frame = sequence
            .frames
            .get(sequence.frame)
            .context("impact sprite frame exceeds its bank")?;
        for (index, part) in sequence.parts.iter().enumerate() {
            let visibility = world
                .get::<SpriteFrameVisibility>(*part)
                .context("impact part has no frame gate")?;
            if let Some(current) = frame.parts.get(index) {
                let mesh = world
                    .get::<Mesh3d>(*part)
                    .context("impact part has no mesh")?;
                ensure!(
                    visibility.visible && mesh.0 == current.mesh,
                    "impact sprite clock differs from its mesh"
                );
                let billboard = world
                    .get::<Billboard>(*part)
                    .context("impact part has no placement")?;
                ensure!(
                    billboard.anchor.is_finite() && billboard.offset.is_finite(),
                    "impact sprite placement is invalid"
                );
                println!("impact sprite: visual={:#04x} frame={}/{} palette={} bank={} offset={:?} scale={:?} roll={} site={}", impact.visual, sequence.frame, sequence.frames.len(), origin.palette, origin.asset.0, billboard.offset, billboard.scale, billboard.roll, origin.site);
            } else {
                ensure!(
                    !visibility.visible,
                    "inactive impact part retains its frame gate"
                );
            }
        }
    }
    let mut disappearances = world.query::<&DisappearanceRequest>();
    let mut fades = world.query::<(&DisappearanceFade, &ChildOf)>();
    for (fade, parent) in fades.iter(world) {
        ensure!(
            world.get::<ActionPlayback>(parent.parent()).is_some(),
            "actor fade action scope is absent"
        );
        ensure!(
            world.get::<ActorIdentity>(fade.actor).is_some(),
            "actor fade recipient is absent"
        );
        println!(
            "actor fade: actor={:?} remaining={}",
            fade.actor, fade.remaining
        );
    }
    for request in disappearances.iter(world) {
        ensure!(
            world.get::<ActorIdentity>(request.actor).is_some(),
            "disappearance recipient is absent"
        );
        println!("disappearance request: actor={:?}", request.actor);
    }
    let mut leases = world.query::<&ReactionLease>();
    for lease in leases.iter(world) {
        println!("recipient lease {:?}: {:?}", lease.result, lease.program);
    }
    Ok(())
}

/// Prints the sound requests that producers spawned since the previous run.
///
/// The tick loop runs this after each fixed pass, so each line names the tick
/// that issued the request, its issue order and the slot that plays it. Lines
/// of a tick appear in issue order.
pub(super) fn log_sound_requests(
    In(tick): In<u32>,
    requests: Query<(&SoundRequest, &SoundOrder), Added<SoundRequest>>,
) {
    let mut issued: Vec<_> = requests.iter().collect();
    issued.sort_by_key(|(_, order)| order.sequence);
    for (request, order) in issued {
        println!(
            "sound tick {tick}: sound={:#x} slot={:?} mode={:?} order={}",
            request.sound, request.slot, request.mode, order.sequence
        );
    }
}
