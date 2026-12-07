//! Fade opcode handlers.
//!
//! - `FADE`: Start a screen fade and wait for completion.
//! - `NFADE`: Start a screen fade without waiting.
//! - `FADEW`: Wait for the active fade to complete.

use crate::command::FadeCommand;
use crate::host::{FieldOperation, OperationStatus};

use crate::current_context::CurrentContext;
use crate::handler_macros::handlers;
use crate::opcode::*;
use crate::wait_condition::WaitCondition;
use lifestream_types::{FadeProfile, FrameDuration, TimedFadeKind};

fn clamp_fade_speed(speed: u16) -> u16 {
    speed.max(1)
}

fn normalized_initial_progress(initial_progress: u8) -> f32 {
    f32::from(initial_progress) / 255.0
}

fn ceil_div_u16(numerator: u16, denominator: u16) -> u16 {
    let numerator = u32::from(numerator);
    let denominator = u32::from(denominator.max(1));
    let frames = numerator.div_ceil(denominator);
    frames.min(u32::from(u16::MAX)) as u16
}

fn timed_fade_profile(
    kind: TimedFadeKind,
    duration_frames: u16,
    initial_progress: u8,
) -> FadeProfile {
    FadeProfile::Timed {
        kind,
        duration: FrameDuration(duration_frames.max(1)),
        initial_progress: normalized_initial_progress(initial_progress),
    }
}

fn fade_profile_from_fade_opcode(
    fade_type: &FadeType,
    speed: u8,
    initial_progress: u8,
) -> FadeProfile {
    let speed = clamp_fade_speed(u16::from(speed));

    match fade_type {
        FadeType::ClearInstant => FadeProfile::ClearInstant,
        FadeType::InstantBlack => FadeProfile::InstantBlack,
        FadeType::ColorOverlayFadeIn => timed_fade_profile(
            TimedFadeKind::ColorOverlayFadeIn,
            ceil_div_u16(u16::from(initial_progress) + 1, speed),
            initial_progress,
        ),
        FadeType::ColorOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::ColorOverlayFadeOut,
            ceil_div_u16(0xffu16.saturating_sub(u16::from(initial_progress)), speed),
            initial_progress,
        ),
        FadeType::EngineBlackFadeLong => timed_fade_profile(
            TimedFadeKind::EngineBlackFadeLong,
            speed.saturating_sub(u16::from(initial_progress)).max(1),
            initial_progress,
        ),
        FadeType::AdditiveOverlayFadeIn => timed_fade_profile(
            TimedFadeKind::AdditiveOverlayFadeIn,
            ceil_div_u16(u16::from(initial_progress) + 1, speed),
            initial_progress,
        ),
        FadeType::AdditiveOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::AdditiveOverlayFadeOut,
            ceil_div_u16(0xffu16.saturating_sub(u16::from(initial_progress)), speed),
            initial_progress,
        ),
        FadeType::InverseOverlayFadeIn => timed_fade_profile(
            TimedFadeKind::InverseOverlayFadeIn,
            ceil_div_u16(u16::from(initial_progress) + 1, speed),
            initial_progress,
        ),
        FadeType::InverseOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::InverseOverlayFadeOut,
            ceil_div_u16(0xffu16.saturating_sub(u16::from(initial_progress)), speed),
            initial_progress,
        ),
        FadeType::InverseAdditiveFadeIn => timed_fade_profile(
            TimedFadeKind::InverseAdditiveFadeIn,
            ceil_div_u16(u16::from(initial_progress) + 1, speed),
            initial_progress,
        ),
        FadeType::InverseAdditiveFadeOut => timed_fade_profile(
            TimedFadeKind::InverseAdditiveFadeOut,
            ceil_div_u16(0xffu16.saturating_sub(u16::from(initial_progress)), speed),
            initial_progress,
        ),
        FadeType::NFadeSubtractive => timed_fade_profile(
            TimedFadeKind::LerpSubtractive,
            speed.saturating_sub(u16::from(initial_progress)).max(1),
            initial_progress,
        ),
        FadeType::NFadeMultiply => timed_fade_profile(
            TimedFadeKind::LerpMultiply,
            speed.saturating_sub(u16::from(initial_progress)).max(1),
            initial_progress,
        ),
    }
}

