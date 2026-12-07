//! Supplies battle status captions, resource digits, gauge frames and Limit reel symbols.
//!
//! Common UI loading resolves virtual battle-window rectangles and palette rows.
//! Battle menus receive sprites in logical UI pixels. Texture-page splitting and
//! source geometry remain inside this resource owner. Digits come in both art
//! sets: battle panels draw the `_h` art narrowed by [`LOW_DIGIT_STRETCH`] for
//! the [`UiArtSet::Low`] context, and the result screen draws the unstretched
//! art for the [`UiArtSet::High`] context.

use lifestream_ui::atlas::{UiPaletteSprite, UiResourceAtlas};
use lifestream_ui::resources::palette_sprite::{load_palette_sprite_rect, BattleWindowPage};
use lifestream_ui::resources::{UiArtSet, UiArtVariants, LOW_DIGIT_STRETCH};

use anyhow::{anyhow, Result};
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Selects the caption displayed above a party status column.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelCaption {
    /// Labels the party character name column.
    Name,
    /// Labels current and maximum HP.
    Hp,
    /// Labels current MP.
    Mp,
    /// Labels Limit progress.
    Limit,
    /// Labels ATB progress.
    Time,
    /// Replaces [`PanelCaption::Time`] while the battle timers are held.
    Wait,
    /// Labels the Barrier and Magic Barrier duration bars.
    Barrier,
    /// Labels the status column of the target-detail window.
    Status,
}

/// Selects battle-window digit colors from displayed status and resource thresholds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelPalette {
    /// Uses palette 0 for result drop quantities that the acquired column also shows.
    Chosen,
    /// Uses palette 7 for ordinary resource values.
    Healthy,
    /// Uses palette 6 at or below one quarter of maximum resource.
    Low,
    /// Uses palette 2 while displayed [`lifestream_formats::StatusEffect::Death`] is active.
    Dead,
}

/// Retains a caption fragment split at a virtual texture-page boundary.
pub struct CaptionPart {
    /// Resource-owned horizontal displacement from the caption origin in logical UI pixels.
    pub offset: f32,
    /// Resource-owned caption fragment sized in logical UI pixels.
    pub sprite: UiPaletteSprite,
}

/// Retains status sprites throughout common UI resource ownership.
#[derive(Resource)]
pub struct BattlePanelSprites {
    /// Resource-owned decimal sprites indexed by palette, art set and then digit zero through nine.
    ///
    /// The [`UiArtSet::Low`] variant draws 7 by 8 logical-pixel quads that
    /// sample the `_h` digit narrowed by [`LOW_DIGIT_STRETCH`], so the art
    /// covers the `_l` digit extent. The [`UiArtSet::High`] variant draws 6 by 8
    /// logical-pixel quads that sample the `_h` digit ink at one texel per
    /// high-resolution pixel and fill the 6-pixel menu advance.
    pub digits: BTreeMap<PanelPalette, UiArtVariants<[UiPaletteSprite; 10]>>,
    /// Resource-owned caption fragments in left-to-right logical UI order.
    pub captions: BTreeMap<PanelCaption, Vec<CaptionPart>>,
    /// Resource-owned 40 by ten logical-pixel frame for Limit and ATB bars.
    pub frame: UiPaletteSprite,
    /// Resource-owned upper and lower halves of the 38 by 12 logical-pixel Barrier and Magic Barrier frame, 38 by 6 logical pixels each.
    pub barrier_frame: [UiPaletteSprite; 2],
    /// Resource-owned four by eight logical-pixel HP separator.
    pub slash: UiPaletteSprite,
    /// Resource-owned 32 by 16 logical-pixel symbols of Tifa's Limit reels: Miss, Hit, Yeah!.
    pub reel_symbols: [UiPaletteSprite; 3],
    /// Resource-owned Limit-list header captions, 24 by 6 and 26 by 6 logical pixels.
    pub limit_header: [UiPaletteSprite; 2],
    /// Resource-owned eight by eight logical-pixel Limit level icons for levels 1 through 4.
    pub limit_levels: [UiPaletteSprite; 4],
    /// Resource-owned eight by eight logical-pixel marker beside spells that can target a group.
    pub group_marker: UiPaletteSprite,
    /// Resource-owned eight by eight logical-pixel "p" marks after result EXP and AP values, indexed by palette.
    pub points: BTreeMap<PanelPalette, UiPaletteSprite>,
    /// Resource-owned eight by eight logical-pixel "G" mark after result gil values, in palette 7.
    pub gil: UiPaletteSprite,
    /// Resource-owned 40 by 16 logical-pixel "MP needed" header of the Magic and Summon footers, in palette 1.
    pub mp_needed: UiPaletteSprite,
    /// Resource-owned 16 by 8 logical-pixel marker of unlimited footer uses, in palette 6.
    pub unlimited: UiPaletteSprite,
    /// Resource-owned eight by eight logical-pixel times mark after footer use counts, in palette 7.
    pub times: UiPaletteSprite,
}

