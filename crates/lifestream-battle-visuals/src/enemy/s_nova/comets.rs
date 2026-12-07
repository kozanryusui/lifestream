//! Plays Super Nova's twin `COMET_1` meshes.
//!
//! Each registration draws two copies of `COMET_1` at a native world point
//! that moves by a fixed native step after each draw. Both copies use the
//! direction basis of the step, turned by native Euler `(0x800, 0, 32 * age)`
//! for the first copy and `(0x800, 0, -32 * age)` for the second.
//!
//! | Main counter | Initial native XYZ | Native XYZ step | Draws | Q12 scale XYZ, start to end |
//! | ---: | --- | --- | ---: | --- |
//! | 236 | `(0, -5000, -10000)` | `(-1, 27, -54)` | 90 | `(0x1000, 0x1000, 0)` to `(0x1000, 0x1000, 0x1000)` |
//! | 326 | `(-150, -2550, -14900)` | `(-1, 27, -54)` | 90 | `0x1000` to 0 on every axis |
//! | 481 | `(0, 0, 12000)` | `(0, 0, -240)` | 85 | `0x3f00` to 0 on every axis |
//! | 616 | `(-15235, -6309, -4461)` | `(409, 169, 215)` | 95 | `(0x4f00, 0x4f00, 0x7e00)` held |
//! | 711 | `(0, 0, 25000)` | `(0, 0, -357)` | 100 | `(0x1000, 0x1000, 0x2000)` held |
//! | 871 | `(400, 800, 20000)` | `(-5, -10, -344)` | 60 | `(0x3000, 0x3000, 0x6000)` to 0 on every axis |
//!
//! # Scale
//!
//! On age `a` of a registration with `n` draws, the first copy's axis `k`
//! scale is `S[k] = start[k] + trunc((end[k] - start[k]) * a / n)` and the
//! second copy's is `S[k] - trunc(S[k] / 3)`. The last draw is age `n - 1`,
//! so the end scale is not reached.
//!
//! # Counter 616
//!
//! The main callback turns the start point `(-16492, 0, -4461)` and the end
//! point `(25600, 0, 16000)` by native Euler `(0, 0, 0x100)` with a Q12
//! matrix: `cos = trunc(0.92388 * 4096) = 3784` and
//! `sin = trunc(0.38268 * 4096) = 1567`. The turned X is
//! `trunc(x * 3784 / 4096)` and the turned Y `trunc(x * 1567 / 4096)`, which
//! gives the start `(-15235, -6309, -4461)` and the end `(23650, 9793, 16000)`.
//! The step is the difference divided by 95 with truncation:
//! `(38885, 16102, 20461) / 95 = (409, 169, 215)`.
//!
//! # Color
//!
//! The request's RGB control 32 converts to control `64` of 255. With the
//! black packed tint that every battle frame starts with (every Super Nova
//! worker that sets the tint sets it to black), a vertex shows
//! `source * 64 / 255`.
//!
//! # Coordinate space
//!
//! Native world `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE` in
//! the world-origin frame; native rotations `R` convert to `C * R * C` with
//! `C = diag(1, -1, -1)`.

use super::{super::super::direction_basis, stage};
use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12Vec3;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    recipe::{EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Identifies the `COMET_1` mesh by its resource number `0x30`.
const COMET: usize = 0x30;

/// Declares `COMET_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 100.
pub(super) const COMET_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 100.0,
    ..MeshSource::new(
        COMET,
        "ff7/data/battle/weapon/s_nova/comet_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Defines the display mix of request RGB control 32, which keeps `64 / 255` of the source color.
const DISPLAY_MIX: Vec4 = color::keep(color::modulation(32));

/// Holds a twin comet registration of the main callback.
struct Registration {
    /// Main counter of the first draw.
    counter: u32,
    /// Initial native world point.
    start: IVec3,
    /// Native world step after each draw.
    step: IVec3,
    /// Draw count.
    draws: i32,
    /// Q12 first-copy scale at age 0.
    from: IVec3,
    /// Q12 first-copy scale that age `draws` would reach.
    to: IVec3,
}

/// Lists the six registrations in counter order.
const REGISTRATIONS: [Registration; 6] = [
    Registration {
        counter: 236,
        start: IVec3::new(0, -5000, -10000),
        step: IVec3::new(-1, 27, -54),
        draws: 90,
        from: IVec3::new(0x1000, 0x1000, 0),
        to: IVec3::splat(0x1000),
    },
    Registration {
        counter: 326,
        start: IVec3::new(-150, -2550, -14900),
        step: IVec3::new(-1, 27, -54),
        draws: 90,
        from: IVec3::splat(0x1000),
        to: IVec3::ZERO,
    },
    Registration {
        counter: 481,
        start: IVec3::new(0, 0, 12000),
        step: IVec3::new(0, 0, -240),
        draws: 85,
        from: IVec3::splat(0x3f00),
        to: IVec3::ZERO,
    },
    Registration {
        counter: 616,
        start: IVec3::new(-15235, -6309, -4461),
        step: IVec3::new(409, 169, 215),
        draws: 95,
        from: IVec3::new(0x4f00, 0x4f00, 0x7e00),
        to: IVec3::new(0x4f00, 0x4f00, 0x7e00),
    },
    Registration {
        counter: 711,
        start: IVec3::new(0, 0, 25000),
        step: IVec3::new(0, 0, -357),
        draws: 100,
        from: IVec3::new(0x1000, 0x1000, 0x2000),
        to: IVec3::new(0x1000, 0x1000, 0x2000),
    },
    Registration {
        counter: 871,
        start: IVec3::new(400, 800, 20000),
        step: IVec3::new(-5, -10, -344),
        draws: 60,
        from: IVec3::new(0x3000, 0x3000, 0x6000),
        to: IVec3::ZERO,
    },
];

/// Returns the twin comet meshes that start on a main counter.
pub(super) fn operations(counter: u32) -> Result<Vec<EffectOperation>> {
    let Some(registration) = REGISTRATIONS
        .iter()
        .find(|registration| registration.counter == counter)
    else {
        return Ok(Vec::new());
    };
    let basis = from_native_matrix(
        &direction_basis(registration.step.as_vec3())
            .context("Super Nova comet steps require a horizontal component")?,
    );
    Ok([1, -1]
        .into_iter()
        .map(|sign| EffectOperation::Mesh(copy(registration, &basis, sign)))
        .collect())
}

/// Builds the first (`sign` 1) or second (`sign` -1) copy of a registration.
fn copy(registration: &Registration, basis: &Quat, sign: i32) -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..registration.draws)
        .map(|age| {
            let scale = registration.from
                + (registration.to - registration.from) * age / registration.draws;
            let scale = if sign < 0 { scale - scale / 3 } else { scale };
            let point = registration.start + registration.step * age;
            MeshSample {
                transform: Transform {
                    translation: world(point),
                    rotation: *basis * euler_yxz(IVec3::new(0x800, 0, sign * 32 * age)),
                    scale: Q12Vec3(scale).to_vec3(),
                },
                display_mix: DISPLAY_MIX,
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(COMET),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
