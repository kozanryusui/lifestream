//! Holds the Spanish text of Lifestream features.

use super::{
    BattleText, CarryOverText, ConfigText, EquipText, LifestreamText, MateriaText, NameEntryText,
    OptionsText, PartySelectText, QuitText, SaveText, TitleText,
};

/// Spanish text of Lifestream features.
pub(crate) static LIFESTREAM_TEXT: LifestreamText = LifestreamText {
    title: TitleText {
        options: "Opciones",
        new_game_plus_suffix: "+",
    },
    quit: QuitText {
        return_to_desktop: "volver al escritorio?",
        main_screen: "Volver a la pantalla de título",
    },
    config: ConfigText {
        keyboard: "Teclado",
        gamepad: "Mando",
        binding_help: "Presione [OK] para configurar un control.",
        encounters: "[COMBATES]",
    },
    party_select: PartySelectText {
        party_of_one: "Haz un partido de uno.",
        party_of_one_or_more: "Haz un partido de uno o más.",
    },
    name_entry: NameEntryText {
        prompt: "Introduce un nombre.",
        kana_switch: "",
    },
    save: SaveText {
        unknown_location: "En algún lugar del mundo",
        invalid_slot: "Ranura no válida.",
    },
    carry_over: CarryOverText {
        title: "Conservar",
        equipment: "Equipo",
        accessories: "Accesorios",
        items: "Elementos",
        sources: "Fuentes",
        levels: "Niveles",
        limits: "Límites",
        start: "Empezar",
    },
    options: OptionsText {
        title: "Opciones",
        rows: [
            "Pantalla",
            "Proporción",
            "Resolución",
            "Suavizado",
            "Imágenes/s",
            "API de stream",
            "Idioma",
        ],
        help: [
            "Elige pantalla en ventana o completa.",
            "Elige la forma de la imagen.",
            "Elige el tamaño de la ventana.",
            "Elige el suavizado de bordes.",
            "Elige las imágenes por segundo.",
            "API local para streaming. OK copia su clave.",
            "Idioma del juego",
        ],
        windowed: "Ventana",
        borderless: "Sin bordes",
        monitor: "Monitor",
        off: "No",
        unlimited: "Sin límite",
        original: "Original",
        read_only: "Solo lectura",
        read_and_actions: "Lectura y acciones",
        language_names: ["English", "Français", "Deutsch", "Español", "Japonés"],
        language_unavailable: [
            "Este idioma no está instalado.",
            "Copia sus archivos a la carpeta de datos.",
        ],
    },
    battle: BattleText {
        inventory_full: "No hay espacio en el inventario. Cambia la selección.",
    },
    materia: MateriaText { command: "Comando" },
    equip: EquipText {
        growth_quadruple: "Cuádruple",
    },
};