/// Resolves panel sprites during common UI loading before battle construction.
pub(super) fn load(atlas: &UiResourceAtlas) -> Result<BattlePanelSprites> {
    let mut digits = BTreeMap::new();
    for (palette, row) in [
        (PanelPalette::Chosen, 0),
        (PanelPalette::Healthy, 7),
        (PanelPalette::Low, 6),
        (PanelPalette::Dead, 2),
    ] {
        let load_digits = |art: UiArtSet| -> Result<[UiPaletteSprite; 10]> {
            // The `_h` digit ink, including its 2-texel right shadow, spans
            // texels 0..12 and fills the 12 high-resolution pixel menu advance.
            // The sprite UVs run from texel center to texel center, so a 13-texel
            // source covers 12 texel steps and maps one texel to one
            // high-resolution pixel on the 6-pixel quad. A smaller source
            // stretches the ink and the next digit covers the shadow.
            let (source_width, display_width) = match art {
                UiArtSet::High => (13, 6.0),
                UiArtSet::Low => (14, 7.0),
            };
            let sprites: Vec<_> = LOW_DIGIT_STRETCH
                .iter()
                .enumerate()
                .map(|(digit, stretch)| {
                    load_palette_sprite_rect(
                        atlas,
                        BattleWindowPage::B,
                        row,
                        16 + 16 * digit,
                        0,
                        source_width,
                        16,
                        display_width,
                        8.0,
                    )
                    .map(|sprite| match art {
                        UiArtSet::High => sprite,
                        UiArtSet::Low => UiPaletteSprite {
                            sprite: sprite.sprite.stretched(*stretch),
                            material: sprite.material,
                        },
                    })
                })
                .collect::<Result<_>>()?;
            sprites
                .try_into()
                .map_err(|_| anyhow!("battle panel digit count differs from ten"))
        };
        digits.insert(
            palette,
            UiArtVariants {
                high: load_digits(UiArtSet::High)?,
                low: load_digits(UiArtSet::Low)?,
            },
        );
    }
    // Virtual (0xf8,8,8,8) becomes page B ((0xf8-128)*2, 8*2) at doubled size.
    let mut points = BTreeMap::new();
    for (palette, row) in [
        (PanelPalette::Healthy, 7),
        (PanelPalette::Low, 6),
        (PanelPalette::Dead, 2),
    ] {
        points.insert(
            palette,
            load_palette_sprite_rect(atlas, BattleWindowPage::B, row, 240, 16, 16, 16, 8.0, 8.0)?,
        );
    }
    let mut captions = BTreeMap::new();
    for (caption, page, x, y, width) in [
        (PanelCaption::Name, BattleWindowPage::B, 0, 32, 52),
        (PanelCaption::Hp, BattleWindowPage::A, 160, 0, 32),
        (PanelCaption::Mp, BattleWindowPage::A, 192, 0, 32),
        (PanelCaption::Limit, BattleWindowPage::A, 112, 0, 48),
        // Virtual (0x38,8,0x26,5) becomes page A (0x70,0x10) at doubled size.
        (PanelCaption::Barrier, BattleWindowPage::A, 0x70, 0x10, 76),
        // Virtual (0x80,0x18,0x20,5) becomes page B (0,0x30) at doubled size.
        (PanelCaption::Status, BattleWindowPage::B, 0, 0x30, 64),
    ] {
        captions.insert(
            caption,
            vec![CaptionPart {
                offset: 0.0,
                sprite: load_palette_sprite_rect(
                    atlas,
                    page,
                    1,
                    x,
                    y,
                    width,
                    10,
                    width as f32 / 2.0,
                    5.0,
                )?,
            }],
        );
    }
    // Virtual Time spans x112..136, crossing the page boundary at128.
    captions.insert(
        PanelCaption::Time,
        vec![
            CaptionPart {
                offset: 0.0,
                sprite: load_palette_sprite_rect(
                    atlas,
                    BattleWindowPage::A,
                    1,
                    224,
                    0,
                    32,
                    10,
                    16.0,
                    5.0,
                )?,
            },
            CaptionPart {
                offset: 16.0,
                sprite: load_palette_sprite_rect(
                    atlas,
                    BattleWindowPage::B,
                    1,
                    0,
                    0,
                    16,
                    10,
                    8.0,
                    5.0,
                )?,
            },
        ],
    );
    // Virtual Wait spans (0x60,8) with size 0x18 by 5, all on page A.
    captions.insert(
        PanelCaption::Wait,
        vec![CaptionPart {
            offset: 0.0,
            sprite: load_palette_sprite_rect(
                atlas,
                BattleWindowPage::A,
                1,
                0xc0,
                0x10,
                48,
                10,
                24.0,
                5.0,
            )?,
        }],
    );
    Ok(BattlePanelSprites {
        digits,
        captions,
        frame: load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 32, 0, 80, 20, 40.0, 10.0)?,
        // Virtual (0xa0,0x10,0x26,0xc) becomes page B (0x40,0x20) with 76 by 24 texture
        // pixels; each half carries the fill of one bar.
        barrier_frame: [
            load_palette_sprite_rect(atlas, BattleWindowPage::B, 1, 0x40, 0x20, 76, 12, 38.0, 6.0)?,
            load_palette_sprite_rect(atlas, BattleWindowPage::B, 1, 0x40, 0x2c, 76, 12, 38.0, 6.0)?,
        ],
        slash: load_palette_sprite_rect(atlas, BattleWindowPage::B, 1, 176, 0, 8, 16, 4.0, 8.0)?,
        // Virtual (0x80,8,8,8) palette 2 becomes page B ((0x80-128)*2, 8*2) at doubled size.
        group_marker: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::B,
            2,
            0,
            16,
            16,
            16,
            8.0,
            8.0,
        )?,
        points,
        // Virtual (0xf8,0x10,8,8) becomes page B ((0xf8-128)*2, 0x10*2) at doubled size.
        gil: load_palette_sprite_rect(atlas, BattleWindowPage::B, 7, 240, 32, 16, 16, 8.0, 8.0)?,
        // Virtual (0,0x10,0x28,0x10) becomes page A (0,0x20) at doubled size.
        mp_needed: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::A,
            1,
            0,
            32,
            80,
            32,
            40.0,
            16.0,
        )?,
        // Virtual (0x90,0x60,0x10,8) becomes page B ((0x90-128)*2, 0x60*2) at doubled size.
        unlimited: load_palette_sprite_rect(
            atlas,
            BattleWindowPage::B,
            6,
            32,
            192,
            32,
            16,
            16.0,
            8.0,
        )?,
        // Virtual (0x78,8,8,8) becomes page A (0x78*2, 8*2) at doubled size.
        times: load_palette_sprite_rect(atlas, BattleWindowPage::A, 7, 240, 16, 16, 16, 8.0, 8.0)?,
        // Virtual (0xe0, 0xc0, 0xa0; 0x40) becomes page B ((u-128)*2, 0x80) with palette 11.
        reel_symbols: [
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::B,
                11,
                0xc0,
                0x80,
                64,
                32,
                32.0,
                16.0,
            )?,
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::B,
                11,
                0x80,
                0x80,
                64,
                32,
                32.0,
                16.0,
            )?,
            load_palette_sprite_rect(
                atlas,
                BattleWindowPage::B,
                11,
                0x40,
                0x80,
                64,
                32,
                32.0,
                16.0,
            )?,
        ],
        // Virtual (0x38,0,0x18,6) is page A (0x70,0); virtual (0xc8,0x18,0x1a,6) is page B (0x90,0x30).
        limit_header: [
            load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 0x70, 0, 48, 12, 24.0, 6.0)?,
            load_palette_sprite_rect(atlas, BattleWindowPage::B, 1, 0x90, 0x30, 52, 12, 26.0, 6.0)?,
        ],
        // Level icons sit at virtual (0x40 + 8 * (level - 1), 0x10), page A texture (2u, 0x20).
        limit_levels: [
            load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 0x80, 0x20, 16, 16, 8.0, 8.0)?,
            load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 0x90, 0x20, 16, 16, 8.0, 8.0)?,
            load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 0xa0, 0x20, 16, 16, 8.0, 8.0)?,
            load_palette_sprite_rect(atlas, BattleWindowPage::A, 1, 0xb0, 0x20, 16, 16, 8.0, 8.0)?,
        ],
    })
}
