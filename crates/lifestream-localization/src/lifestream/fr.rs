//! Holds the French text of Lifestream features.

use super::{
    BattleText, CarryOverText, ConfigText, EquipText, LifestreamText, MateriaText, NameEntryText,
    OptionsText, PartySelectText, QuitText, SaveText, TitleText,
};

/// French text of Lifestream features.
pub(crate) static LIFESTREAM_TEXT: LifestreamText = LifestreamText {
    title: TitleText {
        options: "Options",
        new_game_plus_suffix: "+",
    },
    quit: QuitText {
        return_to_desktop: "retourner au bureau ?",
        main_screen: "Retour à l'écran titre",
    },
    config: ConfigText {
        keyboard: "Clavier",
        gamepad: "Manette",
        binding_help: "Appuyer sur [OK] pour configurer les touches.",
        encounters: "[COMBATS]",
    },
    party_select: PartySelectText {
        party_of_one: "Forme un groupe d'un membre.",
        party_of_one_or_more: "Forme un groupe d'au moins un membre.",
    },
    name_entry: NameEntryText {
        prompt: "Entre un nom.",
        kana_switch: "",
    },
    save: SaveText {
        unknown_location: "Quelque part dans le monde",
        invalid_slot: "Emplacement non valide.",
    },
    carry_over: CarryOverText {
        title: "Reprendre",
        equipment: "Equipement",
        accessories: "Accessoires",
        items: "Eléments",
        sources: "Sources",
        levels: "Niveaux",
        limits: "Limites",
        start: "Commencer",
    },
    options: OptionsText {
        title: "Options",
        rows: [
            "Affichage",
            "Format d'image",
            "Résolution",
            "Anticrénelage",
            "Images/seconde",
            "API de stream",
            "Langue",
        ],
        help: [
            "Choisit l'affichage fenêtré ou plein écran.",
            "Choisit le format de l'image.",
            "Choisit la taille de la fenêtre.",
            "Choisit le lissage des contours.",
            "Choisit le nombre d'images par seconde.",
            "API locale pour le stream. OK copie la clé.",
            "Langue du jeu",
        ],
        windowed: "Fenêtré",
        borderless: "Sans bordure",
        monitor: "Ecran",
        off: "Non",
        unlimited: "Illimité",
        original: "Original",
        read_only: "Lecture seule",
        read_and_actions: "Lecture et actions",
        language_names: ["English", "Français", "Deutsch", "Español", "Japonais"],
        language_unavailable: [
            "Cette langue n'est pas installée.",
            "Copie ses fichiers dans le dossier de données.",
        ],
    },
    battle: BattleText {
        inventory_full: "Inventaire plein. Modifie la sélection.",
    },
    materia: MateriaText {
        command: "Commande",
    },
    equip: EquipText {
        growth_quadruple: "Quadruple",
    },
};
