//! Supplies family 0 texture sources and native UV origins.
//!
//! The entries are in texture ID order.

use super::{TerrainTextureEntry, TerrainTextureSource as Source};

/// Lists the texture sources and source-page origins in texels.
pub(super) const ENTRIES: &[TerrainTextureEntry] = &[
    (Source::Static("rivshr.tex"), [192, 192]),
    (Source::Static("rivssr.tex"), [192, 224]),
    (Source::Static("rivstrt.tex"), [192, 160]),
    (
        Source::Animated {
            timing_index: 8,
            frames: &["rm1.tex", "rm2.tex", "rm3.tex", "rm4.tex"],
        },
        [32, 288],
    ),
    (Source::Static("rocet.tex"), [128, 160]),
    (Source::Static("rs_ss.tex"), [96, 224]),
    (Source::Static("sango.tex"), [224, 320]),
    (Source::Static("sango2.tex"), [224, 352]),
    (Source::Static("sango3.tex"), [128, 384]),
    (Source::Static("sango4.tex"), [0, 384]),
    (Source::Static("sdun.tex"), [0, 160]),
    (Source::Static("sdun02.tex"), [64, 160]),
    (
        Source::Animated {
            timing_index: 10,
            frames: &["sh1.tex", "sh2.tex", "sh3.tex", "sh4.tex"],
        },
        [32, 256],
    ),
    (
        Source::Animated {
            timing_index: 14,
            frames: &["sh_s1.tex", "sh_s2.tex", "sh_s3.tex", "sh_s4.tex"],
        },
        [224, 288],
    ),
    (Source::Static("shedge.tex"), [160, 160]),
    (
        Source::Animated {
            timing_index: 18,
            frames: &["shlm_1.tex", "shlm_2.tex", "shlm_3.tex", "shlm_4.tex"],
        },
        [192, 320],
    ),
    (Source::Static("shol.tex"), [128, 96]),
    (Source::Static("shol_s.tex"), [192, 192]),
    (Source::Static("shor.tex"), [0, 0]),
    (Source::Static("shor_s.tex"), [128, 192]),
    (Source::Static("shor_s2.tex"), [224, 416]),
    (Source::Static("shor_v.tex"), [192, 0]),
    (Source::Static("silo.tex"), [224, 32]),
    (Source::Static("slope.tex"), [0, 384]),
    (Source::Static("snow_es.tex"), [192, 480]),
    (Source::Static("snow_es2.tex"), [224, 480]),
    (Source::Static("snow_es3.tex"), [224, 448]),
    (Source::Static("snw_mt.tex"), [0, 0]),
    (Source::Static("snw_mtd.tex"), [128, 0]),
    (Source::Static("snw_mte.tex"), [0, 96]),
    (Source::Static("snw_mted.tex"), [64, 96]),
    (Source::Static("snw_mts.tex"), [64, 0]),
    (Source::Static("snw_mts2.tex"), [128, 192]),
    (Source::Static("snwfld.tex"), [0, 64]),
    (Source::Static("snwfld_s.tex"), [128, 128]),
    (Source::Static("snwgra.tex"), [192, 192]),
    (Source::Static("snwhm01.tex"), [32, 0]),
    (Source::Static("snwhm02.tex"), [32, 32]),
    (Source::Static("snwods.tex"), [224, 192]),
    (Source::Static("snwood.tex"), [192, 128]),
    (Source::Static("snwtrk.tex"), [96, 256]),
    (
        Source::Animated {
            timing_index: 15,
            frames: &["sse_s1.tex", "sse_s2.tex", "sse_s3.tex", "sse_s4.tex"],
        },
        [32, 320],
    ),
    (
        Source::Animated {
            timing_index: 11,
            frames: &["ssee1.tex", "ssee2.tex", "ssee3.tex", "ssee4.tex"],
        },
        [64, 288],
    ),
    (
        Source::Animated {
            timing_index: 7,
            frames: &["sst1.tex", "sst2.tex", "sst3.tex", "sst4.tex"],
        },
        [224, 256],
    ),
    (Source::Static("stown_r.tex"), [192, 256]),
    (Source::Static("stw_gro.tex"), [0, 384]),
    (Source::Static("subrg2.tex"), [224, 160]),
    (Source::Static("susbrg.tex"), [192, 96]),
    (Source::Static("sw_se.tex"), [0, 0]),
    (Source::Static("swclf_l.tex"), [64, 128]),
    (Source::Static("swclf_ld.tex"), [192, 128]),
    (Source::Static("swclf_lg.tex"), [0, 192]),
    (Source::Static("swclf_s.tex"), [128, 96]),
    (Source::Static("swclf_sd.tex"), [192, 96]),
    (Source::Static("swclf_sg.tex"), [32, 192]),
    (Source::Static("swclf_wg.tex"), [192, 192]),
    (Source::Static("swfld_s2.tex"), [128, 160]),
    (Source::Static("swfld_s3.tex"), [160, 192]),
    (Source::Static("swmd_cg.tex"), [128, 192]),
    (Source::Static("swmd_clf.tex"), [64, 192]),
    (
        Source::Animated {
            timing_index: 16,
            frames: &["swp1.tex", "swp2.tex", "swp3.tex", "swp4.tex"],
        },
        [0, 288],
    ),
    (Source::Static("trk.tex"), [128, 0]),
    (Source::Static("tyo_f.tex"), [128, 128]),
    (Source::Static("tyosnw.tex"), [64, 384]),
    (
        Source::Animated {
            timing_index: 5,
            frames: &["uf1.tex", "uf2.tex", "uf3.tex", "uf4.tex"],
        },
        [160, 256],
    ),
    (Source::Static("utai01.tex"), [32, 96]),
    (Source::Static("utai02.tex"), [224, 64]),
    (Source::Static("utai_gro.tex"), [128, 96]),
    (Source::Static("utaimt.tex"), [0, 128]),
    (Source::Static("utaimtd.tex"), [96, 96]),
    (Source::Static("utaimtg.tex"), [96, 128]),
    (
        Source::Animated {
            timing_index: 0,
            frames: &[
                "wa1.tex", "wa2.tex", "wa3.tex", "wa4.tex", "wa5.tex", "wa6.tex", "wa7.tex",
                "wa8.tex",
            ],
        },
        [192, 320],
    ),
    (
        Source::Animated {
            timing_index: 2,
            frames: &[
                "wzs1.tex", "wzs2.tex", "wzs3.tex", "wzs4.tex", "wzs5.tex", "wzs6.tex", "wzs7.tex",
                "wzs8.tex",
            ],
        },
        [128, 288],
    ),
    (Source::Static("wzshr.tex"), [160, 32]),
    (Source::Static("wzshr2.tex"), [32, 128]),
    (Source::Static("wzshrs.tex"), [32, 160]),
    (Source::Static("was.tex"), [0, 96]),
    (Source::Static("was_d.tex"), [0, 224]),
    (Source::Static("was_g.tex"), [0, 192]),
    (Source::Static("was_s.tex"), [128, 0]),
    (Source::Static("wasfld.tex"), [64, 256]),
    (Source::Static("wdedge.tex"), [64, 160]),
    (
        Source::Animated {
            timing_index: 1,
            frames: &[
                "we1.tex", "we2.tex", "we3.tex", "we4.tex", "we5.tex", "we6.tex", "we7.tex",
                "we8.tex",
            ],
        },
        [96, 256],
    ),
    (
        Source::Animated {
            timing_index: 3,
            frames: &[
                "we_s1.tex",
                "we_s2.tex",
                "we_s3.tex",
                "we_s4.tex",
                "we_s5.tex",
                "we_s6.tex",
                "we_s7.tex",
                "we_s8.tex",
            ],
        },
        [160, 288],
    ),
    (Source::Static("wedged.tex"), [128, 160]),
    (Source::Static("wod-e2.tex"), [64, 224]),
    (Source::Static("wood.tex"), [192, 0]),
    (Source::Static("wood_d.tex"), [192, 160]),
    (Source::Static("wtrk.tex"), [64, 96]),
];
