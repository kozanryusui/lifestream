//! Defines the captured screen grid used by magic selector 0x19.
//!
//! [`ScreenGrid`] captures the left and right halves of the stage image of age 0,
//! drives their radial waves from age 1 and breaks them into spinning quad cells
//! at age 30. Result cues happen at 60 and the root returns at 65.
//!
//! From age 1 the stage and every combat actor stay hidden until the battle
//! ends, so the cells wave and break up over black and the screen stays black
//! afterwards. Both outlive the effect.
//!
//! # Breakup
//!
//! From age 30 every cell is a camera-local quad. Its corners are the age-29
//! grid points centered on the screen center, scaled by `0x4000` (four native
//! view units per logical pixel) and placed at native view depth four focal
//! lengths, so each cell first covers its own screen region. The cells then
//! move and turn in view space and project through the battle camera.
//!
//! # Differences from the original
//!
//! - The original captures 160×168 per half, the scene above the menu panel,
//!   which ends at row 166. Lifestream draws the scene under the menu panel to
//!   the bottom of the frame, so each half captures all 240 rows with 30 rows of
//!   8×8 cells, and the shards include the bottom of the screen.
//!
//! - The captured streams set neither blend nor depth state,
//!   so the original draws them with the blend and depth state of the preceding
//!   draw in pass 0, which depends on every earlier draw of the frame.
//!   Lifestream draws them with the receivers' fixed blend and depth policy
//!   (render state inherited from earlier draws).

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::angular_rate;
use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, QuadWave},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorVisibility, ActorVisibilityFade, CaptureRecipe, CaptureSlot,
        CaptureSubject, CaptureView, EffectOperation, FragmentFaces, FragmentFade, FragmentLaunch,
        FragmentRecipe, FragmentSnapshot, HistoryOrigin, MeshAnimation, MeshAssetId, MeshKeyframe,
        MeshMotion, MeshRecipe, MeshSample, MeshTexture, ScreenOrigin, SoundRecipe, SpinOrder,
        StageCoincident, StageSelection,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::RadialWave,
};
use lifestream_fixed::{Angle, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

const CAPTURE_SOUND: u16 = 0x5d;

/// Declares the screen grid's action entry with result reveals at age 60.
pub(crate) static SCREEN_GRID: EffectScript = EffectScript {
    name: "screen-grid",
    assets: ScreenGrid::ASSETS,
    entries: &EffectScriptEntry::start(&ScreenGrid),
};

/// Captures stage imagery, waves its grid, releases spinning quad cells and reveals every result recipient at age 60.
#[derive(Clone)]
pub(crate) struct ScreenGrid;

/// Declares a 160×240 grid receiver of 20×30 cells with a radial wave around `center`.
///
/// `center` uses mesh-local logical pixels. Native sine angles use 4096 units per
/// turn; the amplitude increases by 0x18 per Q12 shape unit.
const fn half(asset: usize, center: Vec2) -> EffectAsset {
    EffectAsset::Quad(QuadSource {
        asset: MeshAssetId(asset),
        size: Vec2::new(160.0, 240.0),
        uv: Rect {
            min: Vec2::ZERO,
            max: Vec2::ONE,
        },
        cells: UVec2::new(20, 30),
        wave: Some(QuadWave::Radial(RadialWave {
            center,
            frequency: 100.0 * Angle::RADIANS_PER_UNIT,
            amplitude: Vec2::splat(Q12(24).to_f32()),
            phase: Vec2::new(0.0, -500.0 * Angle::RADIANS_PER_UNIT),
        })),
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Overlay,
    })
}

impl ScreenGrid {
    /// Declares the left and right grid receivers.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        half(0, Vec2::new(80.0, 0.0)),
        half(1, Vec2::new(-80.0, 0.0)),
    ];
}

/// Defines the native view units per logical pixel of the breakup cells: Q12 scale `0x4000`.
const VIEW_UNITS: f32 = 4.0;

/// Defines the left and right halves.
///
/// Each entry holds the mesh and image slot, the captured region's left edge
/// and the half's center X, both in logical viewport pixels.
const HALVES: [(usize, u32, f32); 2] = [(0, 0, 80.0), (1, 160, 240.0)];

