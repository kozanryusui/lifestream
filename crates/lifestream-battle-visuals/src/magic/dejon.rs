//! Defines Remove (`MAGIC/DEJON`), which draws its successful recipients into the recipients' center.
//!
//! [`Dejon`] runs at the center of the recipients' base placements: the
//! midpoint of their native X/Z bounds on the ground. Two sprite sheets lie on
//! the ground there, a rotating mesh grows over them and small quads converge
//! on the center in arcs. Successful recipients shrink and move into the
//! center, then return and leave the battle.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x4f` at the stereo center (dispatch mode `0x20`). |
//! | 0..=69 | Draws the `DEJON_1` and `DEJON_2` ground sheets; `DEJON_1` cycles its palette colors. |
//! | 0..=29 | Starts three converging quads on each age; each draws 27 frames. |
//! | 2..=61 | Draws the rotating `DEJON_2` mesh. |
//! | 20 | Starts the contraction of every successful recipient; commits every missed recipient without presentation. |
//! | 50 | Restores every contracted recipient and commits its result without presentation. |
//!
//! # Parts
//!
//! - The sheets use the native basis `[[s, 0, 0], [0, 0, -s], [0, s, 0]]`,
//!   which lays the sprite plane on the ground: a quarter turn about X in Bevy
//!   axes as well (`C * B * C` with `C = diag(1, -1, -1)` keeps the basis).
//!   `s` is `trunc(age * 0x2500 / 20)` before age 20, `0x2500` through age 59
//!   and `0x2500 + trunc((age - 60) * -0x2500 / 10)` on ages 60..=69.
//!   `DEJON_1` draws before `DEJON_2`. After each draw the original writes
//!   palette row `age % 14` of 14 derived rows into the `DEJON_1` texture: row
//!   `k` keeps entry 1, clears entry 0 and moves entries 2..=15 forward by `k`.
//! - The mesh scales X and Z by `trunc(age * 0x3000 / 20)` before age 20 and
//!   `0x3000` afterward, keeps Q12 Y scale `0x1000` and turns by native yaw
//!   `age * 32`. Its linear control holds 128 through age 49 and is
//!   `128 + trunc((age - 50) * -128 / 10)` afterward.
//! - A converging quad starts within native X/Z `[-5000, 4999]` of the center
//!   and Y `[-4999, 0]`; it moves by its displacement to the center divided by
//!   27 (truncated) after each draw and draws `sin(age * 0x800 / 27) * 1000 >> 12`
//!   native units higher. Its Q12 scale is `0x500..=0x11ff` and its raw RGB is
//!   0, 64, then 128.
//! - A contraction moves the recipient's base by `trunc((center - base) / 30)`
//!   native units per axis on each frame and scales it by
//!   `(0x1000 + trunc(-0x1000 * k / 30)) / 0x1000` on frame `k`, so the last
//!   frame keeps a thirtieth of its scale. On age 50 the recipient returns to
//!   its placement and scale. A recipient that the action removes leaves the
//!   display when its result commits; a hiding lease covers the frames until
//!   the commit arrives.
//!
//! The mesh does not set a packed color. No worker of this effect sets one, so
//! the mesh takes the black that each battle frame starts with and mixes
//! toward black by its control.
//!
//! # Shared finish
//!
//! The card effect HEART2 plays the same parts through [`Dejon::advance`]
//! with its own [`DejonStyle`] and a [`DejonShape`] derived from the first
//! recipient's size. Remove uses the fixed shape above: sheet scale `0x2500`,
//! quad radius 5000 and 27 quad draws. The quad scale range is
//! `[P * 0x500 / 0x2500, P * 0x1200 / 0x2500)` and the mesh X/Z scale
//! `P * 0x3000 / 0x2500` for sheet scale `P`.
//!
//! # Differences
//!
//! - The original scales each recipient from its own model scale word. The
//!   staging scales the actor's placement scale by the ratio for a word of
//!   `0x1000`; the truncation of other words differs by less than `1 / 0x1000`.

