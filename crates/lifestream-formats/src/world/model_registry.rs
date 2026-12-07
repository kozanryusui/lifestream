//! Lists the world model registry: model names, skeletons, scales, and clip lists.
//!
//! Only the executable holds this registry, so this module supplies it as
//! data. Callers select the resources by logical identity and model choice.

/// Defines the source skeleton, animations, and scale for a world model.
#[derive(Debug)]
pub struct ModelResource {
    /// Resource name of the registry.
    pub name: &'static str,
    /// HRC filename under the world resource directory.
    pub skeleton: &'static str,
    /// Positive native scale integer; geometry and root translations use the same scale.
    pub raw_scale: u16,
    /// Animation filenames in native clip order.
    pub animations: &'static [&'static str],
}

impl ModelResource {
    /// Converts the registry scale to native world units per model unit.
    ///
    /// `model_scale = max(raw_scale / 512, 1) * 15.2`.
    pub fn world_scale(&self) -> f32 {
        (f32::from(self.raw_scale) / 512.0).max(1.0) * 15.2
    }
}

/// Defines the Cloud skeleton, scale, and ordered animation clips.
pub const CLOUD: ModelResource = ModelResource {
    name: "cloud",
    skeleton: "bbe.hrc",
    raw_scale: 512,
    animations: &[
        "bid.a", "bie.a", "bja.a", "bjb.a", "bjc.a", "bjd.a", "bje.a", "bka.a", "bkb.a", "bkc.a",
    ],
};

/// Defines the Tifa skeleton, scale, and ordered animation clips.
pub const TIFA: ModelResource = ModelResource {
    name: "tifa",
    skeleton: "dlb.hrc",
    raw_scale: 512,
    animations: &[
        "dse.a", "dta.a", "dtb.a", "dtc.a", "dtd.a", "dte.a", "dua.a", "dub.a", "duc.a", "dud.a",
        "due.a",
    ],
};

/// Defines the Cid skeleton, scale, and ordered animation clips.
pub const CID: ModelResource = ModelResource {
    name: "cid",
    skeleton: "ata.hrc",
    raw_scale: 512,
    animations: &[
        "aze.a", "baa.a", "bab.a", "bac.a", "bad.a", "bae.a", "bba.a", "bbb.a", "bbc.a", "bbd.a",
    ],
};

/// Defines the Chocobo skeleton, scale, and ordered animation clips.
pub const CHOKO: ModelResource = ModelResource {
    name: "choko",
    skeleton: "aja.hrc",
    raw_scale: 512,
    animations: &["asc.a", "asd.a", "ase.a"],
};

/// Defines the Tiny Bronco skeleton, scale, and ordered animation clips.
pub const TYBRCO: ModelResource = ModelResource {
    name: "tybrco",
    skeleton: "dva.hrc",
    raw_scale: 640,
    animations: &["dya.a"],
};

/// Defines the Buggy skeleton, scale, and ordered animation clips.
pub const BUGGY: ModelResource = ModelResource {
    name: "buggy",
    skeleton: "aba.hrc",
    raw_scale: 512,
    animations: &["age.a", "aha.a", "ahb.a", "ahc.a", "ahd.a", "ahe.a"],
};

/// Defines the barrier skeleton, scale, and ordered animation clips.
pub const BARRIER: ModelResource = ModelResource {
    name: "barrier",
    skeleton: "aaa.hrc",
    raw_scale: 3500,
    animations: &["aae.a"],
};

/// Defines the Fort Condor skeleton, scale, and ordered animation clips.
pub const CONDOR: ModelResource = ModelResource {
    name: "condor",
    skeleton: "bkd.hrc",
    raw_scale: 3200,
    animations: &["bld.a"],
};

/// Defines the rocket skeleton, scale, and ordered animation clips.
pub const ROCKET: ModelResource = ModelResource {
    name: "rocket",
    skeleton: "coc.hrc",
    raw_scale: 2300,
    animations: &["cpb.a"],
};

/// Defines the rocket base skeleton, scale, and ordered animation clips.
pub const ROCKETBASE: ModelResource = ModelResource {
    name: "rocketbase",
    skeleton: "cpc.hrc",
    raw_scale: 2300,
    animations: &["cqb.a"],
};

/// Defines the Gold Saucer skeleton, scale, and ordered animation clips.
pub const GOLDSAUCER: ModelResource = ModelResource {
    name: "goldsaucer",
    skeleton: "cfc.hrc",
    raw_scale: 2800,
    animations: &["cgc.a"],
};

/// Defines the Junon cannon skeleton, scale, and ordered animation clips.
pub const CANON: ModelResource = ModelResource {
    name: "canon",
    skeleton: "aia.hrc",
    raw_scale: 4096,
    animations: &["aie.a"],
};

/// Defines the rock skeleton, scale, and ordered animation clips.
pub const ROCK: ModelResource = ModelResource {
    name: "rock",
    skeleton: "cnb.hrc",
    raw_scale: 2100,
    animations: &["cob.a"],
};

