//! Holds the German text of Lifestream features.

use super::{
    BattleText, CarryOverText, ConfigText, EquipText, LifestreamText, MateriaText, NameEntryText,
    OptionsText, PartySelectText, QuitText, SaveText, TitleText,
};

/// German text of Lifestream features.
pub(crate) static LIFESTREAM_TEXT: LifestreamText = LifestreamText {
    title: TitleText {
        options: "Optionen",
        new_game_plus_suffix: "+",
    },
    quit: QuitText {
        return_to_desktop: "zum Desktop zurückkehren?",
        main_screen: "Zum Titelbildschirm",
    },
    config: ConfigText {
        keyboard: "Tastatur",
        gamepad: "Gamepad",
        binding_help: "[O.K.]: Taste neu belegen.",
        encounters: "[KÄMPFE]",
    },
    party_select: PartySelectText {
        party_of_one: "Gruppe aus einer Person bilden",
        party_of_one_or_more: "Gruppe aus mindestens einer Person bilden",
    },
    name_entry: NameEntryText {
        prompt: "Bitte Namen eingeben.",
        kana_switch: "",
    },
    save: SaveText {
        unknown_location: "Irgendwo auf der Welt",
        invalid_slot: "Ungültiger Speicherblock.",
    },
    carry_over: CarryOverText {
        title: "Übernehmen",
        equipment: "Ausrüstung",
        accessories: "Accessoires",
        items: "Objekte",
        sources: "Quellen",
        levels: "Level",
        limits: "Limits",
        start: "Start",
    },
    options: OptionsText {
        title: "Optionen",
        rows: [
            "Anzeige",
            "Seitenverhältnis",
            "Auflösung",
            "Kantenglättung",
            "Bildrate",
            "Stream-API",
            "Sprache",
        ],
        help: [
            "Wählt Fenster- oder Vollbilddarstellung.",
            "Wählt das Bildformat.",
            "Wählt die Fenstergröße.",
            "Wählt die Kantenglättung.",
            "Wählt die Bilder pro Sekunde.",
            "API für Stream-Tools. OK kopiert das Token.",
            "Spielsprache",
        ],
        windowed: "Fenster",
        borderless: "Randlos",
        monitor: "Monitor",
        off: "Aus",
        unlimited: "Unbegrenzt",
        original: "Original",
        read_only: "Nur lesen",
        read_and_actions: "Lesen und Aktionen",
        language_names: ["English", "Français", "Deutsch", "Español", "Japanisch"],
        language_unavailable: [
            "Diese Sprache ist nicht installiert.",
            "Kopiere ihre Dateien in den Spieldatenordner.",
        ],
    },
    battle: BattleText {
        inventory_full: "Nicht genug Platz im Inventar. Auswahl ändern.",
    },
    materia: MateriaText { command: "Befehl" },
    equip: EquipText {
        growth_quadruple: "Vierfach",
    },
};
