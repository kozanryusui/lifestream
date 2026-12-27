//! Defines Safer Sephiroth's Super Nova (enemy effect `0x8f`, `weapon/s_nova`).
//!
//! The effect has six parts. This module holds all of them and is dispatched
//! for `(Enemy, 0x8f)`.
//!
//! The arena geometry stays unchanged. Effect-owned leases hide arena meshes,
//! and the effect draws `STAGE57.DAT` section 8 as its own fragment mesh.
//!
//! # Timeline
//!
//! A gate waits until the stage-style-4 track angles diverge, then the main
//! counter starts at 1 on that battle frame. The gate checks each battle frame
//! from age 0.
//!
//! | Main counter | Operation |
//! | --- | --- |
//! | before 1 | Arena meshes 6 and 7 (one-based) hide for each frame of the wait. |
//! | 1 | Arena meshes 6 and 7 hide through counter 1717. The word camera starts ([`camera`]). |
//! | 2 | Sound `0x29` on channel 1; the acting actor fades out ([`actors`]). |
//! | 21 | The ordinary stage hides behind black through counter 1717 (stage flags `0x07`, set at 20 after that frame's stage draw). |
//! | 21..80 | Section 8 draws under stage track 3 and 80 sorted triangles move off ([`stage`]). |
//! | 21..1378 | Sounds `0x2e4`, `0x1f7` and `0x2a4` on counter 21; the cosmos mesh, star field and nebula quads draw ([`cosmos`]). |
//! | 101..1378 | All actors hide and the party status pulse holds ([`actors`]). |
//! | 111..1197 | Captions and the galaxy ([`captions`]), formula sprites at 161..295 ([`formula`]). |
//! | 236..930 | Twin comets ([`comets`]). |
//! | 441..1667 | Gray screen overlays ([`overlays`]). |
//! | 481..563 | `PLUTO` sphere and its breakup ([`pluto`]). |
//! | 481..961 | Main-callback sounds ([`sounds`]). |
//! | 531..884 | Black `FLASH_1` pulses and `LINE_1` bursts ([`pulses`]). |
//! | 566..613, 871..988 | `SATURN` pair and the planets ([`planets`]). |
//! | 616..710 | Ice cluster ([`cluster`]). |
//! | 711..849 | `JUPITER1` growth and morph ([`jupiter`]). |
//! | 961..990 | `LENS_1` line ([`lens`]). |
//! | 991..1010 | Morphing Sun and `CORONA_1`; sound `0x17f` on 991 ([`sun`]). |
//! | 1013..1376 | `SUN_X` and coronas; flash, ring and explosions on 1021..1036; sounds `0x182` and `0x2e7` on 1021 ([`late_sun`]). |
//! | 1078..1257 | `MERCURY2` and `VENUS_1` breakups ([`breakups`]). |
//! | 1258..1376 | `EARTH_2` ([`earth`]). |
//! | 1379 | All actors fade in ([`actors`]). |
//! | 1398..1656 | `SUN_X`, 720 stars and 110 rocks ([`emitters`]). |
//! | 1539..1637 | Party Z offsets ([`actors`]). |
//! | 1648..1716 | `NOVA` sprites and mesh, sounds `0`, `0x2b0` and `0x2e6`, black stage fade ([`closing`]). |
//! | 1648..1717 | Falling points ([`falling`]). |
//! | 1678 | Every recipient shows its result. |
//! | 1717 | The battle lock ends and the root flow returns. The arena returns from black on frames 1718..=1747. |
//! | 1746 | The action continues. |
//!
//! # Battle lock
//!
//! The original sets the battle lock when the effect starts, before the gate,
//! and clears it in the main counter's cleanup on 1717. Lifestream holds a
//! two-frame lock lease on each frame of the gate wait, because a lease ages
//! before it holds and must reach the next frame's lease, and a lease of 1717
//! frames from main counter 1, so the lock ends after counter 1717 and the
//! arena return runs without it.
//!
//! # Action continuation
//!
//! The battle lock ends on counter 1717, so ATB gauges and recipient
//! confirmation resume there. The next action waits until the battle's effect
//! work is empty, and the stage fade task of the arena return is part of that
//! work: it runs on counters 1717..=1746 and retires on its thirtieth tick
//! (`0x1e` frames). The root flow returns at the cleanup on counter 1717; the
//! arena fade lease holds the action until counter `1717 + 0x1e - 1 = 1746`,
//! and the action continues on that frame.
//!
//! # Allowed differences
//!
//! - The original destroys arena meshes 6 and 7 for the rest of the battle.
//!   The lease hides them only while the effect runs, so the arena stays
//!   unchanged (user decision). Stage style 4 does not draw these meshes, so
//!   the difference is not visible in formation 924.
//! - Triangle ordering reads two scratch vectors that earlier draws leave
//!   behind; Lifestream uses zero vectors (category a: shared-buffer state).
//! - During a visual freeze the original keeps turning track 3 for the
//!   section and redraws the held cosmos parts; Lifestream holds the whole
//!   effect while the scene pauses.
//! - The star positions and atlas cells come from the effect's random
//!   generator, not from the original's random sequence (category a:
//!   randomness details).
//! - The child module headers list the differences of their elements.

