//! Defines Sleep.
//!
//! [`Sleep`] runs a branch per result recipient, starting one tick apart. A
//! branch captures the recipient's first attachment and uses half of its
//! height as the center. The `SLIPL` mesh orbits the center on a shrinking
//! radius, rises, grows and spins faster, while sparkle quads appear around
//! the center.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the point; starts the mesh for 56 ages. It fades in over ages 0..=5. |
//! | 9..=31 | Starts two sparkle quads at random positions around the center each age. |
//! | 38 | Reveals the recipient's result; the mesh starts to fade, rise faster and grow faster. |
//! | 56 | Ends the branch after the age-55 mesh draw. |
//!
//! Sound `0x49` plays at the recipients on the first tick.
//!
//! Each quad's Q12 X and Y scale is the sum of the recipient's two shadow
//! scale words, narrowed to a signed 16-bit word, with a minimum of `0x1000`.
//! Its camera-ray offset is `-(scale >> 4)` native units. The quads use row 7
//! of the `SEFFECT1` palette: packed word `0x79c7 >> 6` is 487, less the
//! texture palette origin 480.

use crate::native::world;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares the `SLIPL` mesh and the sparkle quad atlas.
pub(crate) static SLEEP: EffectScript = EffectScript {
    name: "slipl",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/slipl.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
            // Native corner (-16, -32) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 2.56),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(0),
                // U advances by 32 texels per age on row 0.
                frames: &[
                    [0, 0],
                    [32, 0],
                    [64, 0],
                    [96, 0],
                    [128, 0],
                    [160, 0],
                    [192, 0],
                ],
            }],
            palettes: &[palette_row(0x79c7)],
        }),
    ],
    entries: &EffectScriptEntry::start(&Sleep),
};

/// Plays the Sleep mesh and quads at each recipient and reveals its result at branch age 38.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct Sleep;

/// Starts successive recipient branches one tick apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the mesh display duration in battle frames: the mesh draws ages 0..=55.
const MESH_TICKS: i32 = 56;

/// Defines the branch age that reveals the result and starts the late mesh phase.
const LATE: i32 = 38;

/// Lists the mesh color controls on ages 0..=5; 128 is neutral.
const FADE_IN: [i32; 6] = [2, 23, 44, 65, 86, 107];

/// Builds the mesh clip for native size `size` and native center height `y`.
///
/// The orbit radius starts at `min(2 * size, 0x76c)` and shrinks by
/// `max(1, radius / 38)` per age to zero. The center rises by
/// `max(22, -3 * y / 55)` native units per age, twice that from age 38. The
/// Q12 scale starts at `0x400` and grows by `0xbc` per age, plus `0x5e` from
/// age 38. The orbit and spin angles turn by `-0x100` per age; spin turns by an
/// extra `-(age - 32) * 11` from age 32. Native Euler angles are
/// `(0x800, spin + 0x400, 0)`. Translations convert from native `(x, y, z)` to
/// Bevy `(x, -y, -z)` at the battle scale; control `c` mixes toward black with
/// weight `1 - 2 * c / 255`.
fn mesh(size: i32, y: i32) -> EffectOperation {
    let mut radius = (2 * size).min(0x76c);
    let shrink = (radius / 38).max(1);
    let rise = (-(3 * y) / 55).max(22);
    let mut height = y;
    let mut scale = 0x400;
    let mut orbit = 0;
    let mut spin = 0;
    let mut samples = Vec::with_capacity(MESH_TICKS as usize);
    for age in 0..MESH_TICKS {
        let control = match age {
            0..=5 => FADE_IN[age as usize],
            6..LATE => 128,
            _ => 128 - 7 * (age - LATE),
        };
        let angle = Angle(orbit).radians();
        // Native Ry(orbit) * (radius, 0, 0) is (r cos, 0, -r sin), which is Bevy (r cos, 0, r sin).
        let translation = Vec3::new(
            radius as f32 * angle.cos(),
            -height as f32,
            radius as f32 * angle.sin(),
        ) * BATTLE_SCALE;
        samples.push(MeshSample {
            transform: Transform {
                translation,
                rotation: euler_yxz(IVec3::new(0x800, spin + 0x400, 0)),
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        });
        spin -= 0x100;
        if age >= 32 {
            spin -= (age - 32) * 11;
        }
        orbit -= 0x100;
        radius = (radius - shrink).max(0);
        height -= if age >= LATE { 2 * rise } else { rise };
        scale += if age >= LATE { 0xbc + 0x5e } else { 0xbc };
    }
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::saved(POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a sparkle quad around the center for native size `size`, center height `y` and Q12 scale `scale`.
///
/// Each native axis offset is `random % (2 * size) - size`. The quad plays
/// seven frames at Q12 scale `scale` on X and Y with camera-ray offset
/// `-(scale >> 4)` native units.
fn quad(context: &mut EffectContext, size: i32, y: i32, scale: i32) -> EffectOperation {
    let span = (2 * size).max(1);
    let mut offset = || context.random.random_range(0..span) - size;
    let native = IVec3::new(offset(), y + offset(), offset());
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            palettes: SpriteChoice::Fixed(palette_row(0x79c7)),
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(POINT).ground()
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(native),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Sleep {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x49,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // The extent and height convert back from Bevy units; native Y points down.
            let (size, y, scale) = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map(|point| {
                    let y = (-point.position.y / BATTLE_SCALE) as i32;
                    // The quad scale is the sum of the two shadow words, narrowed to a
                    // signed 16-bit word, with a minimum of 0x1000.
                    let [x, z] = (point.shadow * 4096.0).round().as_uvec2().to_array();
                    let sum = (x as u16 as i16).wrapping_add(z as u16 as i16);
                    (
                        (point.extent / BATTLE_SCALE) as i32,
                        y - (y >> 1),
                        i32::from(sum).max(0x1000),
                    )
                })
                .context("sleep requires each recipient's attachment")?;
            let quads = if (9..=31).contains(&age) {
                vec![quad(context, size, y, scale), quad(context, size, y, scale)]
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(mesh(size, y))?;
            }
            branch.birth(age).start_all(quads)?;
            if age == LATE as u32 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, MESH_TICKS as u32)?,
        ))
    }
}
