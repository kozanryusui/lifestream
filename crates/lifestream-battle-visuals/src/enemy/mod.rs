//! Groups the enemy attack definitions.

mod atmic;
mod awa2;
mod ayasii;
mod b2;
mod bakyu;
mod beam;
mod card;
mod chikasui;
mod cold1;
mod daionpa;
mod daisenp;
mod deadsef;
mod dengeki;
mod dokufuki;
mod energy;
mod fade;
pub(crate) mod frames;
mod frog;
mod geki1;
mod geki2;
mod hado;
mod hadoho;
mod hakai;
mod hakugek1;
mod hakugek2;
mod hari;
mod harrier;
mod heatbu;
mod hikari;
mod hikari2;
mod hitmark;
mod ho_den;
mod host_quads;
mod hubuki;
mod ito;
mod jammer2;
mod jibaku1;
mod jibaku2;
mod jibasiri;
mod kaen;
mod kaen2;
mod kaenn;
mod kahun;
mod kakusan;
mod kama;
mod kama2;
mod kemu1;
mod kiengiri;
mod kinzan;
mod kona;
mod konoha;
mod korosi;
mod koudan1;
mod koudan2;
mod kueisa;
mod kyuu;
mod lasboss1;
mod magend;
mod magma2;
mod mgbeam;
mod misairu;
mod mizu;
mod mizufuki;
mod nadare;
mod naparm;
mod netu;
mod nonosi;
mod nozan;
mod null_start;
mod oil;
mod onpa;
mod osen;
mod pink;
mod raku;
mod re_do;
mod reito;
mod renbaku;
mod renmisa;
mod reza1;
mod reza2;
mod roket;
mod s_bless;
mod s_nova;
mod sander;
mod sarchi;
mod sazan;
mod sekika;
mod shield;
mod shower;
mod smog;
mod spiral;
mod sumi;
mod suna;
mod tan;
mod tane;
mod tele;
mod timedmg;
mod toboe2;
mod toseki;
mod triangle;
mod tunami;
mod turara;
mod tyokyu;
mod utagoe;
mod uzumaki;
mod weapon;
mod wlaser;
mod yami;
mod yuwaku;
mod zenbaku;

use lifestream_battle::authoring::schema::EffectScript;