/// Defines the Highwind skeleton, scale, and ordered animation clips.
pub const HIGHWIND: ModelResource = ModelResource {
    name: "highwind",
    skeleton: "cgd.hrc",
    raw_scale: 768,
    animations: &["cic.a"],
};

/// Defines the submarine skeleton, scale, and ordered animation clips.
pub const SBMRN: ModelResource = ModelResource {
    name: "sbmrn",
    skeleton: "ddd.hrc",
    raw_scale: 512,
    animations: &["dfe.a"],
};

/// Defines the tail skeleton, scale, and ordered animation clips.
pub const TAIL: ModelResource = ModelResource {
    name: "tail",
    skeleton: "dkc.hrc",
    raw_scale: 768,
    animations: &["dla.a"],
};

/// Defines the Diamond Weapon skeleton, scale, and ordered animation clips.
pub const DIAWEAPON: ModelResource = ModelResource {
    name: "diaweapon",
    skeleton: "bna.hrc",
    raw_scale: 1024,
    animations: &["btd.a", "bte.a", "bua.a", "bub.a", "buc.a"],
};

/// Defines the Midgar cannon skeleton, scale, and ordered animation clips.
pub const MIDGULCANON: ModelResource = ModelResource {
    name: "midgulcanon",
    skeleton: "cmb.hrc",
    raw_scale: 4096,
    animations: &["cna.a"],
};

/// Defines the alternate Highwind skeleton, scale, and ordered animation clips.
pub const HIGHWIND02: ModelResource = ModelResource {
    name: "highwind02",
    skeleton: "cid.hrc",
    raw_scale: 768,
    animations: &["cma.a"],
};

/// Defines the Ultima Weapon skeleton, scale, and ordered animation clips.
pub const ULTIMA: ModelResource = ModelResource {
    name: "ultima",
    skeleton: "dyb.hrc",
    raw_scale: 512,
    animations: &[
        "eic.a", "eid.a", "eie.a", "eja.a", "ejb.a", "ejc.a", "ejd.a",
    ],
};

/// Defines the Ruby Weapon skeleton, scale, and ordered animation clips.
pub const RUBY: ModelResource = ModelResource {
    name: "ruby",
    skeleton: "cqc.hrc",
    raw_scale: 640,
    animations: &["dda.a", "ddb.a", "ddc.a"],
};

/// Defines the warship skeleton, scale, and ordered animation clips.
pub const WARSHIP: ModelResource = ModelResource {
    name: "warship",
    skeleton: "eke.hrc",
    raw_scale: 440,
    animations: &["ena.a"],
};

/// Defines the Gelnika skeleton, scale, and ordered animation clips.
pub const GERNIKA: ModelResource = ModelResource {
    name: "gernika",
    skeleton: "cec.hrc",
    raw_scale: 4096,
    animations: &["cfb.a"],
};

/// Defines the underwater reactor skeleton, scale, and ordered animation clips.
pub const UNDERSEEMK: ModelResource = ModelResource {
    name: "underseemk",
    skeleton: "eje.hrc",
    raw_scale: 4096,
    animations: &["ekd.a"],
};

/// Defines the coral key skeleton, scale, and ordered animation clips.
pub const CORALKEY: ModelResource = ModelResource {
    name: "coralkey",
    skeleton: "ble.hrc",
    raw_scale: 768,
    animations: &["bme.a"],
};

/// Defines the underwater object skeleton, scale, and ordered animation clips.
pub const SEEOBJECT: ModelResource = ModelResource {
    name: "seeobject",
    skeleton: "dic.hrc",
    raw_scale: 2048,
    animations: &["djb.a"],
};

/// Defines the alternate submarine skeleton, scale, and ordered animation clips.
pub const SBMRN2: ModelResource = ModelResource {
    name: "sbmrn2",
    skeleton: "dga.hrc",
    raw_scale: 512,
    animations: &["dib.a"],
};

/// Defines the Emerald Weapon skeleton, scale, and ordered animation clips.
pub const EMERALD: ModelResource = ModelResource {
    name: "emerald",
    skeleton: "bud.hrc",
    raw_scale: 640,
    animations: &["cea.a", "ceb.a"],
};

/// Defines the snow pole skeleton, scale, and ordered animation clips.
pub const SNOWPOLE: ModelResource = ModelResource {
    name: "snowpole",
    skeleton: "djc.hrc",
    raw_scale: 768,
    animations: &["dkb.a"],
};

/// Lists every registry entry in registry order.
pub const MODELS: &[&ModelResource] = &[
    &CLOUD,
    &TIFA,
    &CID,
    &CHOKO,
    &TYBRCO,
    &BUGGY,
    &BARRIER,
    &CONDOR,
    &ROCKET,
    &ROCKETBASE,
    &GOLDSAUCER,
    &CANON,
    &ROCK,
    &HIGHWIND,
    &SBMRN,
    &TAIL,
    &DIAWEAPON,
    &MIDGULCANON,
    &HIGHWIND02,
    &ULTIMA,
    &RUBY,
    &WARSHIP,
    &GERNIKA,
    &UNDERSEEMK,
    &CORALKEY,
    &SEEOBJECT,
    &SBMRN2,
    &EMERALD,
    &SNOWPOLE,
];
