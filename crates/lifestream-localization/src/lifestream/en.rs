//! Holds the English text of Lifestream features.

use super::{
    BattleText, CarryOverText, ConfigText, EquipText, LifestreamText, MateriaText, NameEntryText,
    OptionsText, PartySelectText, QuitText, SaveText, TitleText,
};

/// English text of Lifestream features.
pub(crate) static LIFESTREAM_TEXT: LifestreamText = LifestreamText {
    title: TitleText {
        options: "Options",
        new_game_plus_suffix: "+",
    },
    quit: QuitText {
        return_to_desktop: "and return to desktop?",
        main_screen: "Quit to Main Screen",
    },
    config: ConfigText {
        keyboard: "Keyboard",
        gamepad: "Gamepad",
        binding_help: "Press [OK] to configure a key.",
        encounters: "[BATTLES]",
    },
    party_select: PartySelectText {
        party_of_one: "Please make a party of one.",
        party_of_one_or_more: "Please make a party of one or more.",
    },
    name_entry: NameEntryText {
        prompt: "Please enter a name.",
        kana_switch: "",
    },
    save: SaveText {
        unknown_location: "Somewhere in the world",
        invalid_slot: "Invalid slot selection.",
    },
    carry_over: CarryOverText {
        title: "Carry over",
        equipment: "Equipment",
        accessories: "Accessories",
        items: "Items",
        sources: "Sources",
        levels: "Levels",
        limits: "Limits",
        start: "Start",
    },
    options: OptionsText {
        title: "Options",
        rows: [
            "Display",
            "Aspect ratio",
            "Resolution",
            "Anti-aliasing",
            "Frame rate",
            "Stream API",
            "Language",
        ],
        help: [
            "Selects windowed or fullscreen display.",
            "Selects the shape of the picture.",
            "Selects the window size.",
            "Selects the edge smoothing.",
            "Selects the frames per second.",
            "API for stream tools. OK copies its token.",
            "Game language",
        ],
        windowed: "Windowed",
        borderless: "Borderless",
        monitor: "Monitor",
        off: "Off",
        unlimited: "Unlimited",
        original: "Original",
        read_only: "Read only",
        read_and_actions: "Read and actions",
        language_names: ["English", "Français", "Deutsch", "Español", "Japanese"],
        language_unavailable: [
            "This language is not installed.",
            "Copy its files into the game data folder.",
        ],
    },
    battle: BattleText {
        inventory_full: "Not enough inventory space. Change selection.",
    },
    materia: MateriaText { command: "Command" },
    equip: EquipText {
        growth_quadruple: "Quadruple",
    },
};
