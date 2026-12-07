//! Lists the bike archive members by the indices that the course uses.
//!
//! Models, skeletons, animations and textures of `high-us.lgp` are selected by
//! index. These tables hold the archive member stems of those indices; texture
//! stems resolve to `.tex` members.

/// RSD stems indexed by model id.
///
/// Ids `0x00..=0x6d` are road scenery, `0x8c..=0xb4` are vehicle parts,
/// effects and backdrop layers. Unused ids repeat `shaa`.
pub(crate) const MODELS: [&str; 181] = [
    "shaa", "uhaa", "whaa", "yhaa", "aiaa", "ciaa", "eiaa", "giaa", "iiaa", "miaa", "oiaa", "qiaa",
    "siaa", "uiaa", "wiaa", "yiaa", "ajaa", "cjaa", "ejaa", "gjaa", "ijaa", "kjaa", "mjaa", "ojaa",
    "qjaa", "sjaa", "ujaa", "yjaa", "akaa", "ckaa", "ekaa", "gkaa", "ikaa", "kkaa", "mkaa", "okaa",
    "qkaa", "skaa", "ukaa", "wkaa", "ykaa", "alaa", "claa", "elaa", "glaa", "ilaa", "klaa", "shaa",
    "mlaa", "olaa", "qlaa", "slaa", "ulaa", "wlaa", "ylaa", "amaa", "cmaa", "emaa", "gmaa", "imaa",
    "kmaa", "mmaa", "omaa", "rmaa", "tmaa", "vmaa", "xmaa", "zmaa", "bnaa", "dnaa", "fnaa", "hnaa",
    "jnaa", "lnaa", "nnaa", "pnaa", "rnaa", "tnaa", "vnaa", "xnaa", "znaa", "boaa", "doaa", "foaa",
    "hoaa", "joaa", "loaa", "noaa", "poaa", "roaa", "toaa", "voaa", "xoaa", "zoaa", "bpaa", "gpaa",
    "ipaa", "kpaa", "mpaa", "opaa", "qpaa", "spaa", "upaa", "wpaa", "ypaa", "aqaa", "cqaa", "eqaa",
    "gqaa", "iqaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa",
    "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa",
    "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "shaa", "kqaa", "mqaa", "oqaa", "qqaa",
    "sqaa", "uqaa", "wqaa", "yqaa", "araa", "craa", "eraa", "graa", "iraa", "kraa", "mraa", "oraa",
    "qraa", "sraa", "shaa", "shaa", "shaa", "shaa", "uraa", "wraa", "zraa", "bsaa", "esaa", "gsaa",
    "isaa", "ksaa", "msaa", "psaa", "ssaa", "vsaa", "xsaa", "ataa", "ctaa", "etaa", "gtaa", "jtaa",
    "ntaa",
];

/// Describes an animated model of the archive.
pub(crate) struct SkeletonModel {
    /// HRC stem.
    pub skeleton: &'static str,
    /// Animation stems in clip order.
    pub clips: &'static [&'static str],
}

/// Animated models indexed by skeleton instance.
///
/// | Instances | Content |
/// | --- | --- |
/// | 0, 1 | Cloud and his bike |
/// | 2, 3 | Truck in the story and the G-Bike course |
/// | 4 | Boss bike |
/// | 5..=7 | Enemy riders |
/// | 8..=16 | Enemy bikes of types 0, 1 and 2, three each |
/// | 17 | Red XIII on the truck |
pub(crate) const SKELETONS: [SkeletonModel; 18] = [
    CLOUD,
    BIKE,
    TRUCK,
    G_BIKE_TRUCK,
    BOSS,
    RIDER,
    RIDER,
    RIDER,
    BIKE_LIGHT,
    BIKE_LIGHT,
    BIKE_LIGHT,
    BIKE_HEAVY,
    BIKE_HEAVY,
    BIKE_HEAVY,
    BIKE_RAIDER,
    BIKE_RAIDER,
    BIKE_RAIDER,
    RED,
];

/// Cloud (`cloud_sk`).
const CLOUD: SkeletonModel = SkeletonModel {
    skeleton: "caaa",
    clips: &["dgaa", "egaa", "fgaa", "ggaa", "hgaa", "igaa", "jgaa"],
};
/// Cloud's bike (`c_bike_sk`).
const BIKE: SkeletonModel = SkeletonModel {
    skeleton: "pbaa",
    clips: &["kgaa", "lgaa", "mgaa", "ngaa", "ogaa", "pgaa"],
};
/// Story truck (`mizet_sk`).
const TRUCK: SkeletonModel = SkeletonModel {
    skeleton: "ybaa",
    clips: &["qgaa", "rgaa", "sgaa", "tgaa"],
};
/// G-Bike truck (`mizet_sk`).
const G_BIKE_TRUCK: SkeletonModel = SkeletonModel {
    skeleton: "ycaa",
    clips: &["qgaa", "rgaa", "sgaa", "tgaa"],
};
/// Boss bike (`bos_sk`).
const BOSS: SkeletonModel = SkeletonModel {
    skeleton: "zcaa",
    clips: &["ugaa"],
};
/// Enemy rider (`rid_1_sk`).
const RIDER: SkeletonModel = SkeletonModel {
    skeleton: "ydaa",
    clips: &["vgaa", "wgaa", "xgaa", "ygaa", "zgaa", "ahaa"],
};
/// Enemy bike type 0 (`bik_1_n_sk`).
const BIKE_LIGHT: SkeletonModel = SkeletonModel {
    skeleton: "veaa",
    clips: &["bhaa", "chaa", "dhaa", "ehaa", "fhaa"],
};
/// Enemy bike type 1 (`bik_2s_sk`).
const BIKE_HEAVY: SkeletonModel = SkeletonModel {
    skeleton: "efaa",
    clips: &["ghaa", "hhaa", "ihaa", "jhaa", "khaa"],
};
/// Enemy bike type 2 (`bik_3s_sk`).
const BIKE_RAIDER: SkeletonModel = SkeletonModel {
    skeleton: "nfaa",
    clips: &["lhaa", "mhaa", "nhaa", "ohaa", "phaa"],
};
/// Red XIII (`red_sk`).
const RED: SkeletonModel = SkeletonModel {
    skeleton: "wfaa",
    clips: &["qhaa", "rhaa"],
};

/// Road floor texture stems indexed by road style.
pub(crate) const FLOOR_TEXTURES: [&str; 11] = [
    "fpaa", "ptaa", "qtaa", "rtaa", "epaa", "staa", "ttaa", "utaa", "vtaa", "wtaa", "xtaa",
];

/// Road wall texture stems indexed by wall texture index.
pub(crate) const WALL_TEXTURES: [&str; 8] = [
    "ytaa", "ztaa", "auaa", "buaa", "cuaa", "duaa", "euaa", "fuaa",
];

/// HUD texture stems of the story course: frames and bars, then faces.
pub(crate) const STORY_HUD_TEXTURES: [&str; 2] = ["muaa", "nuaa"];

/// HUD texture stems of the G-Bike course: three messages, labels, score
/// digits and best score digits.
pub(crate) const G_BIKE_HUD_TEXTURES: [&str; 6] = ["guaa", "huaa", "iuaa", "juaa", "kuaa", "luaa"];
