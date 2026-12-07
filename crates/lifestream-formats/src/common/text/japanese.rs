//! Maps the glyphs of the Japanese font sheets to Unicode characters.
//!
//! Japanese text selects a cell of six 16 by 16 sheets, `jafont_1.tex` to
//! `jafont_6.tex`: [`Character::Text`] selects a cell of the first sheet and
//! [`Character::ExtendedChar`] with a prefix from `0xFA` to `0xFE` selects a cell
//! of the sheets after it. The table holds the characters that the sheets show,
//! transcribed from their images. A wrong entry changes tools and Lifestream's
//! own strings. It does not change how game text draws, because game text selects
//! cells by byte.
//!
//! `　` marks a cell without a character.
//!
//! [`Character::Text`]: super::Character::Text
//! [`Character::ExtendedChar`]: super::Character::ExtendedChar

use std::collections::HashMap;
use std::sync::LazyLock;

/// Cell that marks the absence of a character.
const EMPTY: char = '　';

/// Prefix byte of the second sheet; the prefixes of later sheets follow it.
const FIRST_PREFIX: u8 = 0xFA;

/// Prefix byte of the last sheet, which also starts control codes.
const LAST_PREFIX: u8 = 0xFE;

/// First byte after [`LAST_PREFIX`] that starts a control code instead of a glyph.
pub const FIRST_FE_CONTROL: u8 = 0xD2;

/// Space glyph of the first sheet.
const SPACE: JapaneseGlyph = JapaneseGlyph {
    page: 0,
    cell: 0x3F,
};