impl EffectBehavior for ScreenGrid {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        if age == 0 {
            effect.start(EffectOperation::sound(SoundRecipe::center(CAPTURE_SOUND)))?;
            // Receivers bind the captured images from the following tick.
            for (slot, left, _) in HALVES {
                effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(slot),
                    view: CaptureView::Scene,
                    subject: CaptureSubject::History {
                        origin: HistoryOrigin::Fixed(UVec2::new(left, 0)),
                    },
                    size: UVec2::new(160, 240),
                    key: false,
                    ticks: 70,
                }))?;
            }
        }
        if age == 1 {
            effect.start(EffectOperation::StageBlackout)?;
            effect.start(EffectOperation::ActorVisibility(ActorVisibility::Vanish {
                fade: ActorVisibilityFade {
                    selection: StageSelection::Group(ActorGroup::All),
                    coincident: StageCoincident::Exclude,
                    ticks: 1,
                },
                lease: None,
            }))?;
        }
        for (slot, _, x) in HALVES {
            match age {
                1 => effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(slot),
                    texture: MeshTexture::Capture(CaptureSlot(slot)),
                    motion: Some(MeshMotion::Screen(ScreenOrigin::Fixed(Vec2::new(x, 120.0)))),
                    animation: MeshAnimation::Keyframes {
                        ticks: 29,
                        frames: Cow::Borrowed(&[
                            MeshKeyframe {
                                tick: 0,
                                sample: MeshSample {
                                    shape: 1.0,
                                    ..MeshSample::IDENTITY
                                },
                            },
                            MeshKeyframe {
                                tick: 28,
                                sample: MeshSample {
                                    shape: 29.0,
                                    ..MeshSample::IDENTITY
                                },
                            },
                        ]),
                    },
                    ..MeshRecipe::DEFAULT
                }))?,
                30 => {
                    let mut breakup = FragmentRecipe::new(slot, 30);
                    // Each cell is a camera-local quad: four native view units per logical
                    // pixel at native view depth four focal lengths, so it covers its own
                    // screen region until it moves.
                    breakup.snapshot = FragmentSnapshot::Screen {
                        origin: Vec2::new(160.0, 120.0),
                        offset: Vec3::new(x - 160.0, 0.0, 0.0),
                        shape: 29.0,
                        units: VIEW_UNITS,
                    };
                    breakup.texture = MeshTexture::Capture(CaptureSlot(slot));
                    breakup.faces = FragmentFaces::Quads;
                    // Native velocity per tick in view units, for cell column c and row r:
                    // X = (rand & 3) - 42 + 2c, Y = (rand & 3) - 32 + 2r (down) and
                    // Z = (rand & 127) - 128 (forward). With the undeformed cell center
                    // (x, y) in pixels, 2c = (x + 156) / 4 and 2r = (116 - y) / 4 for Y up,
                    // so X = x / 4 - 3 + (rand & 3) and upward Y = y / 4 + 3 - (rand & 3)
                    // in view units. Dividing by four view units per pixel gives pixels per tick;
                    // forward Z becomes local Z toward the viewer. Per-tick values
                    // multiply by 30 into per-second rates.
                    breakup.motion.launch = FragmentLaunch::Centroid {
                        rate: Vec3::new(BATTLE_RATE / 16.0, BATTLE_RATE / 16.0, 0.0),
                        shape: Some(0.0),
                        min: Vec3::new(-0.75 * BATTLE_RATE, 0.0, 0.25 * BATTLE_RATE),
                        max: Vec3::new(0.0, 0.75 * BATTLE_RATE, 32.0 * BATTLE_RATE),
                    };
                    // Native Y velocity gains 4 view units per tick downward, one pixel per tick.
                    breakup.motion.acceleration = Vec3::new(0.0, -BATTLE_RATE * BATTLE_RATE, 0.0);
                    breakup.motion.velocity_scale = Vec3::new(1.0, 1.0, 15.0 / 16.0);
                    // Each tick moves the cell and changes its velocity before drawing it.
                    breakup.motion.advance_first = true;
                    // The cell turns by the Ry * Rx * Rz builder; its angles start at zero.
                    breakup.motion.spin_order = SpinOrder::ZThenX;
                    breakup.motion.spin_min = Vec3::splat(angular_rate(-512.0));
                    breakup.motion.spin_max = Vec3::splat(angular_rate(511.0));
                    breakup.release.mode = FragmentFade::Constant;
                    effect.start(EffectOperation::Fragments(breakup))?;
                }
                _ => {}
            }
        }
        if age == 60 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 65))
    }
}