use crate::enemy::frames::continued;
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, PaletteCycle, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorLease, ActorLeaseKind, BasisFrame, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, ScalarCurve, SoundPlacement,
        SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation,
        SpritePlayback, SpriteRecipe, SpriteScale, StageCenter, StageCoincident, StageFacing,
        StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe, StageSelection,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{sprite, SpriteQuad},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2};

/// Declares the ground sheets, the converging quad, the mesh and the dispatch entry.
pub(crate) static DEJON: EffectScript = EffectScript {
    name: "dejon",
    assets: &[
        // Descriptor flags 0x6a3c draw by source alpha.
        EffectAsset::Sprite(SpriteSource {
            // Packed palette 0x7800 selects row 0 as the cycle base.
            cycle: Some(PaletteCycle {
                first: 2,
                count: CYCLE_ROWS,
                cleared: &[0],
            }),
            // The ring and the mesh lie in the plane of the disc and draw after it.
            // The original's less-or-equal depth test lets those ties pass, so the
            // disc tests depth without writing it.
            depth: ModelDepth::Ground,
            ..SpriteSource::new(
                DISC.0,
                "ff7/data/battle/magic/dejon/dejon_1.s",
                SpriteTextures::Single("ff7/data/battle/dejon00.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Opaque,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x78c0),
            ..SpriteSource::new(
                RING.0,
                "ff7/data/battle/magic/dejon/dejon_2.s",
                SpriteTextures::Single("ff7/data/battle/dejon01.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7888),
            ..SpriteSource::table(
                QUAD.0,
                &[&[QUAD_RECT]],
                SpriteTextures::Single("ff7/data/battle/dejon01.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                MESH.0,
                "ff7/data/battle/magic/dejon/dejon_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DEJON_START),
};

/// Supplies the state cloned at each invocation.
static DEJON_START: Dejon = Dejon {
    center: None,
    shape: DejonShape {
        sheet: 0x2500,
        radius: 5000,
        quad_ticks: 27,
    },
    style: &REMOVE_STYLE,
};

/// Selects Remove's assets, sound and missed-recipient handling.
static REMOVE_STYLE: DejonStyle = DejonStyle {
    mesh: MESH,
    ring_palette: 3,
    quad_palette: 2,
    sound: SoundPlacement::Center,
    reveal_misses: false,
};

/// Plays the sheets, mesh and quads at the recipients' center and contracts the successful recipients.
#[derive(Clone)]
pub(crate) struct Dejon {
    /// Native integer center of the recipients' base placements, Y zero; resolved on age 0.
    center: Option<IVec3>,
    /// Sizes of the sheets, quads and mesh.
    shape: DejonShape,
    /// Script-owned assets, sound and missed-recipient handling.
    style: &'static DejonStyle,
}

/// Holds the sizes of a [`Dejon`] cast.
#[derive(Clone, Copy)]
pub(crate) struct DejonShape {
    /// Sheet Q12 scale `P` held on ages 20..=59; it also sets the quad and mesh scales.
    pub sheet: i32,
    /// Native half width of the quads' start square and depth of their start heights; at least 1.
    pub radius: i32,
    /// Quad draw count, which also divides the quads' path to the center; at least 1.
    pub quad_ticks: i32,
}

/// Selects a [`Dejon`] script's assets, sound and missed-recipient handling.
///
/// Sprite banks 0..=2 must hold the cycled sheet, the second sheet and the
/// converging quad, as in [`DEJON`].
pub(crate) struct DejonStyle {
    /// Rotating `DEJON_2` mesh of the script.
    pub mesh: MeshAssetId,
    /// Palette row of the second sheet.
    pub ring_palette: u8,
    /// Palette row of the converging quads.
    pub quad_palette: u8,
    /// Placement of sound `0x4f` on age 0.
    pub sound: SoundPlacement,
    /// Reveals missed recipients on age 20 with a visual result; otherwise commits them without presentation.
    pub reveal_misses: bool,
}

/// Defines the palette-cycled `DEJON_1` ground sheet bank.
const DISC: SpriteAssetId = SpriteAssetId(0);

/// Defines the `DEJON_2` ground sheet bank.
const RING: SpriteAssetId = SpriteAssetId(1);

/// Defines the converging quad bank.
const QUAD: SpriteAssetId = SpriteAssetId(2);

/// Defines the rotating `DEJON_2` mesh.
const MESH: MeshAssetId = MeshAssetId(0);

/// Defines the frame slot on the invocation's ground placement with world axes.
const ORIGIN: usize = 0;

/// Defines the number of derived palette rows that the sheet cycles through.
const CYCLE_ROWS: u8 = 14;

/// Defines the quad rectangle of the compiled direct-quad request.
///
/// The request places corner `(-16, -16)` with extent `(31, 31)` in sprite
/// units and texture rectangle `(128, 0)` with the same extent.
const QUAD_RECT: SpriteQuad = sprite!(0; [-16, -16] [31, 31]; [128, 0]);

/// Defines the sheet display duration in battle frames: it draws ages 0..=69.
const SHEET_TICKS: u32 = 70;

/// Defines the last age that starts converging quads.
const LAST_QUAD_AGE: u32 = 29;

/// Defines the age that starts the mesh.
const MESH_AGE: u32 = 2;

/// Defines the mesh display duration in battle frames: it draws ages 0..=59.
const MESH_TICKS: i32 = 60;

/// Defines the age that starts the contractions and commits missed results.
const CONTRACT_AGE: u32 = 20;

/// Defines the contraction duration in battle frames.
const CONTRACT_TICKS: i32 = 30;

/// Defines the frames that the hiding lease covers after a removed recipient returns.
const COMMIT_TICKS: u16 = 4;

/// Lists the converging quad colors: raw RGB 0, 64 and then 128.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
static QUAD_COLORS: [Vec4; 3] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::ONE,
];

/// Returns the sheet's Q12 scale at `age` for held scale `sheet`.
fn sheet_scale(sheet: i32, age: i32) -> i32 {
    if age < 20 {
        age * sheet / 20
    } else if age < 60 {
        sheet
    } else {
        sheet + (age - 60) * -sheet / 10
    }
}

impl Dejon {
    /// Builds the state of a cast with `shape` and `style`, before age 0.
    pub(crate) fn new(shape: DejonShape, style: &'static DejonStyle) -> Self {
        Self {
            center: None,
            shape,
            style,
        }
    }

    /// Returns the anchor of a native point, relative to the frame on the invocation's ground placement.
    fn anchor(&self, context: &EffectContext, point: IVec3) -> Result<EffectAnchor> {
        let center = self.center.context("dejon center is unresolved")?;
        let origin = context.origin * Vec3::new(1.0, 0.0, 1.0);
        Ok(EffectAnchor::frame(ORIGIN, world(center + point) - origin))
    }

    /// Builds the sheets for `age`: one-frame births, `DEJON_1` with palette key `age % 14`.
    ///
    /// The sheets continue the previous tick's sheets of continuity keys 0 and 1.
    fn sheets(&self, context: &EffectContext, age: u32) -> Result<[EffectOperation; 2]> {
        let scale = Q12(sheet_scale(self.shape.sheet, age as i32)).to_f32();
        let anchor = self.anchor(context, IVec3::ZERO)?.unshifted();
        let sheet = |asset: SpriteAssetId, palette: u8, key: u16| {
            continued(
                EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(asset),
                    palettes: SpriteChoice::Fixed(palette),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    anchor: anchor.clone(),
                    scale: SpriteScale::uniform(scale),
                    // The quarter turn about X lays the sprite plane's up axis along world +Z.
                    orientation: SpriteOrientation::Euler {
                        basis: SpriteBasis::Frame(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed {
                            value: Vec3::new(FRAC_PI_2, 0.0, 0.0),
                        },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..SpriteRecipe::DEFAULT
                }),
                key,
            )
        };
        Ok([
            sheet(DISC, (age % u32::from(CYCLE_ROWS)) as u8, 0),
            sheet(RING, self.style.ring_palette, 1),
        ])
    }

    /// Builds a converging quad with a random start around the center.
    fn quad(&self, context: &mut EffectContext) -> Result<EffectOperation> {
        let radius = self.shape.radius.max(1);
        let ticks = self.shape.quad_ticks.max(1);
        let mut position = IVec3::new(
            context.random.random_range(-radius..radius),
            -context.random.random_range(0..radius),
            context.random.random_range(-radius..radius),
        );
        // Each axis divides the displacement to the center (Y zero) by the draw count toward zero.
        let step = -position / ticks;
        // The scale range is [P * 0x500 / 0x2500, P * 0x1200 / 0x2500); an empty range keeps its lower bound.
        let lower = self.shape.sheet * 0x500 / 0x2500;
        let upper = (self.shape.sheet * 0x1200 / 0x2500).max(lower + 1);
        let scale = Q12(context.random.random_range(lower..upper)).to_f32();
        let mut path = Vec::with_capacity(ticks as usize);
        for age in 0..ticks {
            let radians = Angle(age * 0x800 / ticks).radians();
            let lift = Q12::from_f32_trunc(radians.sin()).mul(1000);
            path.push(world(position - IVec3::new(0, lift, 0)));
            position += step;
        }
        let first = path.first().copied().context("dejon quad path is empty")?;
        let mut colors = vec![QUAD_COLORS[2]; ticks as usize];
        colors[0] = QUAD_COLORS[0];
        colors[1] = QUAD_COLORS[1];
        Ok(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(QUAD),
                palettes: SpriteChoice::Fixed(self.style.quad_palette),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: ticks as u16,
                },
                color: SpriteColor::Track(colors.into()),
                anchor: self.anchor(context, IVec3::ZERO)?.unshifted(),
                scale: SpriteScale::uniform(scale),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: first },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::AnchorPath(path.into()),
            ..ParticleRecipe::DEFAULT
        }))
    }

    /// Builds the rotating mesh on the ground at the center.
    fn mesh(&self, context: &EffectContext) -> Result<EffectOperation> {
        let samples = (0..MESH_TICKS)
            .map(|age| {
                // The held X/Z scale is P * 0x3000 / 0x2500.
                let held = self.shape.sheet * 0x3000 / 0x2500;
                let flat = if age < 20 { age * held / 20 } else { held } as f32 / 4096.0;
                let control = if age < 50 {
                    0x80
                } else {
                    0x80 + (age - 50) * -0x80 / 10
                };
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation: euler_yxz(IVec3::new(0, age * 32, 0)),
                        scale: Vec3::new(flat, 1.0, flat),
                    },
                    display_mix: color::keep(color::modulation(control)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        Ok(EffectOperation::Mesh(MeshRecipe {
            mesh: self.style.mesh,
            anchor: self.anchor(context, IVec3::ZERO)?,
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }))
    }

    /// Builds the contraction of a recipient whose base lies at native `base`.
    ///
    /// Frame `k` moves the base by `(k + 1) * step` and scales it by the
    /// contraction ratio. The slide follows the horizontal step; the rise
    /// follows the vertical step (native Y down converts to Bevy Y up).
    fn contraction(&self, context: &EffectContext, base: IVec3) -> Result<EffectOperation> {
        let center = self.center.context("dejon center is unresolved")?;
        let step = (center - base) / CONTRACT_TICKS;
        let turn = world(step);
        let horizontal = Vec3::new(turn.x, 0.0, turn.z);
        let slide_axis = horizontal.try_normalize().unwrap_or(Vec3::Z);
        let phases = (0..CONTRACT_TICKS)
            .map(|frame| {
                let moves = (frame + 1) as f32;
                let constant = |start| ScalarCurve {
                    start,
                    ..ScalarCurve::ZERO
                };
                StagePhase {
                    slide: constant(horizontal.length() * moves),
                    rise: constant(turn.y * moves),
                    scale: constant(Q12(0x1000 + -0x1000 * frame / CONTRACT_TICKS).to_f32()),
                    center: StageCenter::Root,
                    ..StagePhase::HOLD
                }
            })
            .collect::<Vec<_>>();
        Ok(EffectOperation::StageActors(StageRecipe {
            selection: StageSelection::Recipient,
            coincident: StageCoincident::Exclude,
            anchor: self.anchor(context, IVec3::ZERO)?,
            origin: StageOrigin::Birth,
            rotation: Quat::IDENTITY,
            hinge: StageHinge {
                // The hinge does not turn; its axis only has to be perpendicular to the slide.
                axis: Vec3::Y,
                slide_axis,
                facing: StageFacing::Follow,
                ..StageHinge::DEFAULT
            },
            follow: StageFollow::Off,
            phases: Cow::Owned(phases),
        }))
    }
}

impl EffectBehavior for Dejon {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        Ok(Flow::until(self.advance(context, context.age)?))
    }
}

impl Dejon {
    /// Starts the operations of cast age `age` and reports whether the cast has ended.
    ///
    /// Callers advance `age` by one on each unpaused tick from zero.
    pub(crate) fn advance(&mut self, context: &mut EffectContext, age: u32) -> Result<bool> {
        if age == 0 {
            // The invocation placement is the original's target-mask center.
            self.center = Some(native(context.origin));
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::sound(SoundRecipe {
                sound: 0x4f,
                placement: self.style.sound.clone(),
            }))?;
            // A frame that faces world +Z keeps world axes, so frame-local
            // points of later births are world offsets from the ground placement.
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(ORIGIN),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if age < SHEET_TICKS {
            let sheets = self.sheets(context, age)?;
            context.branch(None, 0).start_all(sheets)?;
        }
        if age <= LAST_QUAD_AGE {
            for _ in 0..3 {
                let operation = self.quad(context)?;
                context.branch(None, 0).start(operation)?;
            }
        }
        if age == MESH_AGE {
            let operation = self.mesh(context)?;
            context.branch(None, 0).start(operation)?;
        }
        if age == CONTRACT_AGE {
            for recipient in 0..context.recipients {
                let outcome = context
                    .outcomes
                    .get(recipient)
                    .context("dejon recipient outcome is absent")?;
                if !outcome.hit {
                    let commit = if self.style.reveal_misses {
                        EffectOperation::RevealRecipient
                    } else {
                        EffectOperation::ReleaseRecipient
                    };
                    context.branch(Some(recipient), 0).start(commit)?;
                    continue;
                }
                if !outcome.first {
                    continue;
                }
                let base = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("dejon recipient placement is absent")?
                    .placement;
                let operation = self.contraction(context, native(base))?;
                context.branch(Some(recipient), 0).start(operation)?;
            }
        }
        if age == CONTRACT_AGE + CONTRACT_TICKS as u32 {
            for recipient in 0..context.recipients {
                let Some(outcome) = context.outcomes.get(recipient).cloned() else {
                    continue;
                };
                if !outcome.hit {
                    continue;
                }
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ReleaseRecipient)?;
                if outcome.removed {
                    // Delivery clears display eligibility on a later fixed update; the
                    // lease keeps the restored placement hidden until then.
                    branch.start(EffectOperation::LeaseActors {
                        kind: ActorLeaseKind::Hide,
                        lease: ActorLease {
                            selection: StageSelection::Recipient,
                            coincident: StageCoincident::Exclude,
                            ticks: COMMIT_TICKS,
                        },
                    })?;
                }
            }
        }
        Ok(age + 1 >= SHEET_TICKS)
    }
}