/// Characters of each sheet in cell order, 16 cells per row.
const SHEETS: [&str; 6] = [
    concat!(
        "バばビびブぶベべボぼガがギぎグぐ",
        "ゲげゴごザざジじズずゼぜゾぞダだ",
        "ヂぢヅづデでドどヴパぱピぴプぷペ",
        "ぺポぽ0123456789、。　",
        "ハはヒひフふヘへホほカかキきクく",
        "ケけコこサさシしスすセせソそタた",
        "チちツつテてトとウうアあイいエえ",
        "オおナなニにヌぬネねノのマまミみ",
        "ムむメめモもラらリりルるレれロろ",
        "ヤやユゆヨよワわンんヲをッっャゃ",
        "ュゅョょァぁィぃゥぅェぇォぉ！？",
        "『』．＋ABCDEFGHIJKL",
        "MNOPQRSTUVWXYZ・＊",
        "ー～…％／：＆【】　→αβ「」（",
        "）－＝　　　Ⅻ　　　　　　　　　",
    ),
    concat!(
        "必殺技地獄火炎裁雷大怒斬鉄剣槍海",
        "衝聖審判転生改暗黒釜天崩壊零式自",
        "爆使放射臭息死宣告凶破晄撃画龍晴",
        "点睛超究武神覇癒風邪気封印吹烙星",
        "守護命鼓動福音掌打水面蹴乱闘合体",
        "疾迅明鏡止抜山蓋世血祭鎧袖一触者",
        "滅森羅万象装備器攻魔法召喚獣呼出",
        "持相手物確率弱投付与変化片方行決",
        "定分直前真似覚列後位置防御発回連",
        "続敵全即効果尾毒消金針乙女興奮剤",
        "鎮静能薬英雄榴弾右腕砂時計糸戦惑",
        "草牙南極冷結晶電鳥角有害質爪光月",
        "反巨目砲重力球空双野菜実兵単毛茶",
        "色髪　　　　　　　　　　　　　　",
        "[];’`¥,/^@_↑←↓漢　",
        "✕〇☐△",
    ),
    concat!(
        "安香花会員蜂蜜館下着入先不子供屋",
        "商品景交換階模型部離場所仲間無制",
        "限殿様秘氷河図何材料雪上進事古代",
        "種鍵娘紙町住奥眠楽最初村雨釘陸吉",
        "揮叢雲軍異常通威父蛇矛青偃刀戟十",
        "字裏車円輪卍折鶴倶戴螺貝突銀玉正",
        "宗具甲烈属性吸収半減土高級状態縁",
        "闇睡石徐々的指混呪開始歩復盗小治",
        "理同速遅逃去視複味沈黙還倍数瀕取",
        "返人今差誰当拡散飛以外暴避振身中",
        "旋津波育機械擲炉新両本君洞内作警",
        "特殊板強穴隊族亡霊鎖足刃頭怪奇虫",
        "跳侍左首潜長親衛塔宝条像忍謎般見",
        "報充填完了銃元経験値終獲得名悲蛙",
        "操成費背切替割由閉記憶選番街底忘",
        "都過艇路運搬船墓心港末宿西道艦家",
    ),
    concat!(
        "由閉記憶選番街底忘都過艇路運搬船",
        "墓心港末宿西道艦家乗竜巻迷宮絶壁",
        "支社久件想秒予多落受組余系標起迫",
        "日勝形引現解除磁互口廃棄汚染液活",
        "令副隠主斉登温泉百段熱走急降奪響",
        "嵐移危戻遠吠軟骨言葉震叫噴舞狩粉",
        "失敗眼激盤逆鱗踏喰盾叩食凍退木吐",
        "線魅押潰曲翼教皇太陽界案挑援赤往",
        "殴意東北参知聞来仕別集信用思毎悪",
        "枯考然張好伍早各独配腐話帰永救感",
        "故売浮市加流約宇礼束母男年待宙立",
        "残俺少精士私険関倒休我許郷助要問",
        "係旧固荒稼良議導夢追説声任柱満未",
        "顔旅　　　　　　　　　　　　　　",
        "abcdefghijklmnop",
        "qrstuvwxyz",
    ),
    concat!(
        "友伝夜探対調民読占頼若学識業歳争",
        "苦織困答準恐認客務居他再幸役縮情",
        "豊夫近窟責建求迎貸期工算湿難保帯",
        "届凝笑向可遊襲申次国素題普密望官",
        "泣創術演輝買途浴老幼利門格原管牧",
        "炭彼房驚禁注整衆語証深層査渡号科",
        "欲店括坑酬緊研権書暇兄派造広川賛",
        "駅絡在党岸服捜姉敷胸刑谷痛岩至勢",
        "畑姿統略抹展示修酸製歓接障災室索",
        "扉傷録優基讐勇司境璧医怖狙協犯資",
        "設雇根億脱富躍純写病依到練順園総",
        "念維検朽圧補公働因朝浪祝恋郎勉春",
        "功耳恵緑美辺昇悩泊低酒影競二矢瞬",
        "希志",
    ),
    concat!(
        "孫継団給抗違提断島栄油就僕存企比",
        "浸非応細承編排努締談趣埋営文夏個",
        "益損額区寒簡遣例肉博幻量昔臓負討",
        "悔膨飲妄越憎増枚皆愚療庫涙照冗壇",
        "坂訳抱薄義騒奴丈捕被概招劣較析繁",
        "殖耐諭貴称千歴史募容噂壱胞鳴表雑",
        "職妹氏踊停罪甘健焼払侵頃愛便田舎",
        "孤晩清際領評課勤謝才偉誤価欠寄忙",
        "従五送周頑労植施販台度嫌諸習緒誘",
        "仮借輩席戒弟珍酔試騎霜鉱裕票券専",
        "祖惰偶怠罰熟牲燃犠快劇拠厄抵適程",
        "繰腹橋白処匹杯暑坊週秀看軽幕和平",
        "王姫庭観航横帳丘亭財律布規謀積刻",
        "陥類",
    ),
];

/// Number of sheets.
pub const JAPANESE_PAGES: usize = SHEETS.len();

/// Cell of a Japanese font sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JapaneseGlyph {
    /// Zero-based sheet: `0` is `jafont_1.tex`.
    pub page: u8,
    /// Cell in reading order; the column is `cell % 16` and the row `cell / 16`.
    pub cell: u8,
}