mod actors;
mod breakups;
mod camera;
mod captions;
mod closing;
mod cluster;
mod comets;
mod cosmos;
mod earth;
mod emitters;
mod falling;
mod formula;
mod jupiter;
mod late_sun;
mod lens;
mod overlays;
mod planets;
mod pluto;
mod pulses;
mod sounds;
mod stage;
mod sun;

use falling::FallingPoints;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{ArenaMeshes, EffectOperation, LockRelease, MeshAssetId, SoundRecipe, SoundVoice},
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use lifestream_types::SoundChannel;

const START_SOUND: u16 = 0x29;

/// Identifies the `STAGE57.DAT` section 8 mesh.
const SECTION_EIGHT: usize = 0;

/// Defines the last main counter; the original's cleanup runs on it.
const LAST_COUNTER: u32 = 1717;

/// Defines the main counter that shows the results of every recipient.
const RESULT_COUNTER: u32 = 1678;

/// Defines the main counter of the first stage-hidden frame.
const STAGE_HIDDEN_COUNTER: u32 = 21;

/// Lists the zero-based arena members of the one-based stage meshes 6 and 7 that preparation removes.
const REMOVED_MESHES: &[usize] = &[5, 6];

/// Declares the section 8 mesh with its `STAGE572.TIM` texture.
///
/// Opaque packets (command `0x24`) read descriptor 54 (`STAGE572.TIM`, flags
/// `0x7c3c`). The texture has a single palette row, so the polygons' palette
/// selector `0x7e94` (row 2 of the package TIM) has no other row to select.
/// Every polygon intensity is `0x7f`, which the mesh loader doubles to gray
/// 254 for texture modulation.
pub(crate) static SUPERNOVA: EffectScript = EffectScript {
    name: "s_nova",
    assets: &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(SECTION_EIGHT),
            mesh: LmdGeometry::Package {
                path: "ff7/data/battle/stage57.dat",
                section: 8,
            },
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/stage572.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        cosmos::MESH,
        cosmos::texture(0),
        cosmos::texture(1),
        cosmos::texture(2),
        cosmos::texture(29),
        cosmos::texture(30),
        captions::NAME_ASSET,
        captions::GALAXY_ASSET,
        captions::TENDOU_ASSET,
        comets::COMET_ASSET,
        formula::FORMULA1_ASSET,
        formula::FORMULA2_ASSET,
        formula::FORMULA3_ASSET,
        formula::FORMULA4_ASSET,
        pluto::PLUTO_ASSET,
        pluto::BREAKUP_ASSET,
        planets::SATURN_1_ASSET,
        planets::SATURN_2_ASSET,
        planets::INSEKI_ASSET,
        planets::EARTH_ASSET,
        planets::MARS_ASSET,
        planets::SUN_ASSET,
        planets::MERCURY_ASSET,
        cluster::RING_ASSET,
        cluster::ICE_1_ASSET,
        cluster::ICE_2_ASSET,
        cluster::ICE_3_ASSET,
        cluster::BOMB_ASSET,
        jupiter::ASSET,
        pulses::LINE_ASSET,
        pulses::FLASH_ASSET,
        lens::LENS_ASSET,
        sun::SUN_ASSET,
        sun::CORONA_ASSET,
        late_sun::SUN_X_ASSET,
        late_sun::CORONA_2_ASSET,
        late_sun::CORONA_3_ASSET,
        late_sun::FLASH_ASSET,
        late_sun::RING_ASSET,
        late_sun::EXP_1_ASSET,
        late_sun::EXP_2_ASSET,
        late_sun::EXP_3_ASSET,
        late_sun::EXP_4_ASSET,
        breakups::MERCURY_ASSET,
        breakups::MERCURY_FRAGMENT_ASSET,
        breakups::VENUS_ASSET,
        breakups::VENUS_FRAGMENT_ASSET,
        earth::EARTH_ASSET,
        emitters::STAR_ASSET,
        emitters::ROCK_1_ASSET,
        emitters::ROCK_2_ASSET,
        emitters::ROCK_3_ASSET,
        closing::NOVA_1_ASSET,
        closing::NOVA_2_ASSET,
        closing::NOVA_3_ASSET,
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies fresh gate state for each invocation.
static TEMPLATE: Supernova = Supernova {
    start: None,
    falling: FallingPoints::EMPTY,
};

/// Defines the battle frames the arena-angle gate waits before the main counter starts anyway.
///
/// Track 3 turns `+4` per frame against track 1's `+8`, so their difference
/// passes `0x100` within `0x200 / 4 = 128` frames from any start; the original
/// waits without a limit.
const GATE_WAIT: u32 = 600;

/// Waits for the stage-angle gate and plays the main counter.
#[derive(Clone)]
struct Supernova {
    /// Invocation age of main counter 1; `None` while the gate waits.
    start: Option<u32>,
    /// Falling-point pool of main counters 1648..=1717.
    falling: FallingPoints,
}

impl EffectBehavior for Supernova {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let start = match self.start {
            Some(start) => start,
            None if stage::diverged(context.stage_angles)?
                || context.wait_expired(0, GATE_WAIT, "the arena-angle gate") =>
            {
                self.start = Some(age);
                age
            }
            None => {
                let mut effect = context.branch(None, 0);
                effect.start(EffectOperation::hide_arena_meshes(
                    1,
                    ArenaMeshes::Members(REMOVED_MESHES),
                ))?;
                effect.start(EffectOperation::LockBattle(LockRelease::Ticks(2)))?;
                return Ok(Flow::Running);
            }
        };
        let counter = age.saturating_sub(start) + 1;
        let fracture = if counter == stage::FIRST_COUNTER {
            Some(stage::fracture(SECTION_EIGHT, context.stage_angles)?)
        } else {
            None
        };
        let mut operations = actors::operations(counter);
        operations.extend(emitters::operations(counter, &mut context.random));
        operations.extend(closing::operations(counter));
        operations.extend(self.falling.operations(counter, &mut context.random));
        match counter {
            1 => operations.extend(camera::start()?),
            // Mode 0x28 plays on channel 1.
            2 => operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel1),
                recipe: SoundRecipe::center(START_SOUND),
            }),
            cosmos::FIRST_COUNTER => operations.extend(cosmos::start(&mut context.random)),
            _ => {}
        }
        let random = &mut context.random;
        let planets = [
            pluto::operations(counter),
            pulses::operations(counter, random),
            planets::operations(counter),
            cluster::operations(counter, random),
            jupiter::operations(counter),
            sounds::operations(counter),
        ];
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        if counter == 1 {
            effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                LAST_COUNTER as u16,
            )))?;
            effect.start(EffectOperation::hide_arena_meshes(
                LAST_COUNTER as u16,
                ArenaMeshes::Members(REMOVED_MESHES),
            ))?;
        }
        if counter == STAGE_HIDDEN_COUNTER {
            effect.start(EffectOperation::hidden_stage(
                (LAST_COUNTER - STAGE_HIDDEN_COUNTER + 1) as usize,
            ))?;
        }
        if let Some(operations) = fracture {
            effect.start_all(operations)?;
        }
        let sequence = [
            captions::operations(counter),
            formula::operations(counter),
            comets::operations(counter)?,
            overlays::operations(counter),
            lens::operations(counter),
            sun::operations(counter),
            late_sun::operations(counter),
            breakups::operations(counter),
            earth::operations(counter),
        ];
        effect.start_all(sequence.into_iter().chain(planets).flatten())?;
        if counter == RESULT_COUNTER {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        if counter == LAST_COUNTER {
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}