fn fade_profile_from_nfade_opcode(fade_type: &FadeType, target_frames: u16) -> FadeProfile {
    let target_frames = clamp_fade_speed(target_frames);

    match fade_type {
        FadeType::ClearInstant => FadeProfile::ClearInstant,
        FadeType::InstantBlack => FadeProfile::InstantBlack,
        FadeType::ColorOverlayFadeIn => timed_fade_profile(TimedFadeKind::ColorOverlayFadeIn, 1, 0),
        FadeType::ColorOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::ColorOverlayFadeOut,
            ceil_div_u16(0xff, target_frames),
            0,
        ),
        FadeType::EngineBlackFadeLong => {
            timed_fade_profile(TimedFadeKind::EngineBlackFadeLong, target_frames, 0)
        }
        FadeType::AdditiveOverlayFadeIn => {
            timed_fade_profile(TimedFadeKind::AdditiveOverlayFadeIn, 1, 0)
        }
        FadeType::AdditiveOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::AdditiveOverlayFadeOut,
            ceil_div_u16(0xff, target_frames),
            0,
        ),
        FadeType::InverseOverlayFadeIn => {
            timed_fade_profile(TimedFadeKind::InverseOverlayFadeIn, 1, 0)
        }
        FadeType::InverseOverlayFadeOut => timed_fade_profile(
            TimedFadeKind::InverseOverlayFadeOut,
            ceil_div_u16(0xff, target_frames),
            0,
        ),
        FadeType::InverseAdditiveFadeIn => {
            timed_fade_profile(TimedFadeKind::InverseAdditiveFadeIn, 1, 0)
        }
        FadeType::InverseAdditiveFadeOut => timed_fade_profile(
            TimedFadeKind::InverseAdditiveFadeOut,
            ceil_div_u16(0xff, target_frames),
            0,
        ),
        FadeType::NFadeSubtractive => FadeProfile::ColorLerp {
            kind: TimedFadeKind::LerpSubtractive,
            duration: FrameDuration(target_frames),
        },
        FadeType::NFadeMultiply => FadeProfile::ColorLerp {
            kind: TimedFadeKind::LerpMultiply,
            duration: FrameDuration(target_frames),
        },
    }
}

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Sends a fade request to the host.
    ///
    /// The host reports the fade as running from this request on, so `FADEW`
    /// waits for this fade only.
    fn push_fade(&mut self, r: u8, g: u8, b: u8, profile: FadeProfile) {
        self.host().fade(FadeCommand::Fade { r, g, b, profile });
    }
}

handlers!(
    self;
    /// Start a screen fade without blocking the calling entity.
    NFade {rg_banks: BankPair, bt_banks: BankPair, fade_type: FadeType, r: u8, g: u8, b: u8, target_frames: u16}  {
        let r = self.memory().read_u8(rg_banks.high(), *r);
        let g = self.memory().read_u8(rg_banks.low(), *g);
        let b = self.memory().read_u8(bt_banks.high(), *b);
        let target_frames = self.memory().read_u16(bt_banks.low(), *target_frames);
        let profile = fade_profile_from_nfade_opcode(fade_type, target_frames);
        self.push_fade(r, g, b, profile);
    },

    /// Start a screen fade without blocking; `FADEW` waits for it.
    Fade {rg_banks: BankPair, b_bank: LowNibbleBank, r: u8, g: u8, b: u8, speed: u8, fade_type: FadeType, initial_progress: u8}  {
        let r = self.memory().read_u8(rg_banks.high(), *r);
        let g = self.memory().read_u8(rg_banks.low(), *g);
        let b = self.memory().read_u8(b_bank.id(), *b);
        let profile = fade_profile_from_fade_opcode(fade_type, *speed, *initial_progress);
        self.push_fade(r, g, b, profile);
    },

    /// Block until the current screen fade completes.
    ///
    /// A complete fade lets the script continue in the same frame, so field
    /// `corelin` runs `NFADE 0`, `FADEW` and `MAPJUMP` in one frame.
    FadeW {}  {
        if self.host().status(FieldOperation::Fade) == OperationStatus::Running {
            self.wait(WaitCondition::fade());
            self.yield_now();
        }
    },
);
