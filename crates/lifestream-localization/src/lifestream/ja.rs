//! Holds the Japanese text of Lifestream features.

use super::{
    BattleText, CarryOverText, ConfigText, EquipText, LifestreamText, MateriaText, NameEntryText,
    OptionsText, PartySelectText, QuitText, SaveText, TitleText,
};

/// Japanese text of Lifestream features.
///
/// Every character must exist on the Japanese font sheets.
pub(crate) static LIFESTREAM_TEXT: LifestreamText = LifestreamText {
    title: TitleText {
        options: "オプション",
        new_game_plus_suffix: "+",
    },
    quit: QuitText {
        return_to_desktop: "デスクトップに戻りますか？",
        main_screen: "タイトル画面に戻る",
    },
    config: ConfigText {
        keyboard: "キーボード",
        gamepad: "ゲームパッド",
        binding_help: "【けってい】でキーを設定します。",
        encounters: "【エンカウント】",
    },
    party_select: PartySelectText {
        party_of_one: "パーティを1人にしてください。",
        party_of_one_or_more: "パーティを1人以上にしてください。",
    },
    name_entry: NameEntryText {
        prompt: "名前を入力してください。",
        kana_switch: "かな／カナ",
    },
    save: SaveText {
        unknown_location: "世界のどこか",
        invalid_slot: "このスロットは選べません。",
    },
    carry_over: CarryOverText {
        title: "引き継ぎ",
        equipment: "装備",
        accessories: "アクセサリ",
        items: "アイテム",
        sources: "ソース",
        levels: "レベル",
        limits: "リミット",
        start: "スタート",
    },
    options: OptionsText {
        title: "オプション",
        rows: [
            "画面表示",
            "画面比率",
            "解像度",
            "アンチエイリアス",
            "フレームレート",
            "ストリームAPI",
            "言語",
        ],
        help: [
            "ウィンドウ表示か全画面表示を選びます。",
            "画面の形を選びます。",
            "ウィンドウの大きさを選びます。",
            "ふちのなめらかさを選びます。",
            "画面のフレームレートを選びます。",
            "OKでAPIのトークンをコピーします。",
            "ゲームの言語",
        ],
        windowed: "ウィンドウ",
        borderless: "ボーダーレス",
        monitor: "モニター",
        off: "オフ",
        unlimited: "せいげんなし",
        original: "オリジナル",
        read_only: "よみとりのみ",
        read_and_actions: "よみとりとアクション",
        language_names: ["英語", "フランス語", "ドイツ語", "スペイン語", "日本語"],
        language_unavailable: [
            "この言語はインストールされていません。",
            "データフォルダにファイルをコピーしてください。",
        ],
    },
    battle: BattleText {
        inventory_full: "もちものがいっぱいです。選びなおしてください。",
    },
    materia: MateriaText {
        command: "コマンド",
    },
    equip: EquipText {
        growth_quadruple: "4ばい",
    },
};
