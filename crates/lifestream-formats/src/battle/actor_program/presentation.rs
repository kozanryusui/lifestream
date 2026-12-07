//! Decodes actor presentation instructions and their operands.
//!
//! The instruction parser supplies typed operations to the actor program compiler.
//! Runtime actor systems apply their effects and enforce resource bindings.

use super::super::Disappearance;

use binrw::BinRead;

/// Describes actor presentation operations.
#[derive(BinRead, Debug, Clone)]
#[br(little)]
pub enum ActorPresentation {
    /// Opcode 0x8e: Sets the presentation flag when its startup latch is clear.
    #[br(magic = 0x8eu8)]
    BeginPresentation,
    /// Opcode 0x8f: Clears the presentation flag.
    #[br(magic = 0x8fu8)]
    EndPresentation,
    /// Opcode 0x90: Applies a packed color to an indexed actor render object.
    #[br(magic = 0x90u8)]
    SetObjectColor {
        /// Authored selector byte interpreted by the consuming actor system.
        object: u8,
        /// Packed RGB555 color supplied by the stream.
        color: u16,
    },
    /// Opcode 0x91: Schedules a delayed white presentation effect.
    #[br(magic = 0x91u8)]
    WhiteFlash {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
    },
    /// Opcode 0x92: Sets the presentation latch.
    #[br(magic = 0x92u8)]
    SetPresentationLatch,
    /// Opcode 0x93: Schedules a screen-color ramp to white.
    #[br(magic = 0x93u8)]
    RampScreenColor,
    /// Opcode 0x96: Schedules attachment particles with the equipped weapon's offset.
    #[br(magic = 0x96u8)]
    ActorAttachment {
        /// Stream-owned age in 30 Hz ticks at which particle emission begins.
        start: u8,
        /// Stream-owned emission window and debris choice.
        #[br(map = GunfireWindow::from_raw)]
        window: GunfireWindow,
    },
    /// Opcode 0x97: Restores model scale and starts an appearance mode with a sound control.
    #[br(magic = 0x97u8)]
    Appearance {
        /// Disappearance that the actor plays.
        #[br(map = Disappearance::from_raw)]
        mode: Disappearance,
        /// Authored selector byte interpreted by the consuming actor system.
        sound: u8,
    },
    /// Opcode 0x98: Schedules an action message after an explicit delay.
    #[br(magic = 0x98u8)]
    ActionMessage {
        /// Stream-owned delay in 15 Hz visual updates before default-duration display.
        delay: u8,
    },
    /// Opcode 0x9b: Sets the presentation cue latch.
    #[br(magic = 0x9bu8)]
    SetCueLatch,
    /// Opcode 0x9c: Sets sound-effect channel 1 volume to 0x7f.
    #[br(magic = 0x9cu8)]
    RestoreSoundVolume,
    /// Opcode 0x9d: Starts a mode of the indexed presentation-effect family.
    #[br(magic = 0x9du8)]
    VisualFamily {
        /// Authored selector byte interpreted by the consuming actor system.
        mode: u8,
    },
    /// Opcode 0x9f: Clears the presentation cue latch.
    #[br(magic = 0x9fu8)]
    ClearCueLatch,
    /// Opcode 0xa1: Schedules target results with a starting delay and interval.
    #[br(magic = 0xa1u8)]
    DisplayResults {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        interval: u8,
    },
    /// Opcode 0xa3: Sets sound-effect channel 1 volume at once.
    #[br(magic = 0xa3u8)]
    SetSoundVolume {
        /// Target volume, 0x7f for full volume; larger values clamp to 0x7f.
        volume: u8,
    },
    /// Opcode 0xa4: Starts the acting actor's contracting aura with sound 0x1f0.
    #[br(magic = 0xa4u8)]
    ContractingAura,
    /// Opcode 0xa5: Starts the acting actor's orbiting aura with sound 0x1e9.
    #[br(magic = 0xa5u8)]
    OrbitingAura,
    /// Opcode 0xac: Selects the model that the next opcode 0xa2 loads and restores
    /// the displayed facing.
    #[br(magic = 0xacu8)]
    AppearanceMode {
        /// Model selector: Vincent's forms 0 through 3, or 0x0a for his own model.
        mode: u8,
    },
    /// Opcode 0xad: Schedules a visual at an actor attachment selector.
    #[br(magic = 0xadu8)]
    IndexedAttachment {
        /// Authored selector byte interpreted by the consuming actor system.
        attachment: u8,
        /// Stream-owned signed displacement along negative attachment Z in native battle units.
        offset: i16,
        /// Stream-owned age in 30 Hz ticks at which particle emission begins.
        start: u8,
        /// Stream-owned emission window and debris choice.
        #[br(map = GunfireWindow::from_raw)]
        window: GunfireWindow,
    },
    /// Opcode 0xb5: Schedules a model-relative flash sprite.
    #[br(magic = 0xb5u8)]
    GroundSprite {
        /// Signed displacement or position in native battle units, supplied by the stream.
        x: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        y: i16,
        /// Signed displacement or position in native battle units, supplied by the stream.
        z: i16,
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
        /// Signed Q12 camera-plane X scale supplied by the stream; also sets radial displacement.
        scale_x: i16,
        /// Signed Q12 camera-plane Y scale supplied by the stream.
        scale_y: i16,
    },
    /// Opcode 0xb7: Starts a model-dependent formation visual.
    #[br(magic = 0xb7u8)]
    FormationVisual,
    /// Opcode 0xb8: Clears display eligibility and suppresses the model.
    #[br(magic = 0xb8u8)]
    SuppressDisplay,
    /// Opcode 0xb9: Selects an executable action-camera variant.
    #[br(magic = 0xb9u8)]
    CameraVariant {
        /// Preset camera index; the executable table holds presets 0 through 102.
        variant: u8,
    },
    /// Opcode 0xbc: Selects a scene camera anchor.
    #[br(magic = 0xbcu8)]
    CameraAnchor {
        /// Authored selector byte interpreted by the consuming actor system.
        anchor: u8,
    },
    /// Opcode 0xbe: Sets the cue flag and schedules target animation event 4.
    #[br(magic = 0xbeu8)]
    TargetEvent {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
    },
    /// Opcode 0xbf: Changes an indexed visual-state byte.
    #[br(magic = 0xbfu8)]
    VisualState {
        /// Authored selector byte interpreted by the consuming actor system.
        index: u8,
        /// Authored selector byte interpreted by the consuming actor system.
        value: u8,
    },
    /// Opcode 0xc2: Schedules target-result and party resource snapshot presentation.
    #[br(magic = 0xc2u8)]
    ResultSnapshot {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
    },
    /// Opcode 0xc3: Marks the actor ready and starts its spin disappearance without red tint.
    #[br(magic = 0xc3u8)]
    Ready,
    /// Opcode 0xcb: Schedules a projected model-point color trail.
    #[br(magic = 0xcbu8)]
    ColorTrail {
        /// Model point that the trail follows; `None` (byte `0xff`) follows point 0.
        #[br(map = |point: u8| (point != 0xff).then_some(point))]
        attachment: Option<u8>,
        /// Raw projection parameter negated by trail setup.
        projection: u16,
        /// Authored five-bit red lane; the stream does not enforce its range.
        red: u8,
        /// Authored five-bit green lane; the stream does not enforce its range.
        green: u8,
        /// Authored five-bit blue lane; the stream does not enforce its range.
        blue: u8,
        /// Color decay divisor supplied by the stream; runtime requires nonzero.
        decay: u8,
        /// Number of emitted trail points supplied by the stream.
        points: u8,
    },
    /// Opcode 0xd7: Schedules an indexed actor visual timetable.
    #[br(magic = 0xd7u8)]
    TimedVisual {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
        /// Authored selector byte interpreted by the consuming actor system.
        visual: u8,
    },
    /// Opcode 0xd8: Schedules an actor-panned sound after a fixed delay.
    #[br(magic = 0xd8u8)]
    DelayedSound {
        /// Delay in 30 Hz visual ticks, supplied by the stream; counting continues during effect pause.
        delay: u8,
        /// Sound atlas identifier supplied by the stream.
        sound: u16,
    },
    /// Opcode 0xdb: Schedules an attachment visual without an indexed model attachment.
    #[br(magic = 0xdbu8)]
    AttachmentVisual {
        /// Stream-owned signed displacement along negative actor-local Z in native battle units.
        offset: i16,
        /// Stream-owned age in 30 Hz ticks at which particle emission begins.
        start: u8,
        /// Stream-owned emission window and debris choice.
        #[br(map = GunfireWindow::from_raw)]
        window: GunfireWindow,
    },
    /// Opcode 0xdc: Sets a scaled attachment or size parameter.
    #[br(magic = 0xdcu8)]
    AttachmentSize {
        /// Authored selector byte interpreted by the consuming actor system.
        selector: u8,
        /// Signed displacement or position in native battle units, supplied by the stream.
        value: i16,
    },
    /// Opcode 0xdd: Schedules particles using the actor's first socket and visual parameter.
    #[br(magic = 0xddu8)]
    ParticlesSocketA {
        /// Stream-owned age in 30 Hz ticks at which particle emission begins.
        start: u8,
        /// Stream-owned emission window and debris choice.
        #[br(map = GunfireWindow::from_raw)]
        window: GunfireWindow,
    },
    /// Opcode 0xde: Schedules particles using the actor's second socket and visual parameter.
    #[br(magic = 0xdeu8)]
    ParticlesSocketB {
        /// Stream-owned age in 30 Hz ticks at which particle emission begins.
        start: u8,
        /// Stream-owned emission window and debris choice.
        #[br(map = GunfireWindow::from_raw)]
        window: GunfireWindow,
    },
    /// Opcode 0xe0: Starts the acting actor's rising aura with sound 0x24.
    #[br(magic = 0xe0u8)]
    RisingAura,
    /// Opcode 0xe1: Requests a model appearance fade.
    #[br(magic = 0xe1u8)]
    Appear,
    /// Opcode 0xe2: Requests a model disappearance fade.
    #[br(magic = 0xe2u8)]
    Disappear,
    /// Opcode 0xe6: Starts the acting actor's expanding aura with sound 0x0d.
    #[br(magic = 0xe6u8)]
    ExpandingAura,
    /// Opcode 0xe7: Suppresses the model for zero and clears suppression for other values.
    #[br(magic = 0xe7u8)]
    Visibility {
        /// Stream-owned suppression control; zero suppresses, nonzero permits an eligible model.
        value: u8,
    },
    /// Opcode 0xea: Schedules an action message with its default duration.
    #[br(magic = 0xeau8)]
    DefaultActionMessage,
    /// Opcode 0xf0: Starts alternating model-point ground flashes.
    #[br(magic = 0xf0u8)]
    GroundFlash,
    /// Opcode 0xf6: Starts a formation visual for an eligible actor.
    #[br(magic = 0xf6u8)]
    EligibleFormationVisual,
    /// Opcode 0xf7: Clears the cue flag and schedules target animation event 4.
    #[br(magic = 0xf7u8)]
    TargetEventWithoutCue {
        /// Duration or delay in 30 Hz visual ticks, supplied by the stream.
        delay: u8,
    },
}

/// Selects how long a gun-fire emitter emits and whether it throws debris.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GunfireWindow {
    /// Emission length in battle frames; the control byte's low seven bits.
    pub frames: u8,
    /// Throws shells and sparks; bit `0x80` of the control byte clears it.
    pub debris: bool,
}

impl GunfireWindow {
    /// Decodes a control byte.
    pub fn from_raw(raw: u8) -> Self {
        Self {
            frames: raw & 0x7f,
            debris: raw & 0x80 == 0,
        }
    }
}