/// Resolves an enemy attack selector to its script.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x00 => &koudan1::KOUDAN1,
        0x01 => &kaen::KAEN,
        0x02 => &ito::ITO,
        0x03 => &tan::TAN,
        0x04 => &reza1::REZA1,
        0x05 => &reza2::REZA2,
        0x06 => &mizu::MIZU,
        0x07 => &tane::TANE,
        0x08 => &cold1::COLD1,
        0x09 => &dokufuki::DOKUFUKI,
        0x0a => &nonosi::NONOSI,
        0x0b => &onpa::ONPA,
        0x0c => &suna::SUNA,
        0x0d => &sander::SANDER,
        0x0e => &kiengiri::KIENGIRI,
        0x0f => &oil::OIL,
        0x10 => &hikari::HIKARI,
        0x11 => &sarchi::SARCHI,
        0x12 => &netu::NETU,
        0x13 => &misairu::MISAIRU,
        0x14 => &osen::OSEN,
        0x15 => &sumi::SUMI,
        0x16 => &mgbeam::MGBEAM,
        0x17 => &kyuu::KYUU,
        0x18 => &geki1::GEKI1,
        0x19 => &geki2::GEKI2,
        0x1a => &tunami::TUNAMI,
        0x1b => &bakyu::BAKYU,
        0x1c => &jibaku1::JIBAKU1,
        0x1d => &sazan::SAZAN,
        0x1f => &hari::HARI,
        0x20 => &kueisa::KUEISA,
        0x21 => &nadare::NADARE,
        0x22 => &kama::KAMA,
        0x23 => &konoha::KONOHA,
        0x24 => &raku::RAKU,
        0x25 => &yuwaku::YUWAKU,
        0x26 => &b2::B_2,
        0x27 => &triangle::TRIANGLE,
        0x28 => &atmic::ATMIC,
        0x2a => &hado::HADO,
        0x2b => &ho_den::HO_DEN,
        0x2c => &harrier::HARRIER,
        0x2e => &card::SPADE1,
        0x2f => &card::HEART1,
        0x30 => &card::CLUB1,
        0x31 => &card::DIA1,
        0x32 => &card::JOKER1,
        0x33 => &card::SPADE2,
        0x34 => &card::HEART2,
        0x35 => &card::CLUB2,
        0x36 => &card::DIA2,
        0x37 => &card::JOKER2,
        0x38 => &kama2::KAMA2,
        0x39 => &koudan2::KOUDAN2,
        0x3a => &kaen2::KAEN2,
        0x3b => &hubuki::HUBUKI,
        0x3c => &dokufuki::DOKUEKI,
        0x3d => &toboe2::TOBOE2,
        0x3e => &kahun::KAHUN,
        0x3f => &roket::ROKET,
        0x40 => &kemu1::KEMU1,
        0x41 => &kyuu::KYUU2,
        0x42 => &jibasiri::JIBASIRI,
        0x43 => &jibaku2::JIBAKU2,
        0x44 => &nozan::NOZAN,
        0x45 => &hadoho::HADOHO,
        0x46 => &kaenn::ROLLING_FIRE,
        0x47 => &kaenn::TWIN_BURNER,
        0x48 => &tunami::GESUI1,
        0x49 => &tunami::GESUI1_REVERSED,
        0x4a => &mizufuki::MIZUFUKI,
        0x4b => &sarchi::SCORP,
        0x4c => &tele::TELE,
        0x4d => &ayasii::AYASII,
        0x4e => &turara::TURARA,
        0x4f => &awa2::AWA2,
        0x50 => &shower::SHOWER,
        0x51 => &chikasui::CHIKASUI,
        0x52 => &chikasui::ONSEN,
        0x53 => &chikasui::MAGMA,
        0x54 => &kinzan::KINZAN,
        0x55 => &daisenp::DAISENP_GALE,
        0x56 => &daisenp::DAISENP,
        0x57 => &sekika::SEKIKA,
        0x58 => &hakugek1::HAKUGEK1,
        0x59 => &hakugek2::HAKUGEK2,
        0x5a => &hakai::HAKAI,
        0x5b => &wlaser::WLASER,
        0x5c => &spiral::SPIRAL,
        0x5d => &zenbaku::ZENBAKU,
        0x5e => &host_quads::HOST_SPARKLE,
        0x5f => &reito::REITO,
        0x60 => &kaenn::BLUE_FLAME,
        0x61 => &kaenn::DOUBLE_BREATH,
        0x62 => &netu::REIKI,
        0x63 => &hikari::HIKARI3,
        0x64 => &hikari2::HIKARI2,
        0x65 => &energy::ENERGY,
        0x66 => &heatbu::HEATBU,
        0x67 => &uzumaki::UZUMAKI,
        0x68 => &yami::YAMI,
        0x69 => &renmisa::RENMISA,
        0x6a => &s_bless::S_BLESS,
        0x6b => &naparm::NAPARM,
        0x6c => &kaen::GAS,
        0x6d => &re_do::SYAKU,
        0x6e => &re_do::RE_DO,
        0x6f => &kona::KONA,
        0x70 => &pink::PINK,
        0x71 => &jammer2::JAMMER,
        0x72 => &host_quads::HOST_RAIN,
        0x73 => &dengeki::DENGEKI,
        0x74 => &utagoe::UTAGOE,
        0x75 => &s_bless::SAIKYO,
        0x76 => &magma2::MAGMA2,
        0x77 => &timedmg::TIMEDMG,
        0x78 => &korosi::KOROSI,
        0x79 => &renbaku::RENBAKU,
        0x7a => &dokufuki::DOKUFUKI2,
        0x7b => &kahun::KAHUN_9,
        0x7c => &smog::SMOG,
        0x7d => &hitmark::HITMARK,
        0x7e => &frog::FROG,
        0x7f => &shield::SHIELD,
        0x80 => &shield::W_SHIELD,
        0x81 => &shield::PUNCH,
        0x82 => &shield::W_PUNCH,
        0x83 => &kaenn::LEFT_BREATH,
        0x84 => &daionpa::DAIONPA,
        0x89 => &jammer2::JAMMER2,
        0x8b => &kaenn::FIRE_FANG,
        0x8c => &kakusan::KAKUSAN,
        0x8d => &tyokyu::TYOKYU,
        0x8e => &lasboss1::LASBOSS1,
        0x8f => &s_nova::SUPERNOVA,
        0x91 => &magend::MAGEND,
        0x92 => &toseki::TOSEKI,
        0x93 => &deadsef::DEADSEF,
        0x95 => &weapon::WEAPON2,
        0x96 => &weapon::WEAPON1,
        0x97 => &weapon::WEAPON1_SINK,
        0x98 => &weapon::WEAPON3,
        0x99 => &beam::BEAM1,
        0x9a => &weapon::WEAPON4,
        0x9b => &weapon::DIA_U,
        0x9c => &beam::BEAM2,
        0x9d => &null_start::NULL_START,
        _ => return None,
    })
}
