//! Holds the chocobo race tables that only the executable holds.
//!
//! `cargo run -p tools -- gen chocobo-tables` writes this file. The types
//! live in [`crate::tables`].

use crate::tables::{
    CameraPreset, ClassStats, CourseObject, HudSprite, ModelInstance, PrizeCandidate, SoundTrigger,
    TicketCell,
};

/// Model instances of the long course: chocobos `0..=5`, jockeys `6..=15`, then animated course objects.
pub(crate) static LONG_INSTANCES: [ModelInstance; 31] = [
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ea.hrc",
        animations: &["eo.a", "ep.a", "eq.a", "er.a", "es.a", "et.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "mi.hrc",
        animations: &["mw.a", "mx.a", "my.a", "mz.a", "na.a", "nb.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "nc.hrc",
        animations: &["nq.a", "nr.a", "ns.a", "nt.a", "nu.a", "nv.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "lp.hrc",
        animations: &["md.a", "me.a", "mf.a", "mg.a", "mh.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "la.hrc",
        animations: &["lj.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ku.hrc",
        animations: &["kw.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "lk.hrc",
        animations: &["lo.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "kr.hrc",
        animations: &["kt.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ko.hrc",
        animations: &["kq.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "jl.hrc",
        animations: &["jn.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "ju.hrc",
        animations: &["kd.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ke.hrc",
        animations: &["kn.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "jo.hrc",
        animations: &["jq.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "jr.hrc",
        animations: &["jt.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "hr.hrc",
        animations: &["ia.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ib.hrc",
        animations: &["ie.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "eu.hrc",
        animations: &["ey.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "fi.hrc",
        animations: &["gj.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "fi.hrc",
        animations: &["gj.a"],
        additive: false,
    },
];

/// Sprite textures of the long course.
pub(crate) static LONG_SPRITE_TEXTURES: [&str; 36] = [
    "od.tex", "oe.tex", "of.tex", "og.tex", "oh.tex", "oi.tex", "oj.tex", "ok.tex", "ol.tex",
    "om.tex", "on.tex", "oo.tex", "op.tex", "oq.tex", "or.tex", "os.tex", "ot.tex", "ou.tex",
    "ov.tex", "ow.tex", "ox.tex", "oy.tex", "oz.tex", "pa.tex", "pb.tex", "pc.tex", "pd.tex",
    "pe.tex", "pf.tex", "pg.tex", "ph.tex", "pi.tex", "pj.tex", "pk.tex", "pl.tex", "pm.tex",
];

/// Index into [`LONG_SPRITE_TEXTURES`] per sprite of the long course.
pub(crate) static LONG_SPRITE_TEXTURE_INDEX: [u8; 255] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5,
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8, 8, 8, 9,
    9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 11, 11, 11, 12, 12, 12, 13, 13,
    13, 13, 13, 14, 14, 14, 14, 15, 15, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 17,
    18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 19, 19, 19, 19, 20, 20, 21, 21, 21, 21, 21, 21, 21,
    21, 21, 21, 21, 22, 22, 22, 22, 22, 22, 22, 22, 22, 22, 22, 23, 23, 23, 23, 23, 23, 23, 23, 24,
    24, 24, 24, 24, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25,
    25, 25, 26, 26, 26, 26, 26, 26, 27, 27, 27, 27, 27, 27, 27, 27, 27, 27, 27, 28, 28, 28, 28, 29,
    29, 29, 29, 30, 30, 30, 30, 31, 31, 31, 32, 32, 32, 32, 33, 33, 33, 33, 33, 33, 33, 33, 33, 33,
    33, 33, 33, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 34, 35, 35, 35,
];

/// Camera presets of the long course, selected by the waypoint camera preset of a watched race.
pub(crate) static LONG_CAMERA_PRESETS: [CameraPreset; 19] = [
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -659, 10, -8198, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 1,
        values: [500, 0, 0, 0, 50, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, 8503, 500, -3281, 120, 4146, 238, 500, 210],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 4, 1400, 4, 4, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, 15537, 1352, -2906, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 2,
        values: [1000, 0, 0, 0, 320, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, 11315, 1800, 6027, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 3, 1000, 3, 5, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, 3882, 1800, 7353, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, -2097, 2359, 7900, 550, 1191, 1600, 7636, 660],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 3, 2000, 4, 3, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 2,
        values: [400, 0, 0, 0, 730, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -8594, 2800, 1389, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 2,
        values: [700, 0, 0, 0, 800, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 4, 1400, 2, 4, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 0,
        values: [1400, 0, 0, 0, 1020, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -8328, 802, -3122, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 6, 1400, 3, 6, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 1,
        values: [300, 0, 0, 0, 510, 0, 0, 0, 0],
    },
];

/// Animated objects of the long course.
pub(crate) static LONG_OBJECTS: [CourseObject; 15] = [
    CourseObject {
        position: [6745, 1750, 5320],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [216, 135, 124],
        instance: 17,
    },
    CourseObject {
        position: [-3369, 10, -8209],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 128],
        instance: 16,
    },
    CourseObject {
        position: [-3050, 3020, 5380],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 126, 128],
        instance: 18,
    },
    CourseObject {
        position: [10276, 1581, -2870],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 128, 128],
        instance: 19,
    },
    CourseObject {
        position: [5614, 1670, 12250],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 20,
    },
    CourseObject {
        position: [-8640, 0, -6484],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 21,
    },
    CourseObject {
        position: [3074, 2201, 6336],
        looped: true,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 22,
    },
    CourseObject {
        position: [3074, 2201, 6336],
        looped: true,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 23,
    },
    CourseObject {
        position: [-6907, 12, -8769],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 24,
    },
    CourseObject {
        position: [-5245, 16, -8772],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 25,
    },
    CourseObject {
        position: [-3459, 10, -8772],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 26,
    },
    CourseObject {
        position: [-3459, 10, -8772],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 27,
    },
    CourseObject {
        position: [-9292, 2664, -9378],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 28,
    },
    CourseObject {
        position: [-10999, 897, -1482],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 29,
    },
    CourseObject {
        position: [-10999, 897, -1482],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 180, 0],
        instance: 30,
    },
];

/// Sound triggers of the long course: sound command and six arguments.
pub(crate) static LONG_SOUND_TRIGGERS: [SoundTrigger; 21] = [
    SoundTrigger {
        command: 0xa4,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa5,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa6,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa7,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [64, 38, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [64, 197, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [90, 151, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [396, 396, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa4,
        arguments: [120, 0, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xe4,
        arguments: [127, 0, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [64, 37, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x2a,
        arguments: [40, 144, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x2b,
        arguments: [104, 144, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xe4,
        arguments: [64, 144, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa4,
        arguments: [1, 127, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xc1,
        arguments: [120, 80, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa4,
        arguments: [120, 127, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa4,
        arguments: [120, 40, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [64, 563, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [64, 561, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [100, 464, 0, 0, 0, 0],
    },
];

/// Model instances of the short course: chocobos `0..=5`, jockeys `6..=15`, then animated course objects.
pub(crate) static SHORT_INSTANCES: [ModelInstance; 35] = [
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "cd.hrc",
        animations: &["db.a", "dc.a", "dd.a", "de.a", "df.a", "dg.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ea.hrc",
        animations: &["eo.a", "ep.a", "eq.a", "er.a", "es.a", "et.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "mi.hrc",
        animations: &["mw.a", "mx.a", "my.a", "mz.a", "na.a", "nb.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "nc.hrc",
        animations: &["nq.a", "nr.a", "ns.a", "nt.a", "nu.a", "nv.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "lp.hrc",
        animations: &["md.a", "me.a", "mf.a", "mg.a", "mh.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "dh.hrc",
        animations: &["dv.a", "dw.a", "dx.a", "dy.a", "dz.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "la.hrc",
        animations: &["lj.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "il.hrc",
        animations: &["ip.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "iv.hrc",
        animations: &["ix.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "iq.hrc",
        animations: &["iu.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "iy.hrc",
        animations: &["ja.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "jb.hrc",
        animations: &["je.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "jf.hrc",
        animations: &["jk.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "if.hrc",
        animations: &["ik.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "gw.hrc",
        animations: &["gy.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "gz.hrc",
        animations: &["hb.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "hc.hrc",
        animations: &["he.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "hf.hrc",
        animations: &["hh.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "hi.hrc",
        animations: &["hk.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "hl.hrc",
        animations: &["hn.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "ho.hrc",
        animations: &["hq.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "gk.hrc",
        animations: &["gv.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "hr.hrc",
        animations: &["ia.a"],
        additive: false,
    },
    ModelInstance {
        skeleton: "ib.hrc",
        animations: &["ie.a"],
        additive: true,
    },
    ModelInstance {
        skeleton: "ez.hrc",
        animations: &["fh.a"],
        additive: true,
    },
];

/// Sprite textures of the short course.
pub(crate) static SHORT_SPRITE_TEXTURES: [&str; 7] = [
    "nw.tex", "nx.tex", "ny.tex", "nz.tex", "oa.tex", "ob.tex", "oc.tex",
];

/// Index into [`SHORT_SPRITE_TEXTURES`] per sprite of the short course.
pub(crate) static SHORT_SPRITE_TEXTURE_INDEX: [u8; 90] = [
    0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 3, 3, 3, 3,
    3, 1, 3, 3, 3, 3, 3, 3, 3, 3, 1, 4, 4, 4, 4, 4, 4, 4, 4, 1, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
];

/// Camera presets of the short course, selected by the waypoint camera preset of a watched race.
pub(crate) static SHORT_CAMERA_PRESETS: [CameraPreset; 16] = [
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -659, 200, -8198, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, 2222, 200, -8359, 0, -3729, 300, -9336, 60],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, 2825, 310, -7464, 50, 2422, 281, -917, 140],
    },
    CameraPreset {
        mode: 2,
        parameter: 1,
        values: [1700, 0, 0, 0, 120, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, -2704, 3868, -3086, 295, -2026, 3012, 1770, 508],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -5973, 3700, 4776, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, -8083, 2900, 1358, 450, -5977, 2712, 5904, 560],
    },
    CameraPreset {
        mode: 2,
        parameter: 2,
        values: [100, 0, 0, 0, 580, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -14930, 1992, 7423, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 3,
        values: [700, 0, 0, 0, 680, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 2,
        parameter: 1,
        values: [700, 0, 0, 0, 170, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 1,
        values: [0, -13972, 2538, 531, 0, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, -11608, 1001, -3321, 730, -11211, 1108, -105, 790],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 4, 1400, 4, 4, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 3,
        parameter: 0,
        values: [0, 9, 1200, 5, 5, 0, 0, 0, 0],
    },
    CameraPreset {
        mode: 1,
        parameter: 0,
        values: [0, -9208, 512, -5262, 792, -9015, 568, -3013, 840],
    },
];

/// Animated objects of the short course.
pub(crate) static SHORT_OBJECTS: [CourseObject; 19] = [
    CourseObject {
        position: [2422, 281, -691],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 128],
        instance: 16,
    },
    CourseObject {
        position: [-5193, 3322, 8641],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 17,
    },
    CourseObject {
        position: [-5181, 3170, 8722],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 18,
    },
    CourseObject {
        position: [-6677, 2852, -128],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 19,
    },
    CourseObject {
        position: [-6651, 2720, -193],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 20,
    },
    CourseObject {
        position: [-6984, 616, -7235],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 21,
    },
    CourseObject {
        position: [-7242, 330, -8769],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 22,
    },
    CourseObject {
        position: [-8861, 84, -6792],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 23,
    },
    CourseObject {
        position: [-2612, 2283, 151],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 24,
    },
    CourseObject {
        position: [-2898, 1922, 1113],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 25,
    },
    CourseObject {
        position: [-2514, 3342, -813],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 26,
    },
    CourseObject {
        position: [-2070, 1333, 1968],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 27,
    },
    CourseObject {
        position: [-4539, 1782, 29],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 28,
    },
    CourseObject {
        position: [-2541, 2230, -2086],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 29,
    },
    CourseObject {
        position: [-638, 2769, 284],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 30,
    },
    CourseObject {
        position: [-10237, 1530, -353],
        looped: false,
        step: 0,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 31,
    },
    CourseObject {
        position: [-3459, 10, -8772],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 32,
    },
    CourseObject {
        position: [-3459, 10, -8772],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 33,
    },
    CourseObject {
        position: [-11361, 3962, 4677],
        looped: true,
        step: 1,
        frame: 0,
        rotation: [192, 0, 0],
        instance: 34,
    },
];

/// Sound triggers of the short course: sound command and six arguments.
pub(crate) static SHORT_SOUND_TRIGGERS: [SoundTrigger; 18] = [
    SoundTrigger {
        command: 0xa4,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa5,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa6,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa7,
        arguments: [8, 1, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [64, 38, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [32, 197, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [64, 191, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa4,
        arguments: [1, 127, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xc1,
        arguments: [120, 100, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [50, 381, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa5,
        arguments: [16, 127, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [90, 151, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x28,
        arguments: [60, 7, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa5,
        arguments: [120, 0, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xe4,
        arguments: [127, 0, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xe4,
        arguments: [64, 0, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0xa5,
        arguments: [60, 127, 0, 0, 0, 0],
    },
    SoundTrigger {
        command: 0x29,
        arguments: [64, 410, 0, 0, 0, 0],
    },
];

/// Sprites of the long course drawn with mirrored texture coordinates.
pub(crate) static LONG_MIRRORED_SPRITES: [u16; 53] = [
    102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 134, 135, 136, 137, 138,
    139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 191, 192,
    193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203, 204, 205, 206, 207,
];

/// Dash and run speed ranges of the other runners per race class.
pub(crate) static CLASS_STATS: [ClassStats; 4] = [
    ClassStats {
        dash_base: 2500,
        dash_range: 500,
        run_base: 1700,
        run_range: 200,
    },
    ClassStats {
        dash_base: 3000,
        dash_range: 600,
        run_base: 2200,
        run_range: 300,
    },
    ClassStats {
        dash_base: 3500,
        dash_range: 700,
        run_base: 3000,
        run_range: 500,
    },
    ClassStats {
        dash_base: 5000,
        dash_range: 800,
        run_base: 4000,
        run_range: 500,
    },
];

/// Ticket price per race class and ticket count `0..=3`.
pub(crate) static TICKET_PRICES: [[u32; 4]; 4] = [
    [0, 100, 200, 300],
    [0, 200, 400, 600],
    [0, 300, 600, 900],
    [0, 500, 1000, 1500],
];

/// Prize candidates of the race classes C, B, A and S.
pub(crate) static PRIZE_LISTS: [&[PrizeCandidate]; 4] = [
    &[
        PrizeCandidate {
            slot: 23,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 8,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 21,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 22,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 20,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 11,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 12,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 13,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 20,
            later_discs_only: false,
            top: true,
        },
    ],
    &[
        PrizeCandidate {
            slot: 8,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 10,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 20,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 18,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 8,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 23,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 21,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 22,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 23,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 11,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 12,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 13,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 9,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 5,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 23,
            later_discs_only: false,
            top: false,
        },
    ],
    &[
        PrizeCandidate {
            slot: 8,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 10,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 14,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 15,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 12,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 16,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 1,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 5,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 11,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 12,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 13,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 9,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 23,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 8,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 0,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 9,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 20,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 12,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 4,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 6,
            later_discs_only: true,
            top: true,
        },
    ],
    &[
        PrizeCandidate {
            slot: 18,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 10,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 9,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 1,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 5,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 6,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 14,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 15,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 11,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 15,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 20,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 16,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 17,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 18,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 0,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 14,
            later_discs_only: false,
            top: false,
        },
        PrizeCandidate {
            slot: 4,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 9,
            later_discs_only: false,
            top: true,
        },
        PrizeCandidate {
            slot: 7,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 16,
            later_discs_only: true,
            top: false,
        },
        PrizeCandidate {
            slot: 3,
            later_discs_only: true,
            top: true,
        },
        PrizeCandidate {
            slot: 2,
            later_discs_only: true,
            top: true,
        },
    ],
];

/// Prize item written to bank 3 byte 28 per prize slot.
pub(crate) static PRIZE_ITEMS: [u8; 24] = [
    0, 1, 2, 3, 8, 10, 11, 9, 12, 13, 19, 20, 21, 22, 4, 5, 6, 7, 14, 15, 17, 18, 23, 16,
];

/// Ticket cells of the runner pairs, first runner below the second.
pub(crate) static TICKET_CELLS: [TicketCell; 15] = [
    TicketCell {
        first: 0,
        second: 1,
        column: 0,
        row: 0,
    },
    TicketCell {
        first: 0,
        second: 2,
        column: 1,
        row: 0,
    },
    TicketCell {
        first: 0,
        second: 3,
        column: 2,
        row: 0,
    },
    TicketCell {
        first: 0,
        second: 4,
        column: 3,
        row: 0,
    },
    TicketCell {
        first: 0,
        second: 5,
        column: 4,
        row: 0,
    },
    TicketCell {
        first: 1,
        second: 2,
        column: 0,
        row: 1,
    },
    TicketCell {
        first: 1,
        second: 3,
        column: 1,
        row: 1,
    },
    TicketCell {
        first: 1,
        second: 4,
        column: 2,
        row: 1,
    },
    TicketCell {
        first: 1,
        second: 5,
        column: 3,
        row: 1,
    },
    TicketCell {
        first: 2,
        second: 3,
        column: 4,
        row: 1,
    },
    TicketCell {
        first: 2,
        second: 4,
        column: 0,
        row: 2,
    },
    TicketCell {
        first: 2,
        second: 5,
        column: 1,
        row: 2,
    },
    TicketCell {
        first: 3,
        second: 4,
        column: 2,
        row: 2,
    },
    TicketCell {
        first: 3,
        second: 5,
        column: 3,
        row: 2,
    },
    TicketCell {
        first: 4,
        second: 5,
        column: 4,
        row: 2,
    },
];

/// Name of the rival runner in field text encoding, padded with `0xFF`.
pub(crate) static RIVAL_NAME: [u8; 8] = [52, 37, 41, 47, 40, 255, 255, 255];

/// Model tint per runner of the other runners: signed red, green and blue offsets in 1/128 of full intensity.
pub(crate) static RUNNER_TINTS: [[i8; 3]; 6] = [
    [0, 80, 0],
    [0, 0, 80],
    [80, 20, 40],
    [80, -40, -40],
    [40, -40, 80],
    [80, 80, 80],
];

/// Model tint per player chocobo color: signed red, green and blue offsets in 1/128 of full intensity.
pub(crate) static PLAYER_TINTS: [[i8; 3]; 8] = [
    [80, 80, 0],
    [0, 80, 0],
    [0, 80, 80],
    [-80, -80, -80],
    [99, 47, -117],
    [0, 0, 0],
    [80, 80, 0],
    [0, 80, 0],
];

/// Animation length in frames per runner animation id.
pub(crate) static ANIMATION_LENGTHS: [u8; 7] = [24, 18, 20, 20, 20, 18, 30];

/// Panels of the ticket screen.
pub(crate) static TICKET_PANELS: [HudSprite; 10] = [
    HudSprite {
        stream: 2,
        position: [6, 3],
        size: [232, 34],
        uv: [0.0625, 0.0],
        uv_size: [0.90625, 0.132812],
        depth: 0.9755,
    },
    HudSprite {
        stream: 2,
        position: [238, 3],
        size: [76, 34],
        uv: [0.0625, 0.1875],
        uv_size: [0.2968, 0.132812],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [192, 38],
        size: [122, 22],
        uv: [0.5, 0.06],
        uv_size: [0.48, 0.09],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [192, 61],
        size: [122, 22],
        uv: [0.5, 0.19],
        uv_size: [0.48, 0.09],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [192, 84],
        size: [122, 22],
        uv: [0.5, 0.32],
        uv_size: [0.48, 0.09],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [192, 107],
        size: [122, 101],
        uv: [0.5, 0.45],
        uv_size: [0.48, 0.39],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [192, 105],
        size: [20, 11],
        uv: [0.0, 0.797],
        uv_size: [0.08, 0.043],
        depth: 0.97,
    },
    HudSprite {
        stream: 3,
        position: [294, 105],
        size: [20, 11],
        uv: [0.0, 0.8555],
        uv_size: [0.08, 0.043],
        depth: 0.97,
    },
    HudSprite {
        stream: 3,
        position: [192, 209],
        size: [122, 22],
        uv: [0.5, 0.851],
        uv_size: [0.48, 0.08593],
        depth: 0.9755,
    },
    HudSprite {
        stream: 2,
        position: [6, 152],
        size: [174, 79],
        uv: [0.06, 0.39],
        uv_size: [0.68, 0.31],
        depth: 0.9755,
    },
];

/// Labels of the ticket screen.
pub(crate) static TICKET_LABELS: [HudSprite; 11] = [
    HudSprite {
        stream: 6,
        position: [14, 14],
        size: [97, 25],
        uv: [0.0, 0.0],
        uv_size: [0.7617, 0.1953],
        depth: 0.9555,
    },
    HudSprite {
        stream: 6,
        position: [191, 10],
        size: [80, 24],
        uv: [0.0, 0.25],
        uv_size: [0.625, 0.1875],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [194, 40],
        size: [64, 9],
        uv: [0.0625, 0.246],
        uv_size: [0.5, 0.07],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [194, 63],
        size: [64, 9],
        uv: [0.0625, 0.371],
        uv_size: [0.5, 0.07],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [194, 86],
        size: [32, 9],
        uv: [0.1875, 0.496],
        uv_size: [0.25, 0.07],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [11, 155],
        size: [32, 12],
        uv: [0.6875, 0.496],
        uv_size: [0.25, 0.09],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [295, 48],
        size: [24, 12],
        uv: [0.6875, 0.3711],
        uv_size: [0.1875, 0.09],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [290, 218],
        size: [32, 12],
        uv: [0.6875, 0.2461],
        uv_size: [0.25, 0.09],
        depth: 0.9555,
    },
    HudSprite {
        stream: 10,
        position: [256, 192],
        size: [26, 16],
        uv: [0.46875, 0.0],
        uv_size: [0.203, 0.125],
        depth: 0.555,
    },
    HudSprite {
        stream: 8,
        position: [276, 10],
        size: [32, 28],
        uv: [0.0, 0.0],
        uv_size: [0.97, 0.88],
        depth: 0.9555,
    },
    HudSprite {
        stream: 7,
        position: [125, 14],
        size: [57, 24],
        uv: [0.0, 0.0],
        uv_size: [0.4453, 0.1875],
        depth: 0.9555,
    },
];

/// Runner number of the ticket screen runner page, by runner.
pub(crate) static PAGE_NUMBERS: [HudSprite; 6] = [
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.0, 0.5781],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.25, 0.5781],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.5, 0.5781],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.75, 0.5781],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.0, 0.3047],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
    HudSprite {
        stream: 10,
        position: [286, 181],
        size: [20, 24],
        uv: [0.25, 0.3047],
        uv_size: [0.15625, 0.1875],
        depth: 0.222,
    },
];

/// Background tiles of the ticket and result screens.
pub(crate) static BACKGROUNDS: [HudSprite; 2] = [
    HudSprite {
        stream: 0,
        position: [0, 0],
        size: [256, 232],
        uv: [0.0, 0.0],
        uv_size: [1.0, 1.0],
        depth: 0.999,
    },
    HudSprite {
        stream: 1,
        position: [256, 0],
        size: [64, 232],
        uv: [0.0, 0.0],
        uv_size: [1.0, 1.0],
        depth: 0.999,
    },
];

/// Tier icons beside the prize names, by prize tier.
pub(crate) static PRIZE_ICONS: [HudSprite; 3] = [
    HudSprite {
        stream: 9,
        position: [0, 0],
        size: [16, 16],
        uv: [0.14, 0.07],
        uv_size: [0.25, 0.13],
        depth: 0.9444,
    },
    HudSprite {
        stream: 9,
        position: [0, 0],
        size: [16, 16],
        uv: [0.14, 0.34],
        uv_size: [0.25, 0.13],
        depth: 0.9444,
    },
    HudSprite {
        stream: 9,
        position: [0, 0],
        size: [16, 16],
        uv: [0.14, 0.6],
        uv_size: [0.25, 0.13],
        depth: 0.9444,
    },
];

/// Runner number bubbles of the result screen, by runner.
pub(crate) static WINNER_BUBBLES: [HudSprite; 6] = [
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.0, 0.0],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.25, 0.0],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.5, 0.0],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.75, 0.0],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.0, 0.5],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [0, 0],
        size: [20, 24],
        uv: [0.25, 0.5],
        uv_size: [0.15625, 0.375],
        depth: 0.9555,
    },
];

/// Labels of the result screen.
pub(crate) static RESULT_LABELS: [HudSprite; 11] = [
    HudSprite {
        stream: 7,
        position: [11, 155],
        size: [32, 12],
        uv: [0.6875, 0.5],
        uv_size: [0.25, 0.09],
        depth: 0.9555,
    },
    HudSprite {
        stream: 12,
        position: [187, 36],
        size: [32, 26],
        uv: [0.0, 0.0],
        uv_size: [0.97, 0.41],
        depth: 0.9555,
    },
    HudSprite {
        stream: 12,
        position: [187, 68],
        size: [32, 24],
        uv: [0.0, 0.41],
        uv_size: [0.97, 0.38],
        depth: 0.9555,
    },
    HudSprite {
        stream: 10,
        position: [195, 108],
        size: [28, 16],
        uv: [0.0, 0.0],
        uv_size: [0.21875, 0.125],
        depth: 0.9555,
    },
    HudSprite {
        stream: 10,
        position: [195, 139],
        size: [28, 16],
        uv: [0.0, 0.125],
        uv_size: [0.21875, 0.125],
        depth: 0.9555,
    },
    HudSprite {
        stream: 10,
        position: [195, 168],
        size: [28, 16],
        uv: [0.2343, 0.0],
        uv_size: [0.21875, 0.125],
        depth: 0.9555,
    },
    HudSprite {
        stream: 10,
        position: [195, 198],
        size: [28, 16],
        uv: [0.2343, 0.125],
        uv_size: [0.21875, 0.125],
        depth: 0.9555,
    },
    HudSprite {
        stream: 6,
        position: [20, 10],
        size: [128, 24],
        uv: [0.0, 0.5],
        uv_size: [0.997, 0.19],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [220, 37],
        size: [24, 16],
        uv: [0.0, 0.0],
        uv_size: [0.09, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [220, 70],
        size: [16, 16],
        uv: [0.13, 0.0],
        uv_size: [0.06, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 13,
        position: [232, 15],
        size: [12, 10],
        uv: [0.5, 0.625],
        uv_size: [0.09375, 0.15625],
        depth: 0.9555,
    },
];

/// Panels of the result screen.
pub(crate) static RESULT_PANELS: [HudSprite; 9] = [
    HudSprite {
        stream: 2,
        position: [6, 3],
        size: [232, 34],
        uv: [0.0625, 0.0],
        uv_size: [0.90625, 0.132812],
        depth: 0.9755,
    },
    HudSprite {
        stream: 2,
        position: [238, 3],
        size: [76, 34],
        uv: [0.0625, 0.1875],
        uv_size: [0.2968, 0.132812],
        depth: 0.9755,
    },
    HudSprite {
        stream: 3,
        position: [186, 49],
        size: [128, 26],
        uv: [0.0, 0.06],
        uv_size: [0.5, 0.1],
        depth: 0.9655,
    },
    HudSprite {
        stream: 3,
        position: [186, 82],
        size: [128, 26],
        uv: [0.0, 0.19],
        uv_size: [0.5, 0.1],
        depth: 0.9655,
    },
    HudSprite {
        stream: 3,
        position: [192, 115],
        size: [122, 26],
        uv: [0.0, 0.32],
        uv_size: [0.48, 0.1],
        depth: 0.9655,
    },
    HudSprite {
        stream: 3,
        position: [192, 145],
        size: [122, 26],
        uv: [0.0, 0.45],
        uv_size: [0.4765, 0.10156],
        depth: 0.9655,
    },
    HudSprite {
        stream: 3,
        position: [192, 175],
        size: [122, 26],
        uv: [0.0, 0.58],
        uv_size: [0.4765, 0.10156],
        depth: 0.9655,
    },
    HudSprite {
        stream: 3,
        position: [192, 205],
        size: [122, 23],
        uv: [0.0, 0.71],
        uv_size: [0.4765, 0.0899],
        depth: 0.9655,
    },
    HudSprite {
        stream: 2,
        position: [6, 152],
        size: [174, 79],
        uv: [0.06, 0.39],
        uv_size: [0.6796, 0.31],
        depth: 0.9655,
    },
];

/// Number digits: the first record holds `0..=6`, the second `7..=9`.
pub(crate) static DIGITS: [HudSprite; 2] = [
    HudSprite {
        stream: 10,
        position: [0, 0],
        size: [16, 16],
        uv: [0.0625, 0.836],
        uv_size: [0.125, 0.125],
        depth: 0.955,
    },
    HudSprite {
        stream: 10,
        position: [0, 0],
        size: [16, 16],
        uv: [0.46875, 0.3125],
        uv_size: [0.125, 0.125],
        depth: 0.955,
    },
];

/// Runner numbers of the result list, by runner.
pub(crate) static RANK_NUMBERS: [HudSprite; 6] = [
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.1875, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.25, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.3125, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.375, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.4375, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
    HudSprite {
        stream: 11,
        position: [0, 0],
        size: [15, 16],
        uv: [0.5, 0.0],
        uv_size: [0.0585, 0.13],
        depth: 0.9555,
    },
];

/// Crowns of the first and the second runner.
pub(crate) static PHOTO_FINISH: [HudSprite; 2] = [
    HudSprite {
        stream: 14,
        position: [15, 26],
        size: [24, 24],
        uv: [0.0, 0.0],
        uv_size: [0.75, 0.75],
        depth: 0.222,
    },
    HudSprite {
        stream: 15,
        position: [53, 34],
        size: [24, 24],
        uv: [0.0, 0.0],
        uv_size: [0.75, 0.75],
        depth: 0.222,
    },
];

/// Automatic and manual control indicators.
pub(crate) static CONTROL_MODES: [HudSprite; 2] = [
    HudSprite {
        stream: 20,
        position: [248, 170],
        size: [64, 56],
        uv: [0.0, 0.0],
        uv_size: [0.98, 0.88],
        depth: 0.222,
    },
    HudSprite {
        stream: 21,
        position: [248, 170],
        size: [64, 56],
        uv: [0.0, 0.0],
        uv_size: [0.98, 0.88],
        depth: 0.222,
    },
];

/// Class textures of the classes C, B, A and S: screen streams `0..=9`.
pub(crate) static CLASS_TEXTURES: [[&str; 10]; 4] = [
    [
        "au.tex", "av.tex", "aw.tex", "ax.tex", "ay.tex", "az.tex", "ba.tex", "bb.tex", "bc.tex",
        "bd.tex",
    ],
    [
        "ak.tex", "al.tex", "am.tex", "an.tex", "ao.tex", "ap.tex", "aq.tex", "ar.tex", "as.tex",
        "at.tex",
    ],
    [
        "aa.tex", "ab.tex", "ac.tex", "ad.tex", "ae.tex", "af.tex", "ag.tex", "ah.tex", "ai.tex",
        "aj.tex",
    ],
    [
        "be.tex", "bf.tex", "bg.tex", "bh.tex", "bi.tex", "bj.tex", "bk.tex", "bl.tex", "bm.tex",
        "bn.tex",
    ],
];

/// `class_z` textures: screen streams `10..=13`.
pub(crate) static CLASS_Z_TEXTURES: [&str; 4] = ["bo.tex", "bp.tex", "bq.tex", "br.tex"];

/// `kao` textures: portraits, bubbles, minimaps, control indicators and gauges.
pub(crate) static KAO_TEXTURES: [&str; 11] = [
    "bs.tex", "bt.tex", "bu.tex", "bv.tex", "bw.tex", "bx.tex", "by.tex", "bz.tex", "ca.tex",
    "cb.tex", "cc.tex",
];

/// Portrait row Y per HUD slot in HUD pixels; watched races add `0x8c`.
pub(crate) static PORTRAIT_ROWS: [u16; 6] = [18, 26, 34, 34, 34, 34];

/// Bubble texture U per runner as a fraction of the texture width.
pub(crate) static BUBBLE_U: [f32; 6] = [0.0, 0.1875, 0.375, 0.0, 0.1875, 0.375];

/// Bubble texture extent as fractions of the texture size.
pub(crate) static BUBBLE_UV_SIZE: [f32; 2] = [0.1875, 0.375];

/// Portrait texture U per face as a fraction of the texture width.
pub(crate) static PORTRAIT_U: [f32; 7] = [0.0, 0.25, 0.5, 0.75, 0.0, 0.25, 0.5];

/// Portrait texture extent as fractions of the texture size.
pub(crate) static PORTRAIT_UV_SIZE: [f32; 2] = [0.25, 0.5];

/// Face per runner animation `0..=4`, then per finish rank `0..=6` from index `5`.
pub(crate) static FACES: [u8; 12] = [1, 4, 5, 0, 0, 3, 5, 6, 0, 0, 0, 3];

/// Minimap dot color per runner: red, green and blue.
pub(crate) static DOT_COLORS: [[u8; 3]; 6] = [
    [0, 255, 0],
    [0, 255, 255],
    [255, 128, 128],
    [255, 0, 0],
    [0, 0, 255],
    [255, 255, 255],
];

/// Minimap dot color of the ridden chocobo per chocobo color: red, green and blue.
pub(crate) static PLAYER_DOT_COLORS: [[u8; 3]; 5] = [
    [255, 255, 0],
    [0, 255, 0],
    [0, 0, 255],
    [128, 128, 128],
    [255, 255, 60],
];

/// Result list row Y per finish rank `1..=6` in HUD pixels.
pub(crate) static RESULT_ROWS: [u16; 6] = [56, 89, 120, 149, 179, 209];

/// Minimap top-left corner in HUD pixels.
pub(crate) static MINIMAP_POSITION: [u16; 2] = [252, 24];

/// Stamina gauge top-left corner in HUD pixels.
pub(crate) static GAUGE_POSITION: [u16; 2] = [20, 120];