impl JapaneseGlyph {
    /// Returns the sheet of an [`ExtendedChar`](super::Character::ExtendedChar) prefix, with its cell.
    pub fn extended(prefix: u8, cell: u8) -> Option<Self> {
        (FIRST_PREFIX..=LAST_PREFIX)
            .contains(&prefix)
            .then(|| Self {
                page: prefix - FIRST_PREFIX + 1,
                cell,
            })
    }

    /// Appends the raw text bytes of the glyph to `out`.
    pub fn write_raw_bytes(&self, out: &mut Vec<u8>) {
        if self.page > 0 {
            out.push(FIRST_PREFIX + self.page - 1);
        }
        out.push(self.cell);
    }
}

/// Holds the first glyph of every character.
///
/// The second and fourth sheets repeat some kanji, so a character can have two glyphs.
static GLYPHS: LazyLock<HashMap<char, JapaneseGlyph>> = LazyLock::new(|| {
    let mut glyphs = HashMap::new();
    for (page, sheet) in SHEETS.iter().enumerate() {
        for (cell, character) in sheet.chars().enumerate() {
            if character != EMPTY {
                glyphs.entry(character).or_insert(JapaneseGlyph {
                    page: page as u8,
                    cell: cell as u8,
                });
            }
        }
    }
    glyphs
});

/// Returns the katakana cell of a hiragana cell of the first sheet, or the same cell for others.
///
/// The first sheet places each katakana directly before its hiragana.
pub fn katakana_cell(cell: u8) -> u8 {
    let glyph = JapaneseGlyph { page: 0, cell };
    match japanese_character(&glyph) {
        Some('\u{3041}'..='\u{3096}') => cell.saturating_sub(1),
        _ => cell,
    }
}

/// Returns the character that a cell shows, or `None` for a cell without one.
pub fn japanese_character(glyph: &JapaneseGlyph) -> Option<char> {
    SHEETS
        .get(usize::from(glyph.page))?
        .chars()
        .nth(usize::from(glyph.cell))
        .filter(|character| *character != EMPTY)
}

/// Returns the glyph of a character, or `None` when no sheet shows it.
///
/// ASCII space and punctuation select the full-width glyphs of the sheets.
pub fn japanese_glyph(character: char) -> Option<JapaneseGlyph> {
    let full_width = match character {
        ' ' | '　' => return Some(SPACE),
        '!' => '！',
        '?' => '？',
        '.' => '．',
        '+' => '＋',
        '*' => '＊',
        '%' => '％',
        ':' => '：',
        '&' => '＆',
        '(' => '（',
        ')' => '）',
        '-' => '－',
        '=' => '＝',
        '~' => '～',
        other => other,
    };
    GLYPHS.get(&full_width).cloned()
}

/// Reports whether encoded names and places hold Japanese text.
///
/// A prefix byte of a later sheet decides at once, because the other languages
/// do not use these bytes. Other text decides by count: kana cells occupy
/// `0x5B..=0xAF`, and the lowercase Latin letters and space of the other
/// languages occupy `0x41..=0x5A` and `0x00`. On the location names of all five
/// languages combined with default names this rule has no errors. Text with
/// few characters can decide wrongly, such as a name of Latin capitals.
pub fn looks_japanese<'a>(texts: impl IntoIterator<Item = &'a [u8]>) -> bool {
    let (mut kana, mut latin) = (0, 0);
    for text in texts {
        let mut bytes = text
            .iter()
            .copied()
            .take_while(|byte| *byte != 0xFF)
            .peekable();
        while let Some(byte) = bytes.next() {
            match byte {
                FIRST_PREFIX..=0xFD => return true,
                LAST_PREFIX if bytes.peek().is_some_and(|next| *next < FIRST_FE_CONTROL) => {
                    return true
                }
                0x5B..=0xAF => kana += 1,
                0x00 | 0x41..=0x5A => latin += 1,
                _ => {}
            }
        }
    }
    kana > latin
}
