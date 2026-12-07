//! Advances menu resource display clocks and samples ATB on the fixed battle clock.
//!
//! Party actors own HP/MP display progress independently of committed result
//! snapshots. Two menu mutations run per 30 Hz update. Rendering interpolates
//! adjacent samples; explicit pause holds the menu clocks.

use crate::{
    combatant::{limit::LimitGauge, party::PartyMember},
    menu::state::MenuState,
    presentation::resources::DisplayedActor,
    status::periodic::PeriodicHp,
    turn::{atb::AtbState, clock::TimerHolds},
};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;

/// Retains menu progress for a resource channel between committed combat values.
pub(crate) struct ResourceChannel {
    /// Menu-owned preceding value in resource points multiplied by 256.
    pub(super) previous: u64,
    /// Menu-owned current value in resource points multiplied by 256.
    pub(super) current: u64,
    /// Displayed snapshot target in resource points multiplied by 256.
    pub(super) target: u64,
    /// Displayed snapshot maximum in resource points, supplying the movement rate.
    pub(super) maximum: u32,
}

impl ResourceChannel {
    /// Starts a channel at its initial displayed resource value.
    fn new(current: u32, maximum: u32) -> Self {
        let current = u64::from(current) * 256;
        Self {
            previous: current,
            current,
            target: current,
            maximum,
        }
    }

    /// Samples a committed resource and advances two menu mutations unless paused.
    fn advance(&mut self, current: u32, maximum: u32, paused: bool) {
        self.previous = self.current;
        self.target = u64::from(current) * 256;
        self.maximum = maximum;
        if paused {
            return;
        }
        // Menu mutations run at 60 Hz: two per 30 Hz tick, each at maximum*256/240 points multiplied by 256.
        let step = u64::from(maximum) * 256 / 240;
        for _ in 0..2 {
            self.current = if self.current < self.target {
                self.current.saturating_add(step).min(self.target)
            } else {
                self.current.saturating_sub(step).max(self.target)
            };
        }
    }
}

/// Retains actor-owned menu resources until party actor teardown.
#[derive(Component)]
pub(crate) struct PanelResources {
    /// Menu-owned HP channel following displayed result commits.
    pub(super) hp: ResourceChannel,
    /// Menu-owned MP channel following displayed result commits.
    pub(super) mp: ResourceChannel,
}

/// Retains adjacent ATB samples for render interpolation until actor teardown.
#[derive(Component)]
pub(crate) struct AtbSamples {
    /// Preceding gauge units in zero through 65535, snapped when command completion resets ATB.
    pub(super) previous: u16,
    /// Current actor gauge units in zero through 65535, authoritative after fixed completion.
    pub(super) current: u16,
}

/// Retains displayed Limit amounts between fixed menu samples.
#[derive(Component)]
pub(crate) struct LimitSamples {
    /// Menu-owned preceding Limit gauge units from zero through 255.
    pub(super) previous: u8,
    /// Menu-owned current displayed Limit gauge units.
    pub(super) current: u8,
}

/// Retains the selected-ready-actor color pulse until battle teardown.
#[derive(Component)]
pub(crate) struct SelectionPulse {
    /// Menu-owned preceding red channel in display-color byte units, zero through 180.
    pub(super) previous: f32,
    /// Menu-owned current red channel in display-color byte units, zero through 180.
    pub(super) current: f32,
    /// Menu-owned signed movement in display-color byte units per mutation, initially four.
    step: f32,
}

/// Retains the menu animation age independently of explicit pause.
#[derive(Component)]
pub(crate) struct MenuAge {
    /// Scene-owned elapsed menu mutations, wrapping after the 32-bit counter fills.
    pub(crate) mutations: u32,
}

impl MenuAge {
    /// Reports whether the Coin command shows and opens Throw.
    ///
    /// Coin and Throw alternate every 64 menu updates, about 1.07 seconds at 60 Hz;
    /// the phase starts on Throw.
    pub(crate) fn coin_throws(&self) -> bool {
        self.mutations & 0x40 == 0
    }
}

/// Installs menu samples in [`Last`] after displayed snapshots and timers exist.
pub(crate) fn initialize(
    mut commands: Commands,
    actors: Query<
        (Entity, &DisplayedActor, &AtbState, Option<&LimitGauge>),
        (With<PartyMember>, Without<PanelResources>),
    >,
    roots: Query<Entity, (With<MenuState>, Without<SelectionPulse>)>,
) {
    for (actor, displayed, atb, limit) in &actors {
        let limit = limit.map_or(0, |gauge| gauge.displayed);
        let vitals = &displayed.snapshot.vitals;
        commands.entity(actor).insert((
            PanelResources {
                hp: ResourceChannel::new(vitals.hp, vitals.hp_max),
                mp: ResourceChannel::new(u32::from(vitals.mp), u32::from(vitals.mp_max)),
            },
            AtbSamples {
                previous: atb.gauge.fill(),
                current: atb.gauge.fill(),
            },
            LimitSamples {
                previous: limit,
                current: limit,
            },
        ));
    }
    for root in &roots {
        commands.entity(root).insert((
            SelectionPulse {
                previous: 0.0,
                current: 0.0,
                step: 4.0,
            },
            MenuAge { mutations: 0 },
        ));
    }
}

/// Advances menu clocks in [`FixedUpdate`] after displayed commits and command completion.
///
/// ATB resets snap both samples to avoid interpolating a consumed gauge backward.
/// Explicit pause retains resource values and pulse while target snapshots refresh.
/// A displayed Limit gauge that becomes full plays sound 2. The HP target is
/// [`DisplayedActor::shown_hp`].
pub(crate) fn advance(
    mut sounds: MessageWriter<PlaySound>,
    mut roots: Query<(&TimerHolds, &mut SelectionPulse, &mut MenuAge)>,
    mut actors: Query<(
        &DisplayedActor,
        &AtbState,
        &mut PanelResources,
        &mut AtbSamples,
        &mut LimitSamples,
        Option<&LimitGauge>,
        Option<&PeriodicHp>,
    )>,
) {
    let Ok((holds, mut pulse, mut age)) = roots.single_mut() else {
        return;
    };
    age.mutations = age.mutations.wrapping_add(2);
    pulse.previous = pulse.current;
    if !holds.paused {
        for _ in 0..2 {
            pulse.current += pulse.step;
            if pulse.current > 176.0 {
                pulse.step = -pulse.step;
            }
            if pulse.current < 0.0 {
                pulse.current = 0.0;
                pulse.step = -pulse.step;
            }
        }
    }
    for (displayed, atb, mut resources, mut samples, mut limit, gauge, periodic) in &mut actors {
        let vitals = &displayed.snapshot.vitals;
        let preview = periodic.map_or(0, |periodic| periodic.preview());
        resources
            .hp
            .advance(displayed.shown_hp(preview), vitals.hp_max, holds.paused);
        resources
            .mp
            .advance(u32::from(vitals.mp), u32::from(vitals.mp_max), holds.paused);
        let fill = atb.gauge.fill();
        samples.previous = if fill < samples.current {
            fill
        } else {
            samples.current
        };
        samples.current = fill;
        limit.previous = limit.current;
        if !holds.paused {
            limit.current = gauge.map_or(0, |gauge| gauge.displayed);
            if limit.previous < 0xff && limit.current == 0xff {
                sounds.write(PlaySound::menu(SoundEffect::Id(2)));
            }
        }
    }
}
