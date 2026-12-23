//! Shows the randomizer options window and starts the generated game.
//!
//! Confirming the `RANDOMIZER` variant of the `NEW GAME` row opens an option
//! list with a page per [`OptionPage`] of the definition and a seed page:
//!
//! | Seed page row | Use |
//! | --- | --- |
//! | Seed | Empty for a random seed; a number is the seed, other texts hash to one |
//! | Preset, Load, Delete | Load or delete a preset of `<config dir>/randomizer/presets` |
//! | Preset name, Save | Save the options as a preset; a preset of the same name is replaced |
//! | Copy share code, Paste share code | Copy the seed and the options as a share code to the clipboard, or set them from one |
//! | Start | Generate the placement, write the spoiler log and start the game |
//!
//! Errors, such as options that no placement can satisfy, replace the help
//! text of the row. The spoiler log goes to
//! `<data dir>/randomizer/spoilers/<seed>.txt`.

use crate::start::{start_game, RandomizerStartOverride, RANDOMIZER_VARIANT};
use crate::RandomizerDefinition;

use anyhow::{anyhow, bail, Context, Result};
use bevy::prelude::{MessageReader, MessageWriter, Res, ResMut, Resource};
use bevy_clipboard::Clipboard;
use lifestream_app::user_dirs;
use lifestream_menu::option_list::{
    OpenOptionList, OptionList, OptionListCancel, OptionListEvent, OptionListEventKind,
    OptionListLayout, OptionListPage, OptionListRow, OptionListValue, TextCharset,
};
use lifestream_menu::title::{MainScreenSelection, MainScreenSelectionMessage, StartNewGame};
use lifestream_randomizer_logic::definition::{Definition, Effect, OptionKind, OptionPage};
use lifestream_randomizer_logic::generate::generate;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::preset::{valid_preset_name, OptionPreset, MAX_PRESET_NAME};
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::rule::{OptionValue, State};
use lifestream_randomizer_logic::save::SaveState;
use lifestream_randomizer_logic::share::{decode_share, encode_share};
use log::{error, info};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Owner id of the randomizer options window.
const OPTIONS_OWNER: u16 = 1;
/// Longest seed text in characters.
const MAX_SEED_TEXT: usize = 20;
/// Value of the preset row when no preset exists.
const NO_PRESET: &str = "-";

/// Holds the seed text that the seed row starts with.
///
/// Development tools insert it, so that scene tests generate the same
/// placement on every run.
#[derive(Resource, Debug, Clone)]
pub struct RandomizerSeedText(pub String);

/// Holds option values that the options window starts with, over the defaults.
///
/// Development tools insert it, so that scene tests start games with set
/// options without moving through the window.
#[derive(Resource, Debug, Clone)]
pub struct RandomizerOptionOverrides(pub OptionPreset);

/// Returns the preset folder.
fn preset_dir() -> Result<PathBuf> {
    Ok(user_dirs::config_dir()
        .context("no configuration folder")?
        .join("randomizer")
        .join("presets"))
}

/// Returns the names of the preset files in name order.
fn preset_names() -> Vec<String> {
    let Ok(dir) = preset_dir() else {
        return Vec::new();
    };
    // A missing folder means that no preset exists yet.
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "toml").then_some(())?;
            Some(path.file_stem()?.to_str()?.to_string())
        })
        .filter(|name| valid_preset_name(name))
        .collect();
    names.sort();
    names
}

/// Returns the choice value of the preset row.
fn preset_choice(selected: Option<&str>) -> OptionListValue {
    let mut values = preset_names();
    if values.is_empty() {
        values.push(NO_PRESET.to_string());
    }
    let selected = selected
        .and_then(|name| values.iter().position(|value| value == name))
        .unwrap_or(0);
    OptionListValue::Choice { values, selected }
}

/// Returns the row of a definition option with its value.
fn option_row(
    key: &str,
    name: &str,
    help: &str,
    kind: &OptionKind,
    value: &OptionValue,
) -> OptionListRow {
    let value = match (kind, value) {
        (OptionKind::Toggle { .. }, OptionValue::Integer(on)) => OptionListValue::Choice {
            values: vec!["Off".to_string(), "On".to_string()],
            selected: usize::from(*on == 1),
        },
        (OptionKind::Choice { values, labels, .. }, OptionValue::Text(text)) => {
            OptionListValue::Choice {
                // The window shows the labels, else the values with a capital first letter.
                values: values
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        labels
                            .get(index)
                            .cloned()
                            .unwrap_or_else(|| capitalized(value))
                    })
                    .collect(),
                selected: values.iter().position(|value| value == text).unwrap_or(0),
            }
        }
        (
            OptionKind::Range {
                min,
                max,
                step,
                min_label,
                ..
            },
            OptionValue::Integer(value),
        ) => OptionListValue::Range {
            min: *min,
            max: *max,
            step: (*step).max(1),
            value: (*value).clamp(*min, *max),
            min_label: min_label.clone(),
        },
        // Validation rejects a default of another kind; the row shows no value.
        _ => OptionListValue::Action,
    };
    OptionListRow {
        key: key.to_string(),
        label: name.to_string(),
        help: help.to_string(),
        hidden: false,
        indent: 0,
        value,
    }
}

/// Sets the visibility, indent and help of the option rows from the current values.
///
/// Options whose `visible` rule fails are hidden, and a choice with
/// per-value help shows the help of its selected value. Runs when the window
/// opens and after every change.
fn refresh_option_rows(definition: &Definition, list: &mut OptionList) {
    let Ok(logic) = Logic::new(definition) else {
        return;
    };
    let chosen = chosen_options(definition, list);
    let mut options = logic.default_options();
    options.extend(chosen.iter().map(|(key, value)| {
        let key = definition
            .options
            .iter()
            .find(|option| option.key == *key)
            .map_or("", |option| option.key.as_str());
        (key, value.clone())
    }));
    let state = State {
        options,
        ..State::default()
    };
    for (option, rule) in definition.options.iter().zip(&logic.option_visibility) {
        let Some(row) = list
            .pages
            .iter_mut()
            .flat_map(|page| &mut page.rows)
            .find(|row| row.key == option.key)
        else {
            continue;
        };
        row.hidden = !rule.holds(&state);
        row.indent = option.indent;
        if let OptionListValue::Choice { selected, .. } = &row.value {
            if let Some(help) = option.value_help.get(*selected) {
                row.help.clone_from(help);
            }
        }
    }
}

/// Returns the text with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Returns the options window with the default option values.
fn options_list(definition: &Definition, seed: &str) -> Result<OptionList> {
    let logic = Logic::new(definition)?;
    let defaults = logic.default_options();
    let mut pages: Vec<OptionListPage> = [
        (OptionPage::Start, "Start"),
        (OptionPage::Goals, "Goals"),
        (OptionPage::Locations, "Locations"),
        (OptionPage::Balance, "Balance"),
        (OptionPage::Party, "Party"),
        (OptionPage::Extras, "Extras"),
    ]
    .into_iter()
    .map(|(page, name)| OptionListPage {
        name: name.to_string(),
        rows: definition
            .options
            .iter()
            .filter(|option| option.page == page)
            .filter_map(|option| {
                let value = defaults.get(option.key.as_str())?;
                Some(option_row(
                    &option.key,
                    &option.name,
                    &option.help,
                    &option.kind,
                    value,
                ))
            })
            .collect(),
    })
    .collect();
    let row = |key: &str, label: &str, help: &str, value: OptionListValue| OptionListRow {
        key: key.to_string(),
        label: label.to_string(),
        help: help.to_string(),
        hidden: false,
        indent: 0,
        value,
    };
    pages.push(OptionListPage {
        name: "Seed".to_string(),
        rows: vec![
            row(
                "seed",
                "Seed",
                "Leave it empty for a random seed.",
                OptionListValue::Text {
                    value: seed.to_string(),
                    max_len: MAX_SEED_TEXT,
                    charset: TextCharset::Text,
                },
            ),
            row(
                "preset",
                "Preset",
                "The preset to load or delete.",
                preset_choice(None),
            ),
            row(
                "preset_load",
                "Load preset",
                "Loads the options of the preset.",
                OptionListValue::Action,
            ),
            row(
                "preset_delete",
                "Delete preset",
                "Deletes the preset file.",
                OptionListValue::Action,
            ),
            row(
                "preset_name",
                "Preset name",
                "The name to save the options under.",
                OptionListValue::Text {
                    value: String::new(),
                    max_len: MAX_PRESET_NAME,
                    charset: TextCharset::Text,
                },
            ),
            row(
                "preset_save",
                "Save preset",
                "Saves the options under the name.",
                OptionListValue::Action,
            ),
            row(
                "share_copy",
                "Copy share code",
                "Copies the seed and options as a code.",
                OptionListValue::Action,
            ),
            row(
                "share_paste",
                "Paste share code",
                "Loads the seed and options from a code.",
                OptionListValue::Action,
            ),
            row(
                "start",
                "Start",
                "Generates the seed and starts the game.",
                OptionListValue::Action,
            ),
        ],
    });
    Ok(OptionList {
        owner: OPTIONS_OWNER,
        title: "Randomizer".to_string(),
        pages,
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    })
}

/// Opens the options window when the player confirms the randomizer variant.
pub(crate) fn open_options(
    mut selections: MessageReader<MainScreenSelectionMessage>,
    mut lists: MessageWriter<OpenOptionList>,
    definition: Res<RandomizerDefinition>,
    seed: Option<Res<RandomizerSeedText>>,
    overrides: Option<Res<RandomizerOptionOverrides>>,
) {
    for message in selections.read() {
        if message.selection != MainScreenSelection::Extension(RANDOMIZER_VARIANT) {
            continue;
        }
        let seed = seed.as_ref().map_or("", |seed| seed.0.as_str());
        match options_list(&definition.0, seed) {
            Ok(mut list) => {
                if let Some(overrides) = &overrides {
                    apply_preset(&definition.0, &mut list, &overrides.0);
                }
                refresh_option_rows(&definition.0, &mut list);
                lists.write(OpenOptionList(list));
            }
            Err(failure) => error!("Randomizer options: {failure:#}"),
        }
    }
}

/// Returns the option values of the window by key; toggles as 0 or 1.
fn chosen_options(definition: &Definition, list: &OptionList) -> BTreeMap<String, OptionValue> {
    definition
        .options
        .iter()
        .filter_map(|option| {
            let value = match (&option.kind, list.value(&option.key)?) {
                (OptionKind::Toggle { .. }, OptionListValue::Choice { selected, .. }) => {
                    OptionValue::Integer(i64::from(*selected == 1))
                }
                (OptionKind::Choice { values, .. }, OptionListValue::Choice { selected, .. }) => {
                    OptionValue::Text(values.get(*selected)?.clone())
                }
                (OptionKind::Range { .. }, OptionListValue::Range { value, .. }) => {
                    OptionValue::Integer(*value)
                }
                _ => return None,
            };
            Some((option.key.clone(), value))
        })
        .collect()
}

/// Sets the rows of the window to the values of a preset.
///
/// Keys that the definition lacks and values of another kind are logged and skipped.
fn apply_preset(definition: &Definition, list: &mut OptionList, preset: &OptionPreset) {
    for (key, value) in &preset.options {
        let Some(option) = definition.options.iter().find(|option| option.key == *key) else {
            error!("Randomizer preset option {key} does not exist");
            continue;
        };
        let row = option_row(key, &option.name, &option.help, &option.kind, value);
        if row.value == OptionListValue::Action {
            error!("Randomizer preset option {key} has a value of another kind: {value:?}");
            continue;
        }
        if let Some(target) = list
            .pages
            .iter_mut()
            .flat_map(|page| &mut page.rows)
            .find(|candidate| candidate.key == *key)
        {
            target.value = row.value;
        }
    }
}

/// Returns the text of a text row, or an empty text.
fn text_value(list: &OptionList, key: &str) -> String {
    match list.value(key) {
        Some(OptionListValue::Text { value, .. }) => value.clone(),
        _ => String::new(),
    }
}

/// Returns the selected preset name, or `None` when no preset exists.
fn selected_preset(list: &OptionList) -> Option<String> {
    match list.value("preset") {
        Some(OptionListValue::Choice { values, selected }) => values
            .get(*selected)
            .filter(|name| name.as_str() != NO_PRESET)
            .cloned(),
        _ => None,
    }
}

/// Returns the seed of a seed text: a random seed for an empty text, the
/// number of a decimal text, else the FNV-1a hash of the text.
fn seed_of(text: &str) -> u64 {
    let text = text.trim();
    if text.is_empty() {
        // The clock only picks a random seed; the seed itself is saved.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos() as u64);
        return SeedRng::new(nanos).next_u64();
    }
    if let Ok(seed) = text.parse::<u64>() {
        return seed;
    }
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Returns the spoiler log of a seed.
fn spoiler(definition: &Definition, state: &SaveState) -> String {
    let mut text = format!(
        "Lifestream randomizer\nSeed: {}\nShare code: {}\n\nOptions:\n",
        state.seed,
        encode_share(definition, state.seed, &state.options)
    );
    for option in &definition.options {
        let value = match state.option(definition, &option.key) {
            Some(OptionValue::Integer(number)) => number.to_string(),
            Some(OptionValue::Text(text)) => text,
            None => continue,
        };
        text.push_str(&format!("  {}: {value}\n", option.name));
    }
    if let Some(region) = definition
        .start_locations
        .iter()
        .find(|start| start.key == state.start)
        .and_then(|start| {
            definition
                .regions
                .iter()
                .find(|region| region.key == start.region)
        })
    {
        text.push_str(&format!("\nStart: {}\n", region.name));
    }
    text.push_str("\nLocked areas:\n");
    for item in &definition.items {
        if let Effect::Key(key) = &item.effect {
            if !state.open_keys.contains(&item.key) {
                text.push_str(&format!("  {}\n", key.area));
            }
        }
    }
    if !state.boss_map.is_empty() {
        text.push_str("\nBoss shuffle:\n");
        let name_of = |id: &u32| {
            definition
                .locations
                .iter()
                .find(|location| location.id == *id)
                .map_or("?", |location| location.short_name())
        };
        for (site, boss) in &state.boss_map {
            text.push_str(&format!("  {}: {}\n", name_of(site), name_of(boss)));
        }
    }
    if !state.formation_map.is_empty() {
        text.push_str("\nEnemy shuffle (site formation: placed formation):\n");
        for (site, placed) in &state.formation_map {
            text.push_str(&format!("  {site}: {placed}\n"));
        }
    }
    if !state.entrance_map.is_empty() {
        text.push_str("\nEntrance shuffle (world map entrance: area):\n");
        let name_of = |destination: &u8| {
            definition
                .world_entrances
                .iter()
                .find(|entrance| entrance.destination == *destination)
                .map_or("?", |entrance| entrance.name.as_str())
        };
        for (trigger, area) in &state.entrance_map {
            text.push_str(&format!("  {}: {}\n", name_of(trigger), name_of(area)));
        }
    }
    text.push_str("\nPlacement:\n");
    for location in &definition.locations {
        if let Some(item) = state.placement.get(&location.id).and_then(|item| {
            definition
                .items
                .iter()
                .find(|candidate| candidate.id == *item)
        }) {
            text.push_str(&format!("  {}: {}\n", location.name, item.name));
        }
    }
    text
}

/// Writes the spoiler log and returns its path.
fn write_spoiler(definition: &Definition, state: &SaveState) -> Result<PathBuf> {
    let dir = user_dirs::data_dir()
        .context("no data folder")?
        .join("randomizer")
        .join("spoilers");
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let path = dir.join(format!("{}.txt", state.seed));
    fs::write(&path, spoiler(definition, state))
        .with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

/// Generates the state of a game from the window.
fn generate_state(definition: &Definition, list: &OptionList) -> Result<SaveState> {
    let logic = Logic::new(definition)?;
    let options = chosen_options(definition, list);
    let seed = seed_of(&text_value(list, "seed"));
    let borrowed: HashMap<&str, OptionValue> = options
        .iter()
        .map(|(key, value)| (key.as_str(), value.clone()))
        .collect();
    let mut merged = logic.default_options();
    merged.extend(borrowed);
    let generated = generate(&logic, &merged, seed)?;
    Ok(SaveState {
        seed,
        options,
        placement: generated.placement,
        start: generated.start,
        roster: generated.roster,
        open_keys: generated.open_keys,
        boss_map: generated.boss_map,
        formation_map: generated.formation_map,
        entrance_map: generated.entrance_map,
        ..SaveState::default()
    })
}

/// Handles the rows of the seed page and starts the game.
///
/// Runs after the option list systems; every activated row either changes
/// the window or starts the game; the main screen closes the window when it
/// unloads.
pub(crate) fn handle_options(
    mut events: MessageReader<OptionListEvent>,
    list: Option<ResMut<OptionList>>,
    definition: Res<RandomizerDefinition>,
    start_override: Option<Res<RandomizerStartOverride>>,
    mut starts: MessageWriter<StartNewGame>,
    mut clipboard: Option<ResMut<Clipboard>>,
) {
    let Some(mut list) = list else {
        return;
    };
    for event in events.read() {
        if event.owner != OPTIONS_OWNER {
            continue;
        }
        if event.kind == OptionListEventKind::Changed {
            refresh_option_rows(&definition.0, &mut list);
            continue;
        }
        if event.kind != OptionListEventKind::Activated {
            continue;
        }
        let result = match event.key.as_str() {
            "start" => generate_state(&definition.0, &list).map(|state| {
                info!(
                    "Randomizer seed {} with {} placed items",
                    state.seed,
                    state.placement.len()
                );
                match write_spoiler(&definition.0, &state) {
                    Ok(path) => info!("Randomizer spoiler log: {}", path.display()),
                    Err(failure) => error!("Randomizer spoiler log: {failure:#}"),
                }
                start_game(&mut starts, start_override.as_deref(), &definition, state);
                // The main screen closes the list when it unloads.
                None
            }),
            "preset_load" => load_preset(&definition.0, &mut list).map(Some),
            "preset_delete" => delete_preset(&mut list).map(Some),
            "preset_save" => save_preset(&definition.0, &mut list).map(Some),
            "share_copy" => {
                copy_share(&definition.0, &mut list, clipboard.as_deref_mut()).map(Some)
            }
            "share_paste" => {
                paste_share(&definition.0, &mut list, clipboard.as_deref_mut()).map(Some)
            }
            _ => continue,
        };
        let help = match result {
            Ok(Some(help)) => {
                info!("Randomizer options: {help}");
                help
            }
            Ok(None) => continue,
            Err(failure) => {
                error!("Randomizer options: {failure:#}");
                format!("{failure}")
            }
        };
        if let Some(row) = list
            .pages
            .iter_mut()
            .flat_map(|page| &mut page.rows)
            .find(|row| row.key == event.key)
        {
            row.help = help;
        }
    }
}

/// Sets the text of a text row.
fn set_text(list: &mut OptionList, key: &str, text: String) {
    if let Some(OptionListValue::Text { value, .. }) = list
        .pages
        .iter_mut()
        .flat_map(|page| &mut page.rows)
        .find(|row| row.key == key)
        .map(|row| &mut row.value)
    {
        *value = text;
    }
}

/// Copies the share code of the window to the clipboard; returns the help text that confirms it.
///
/// An empty seed draws a random seed first and shows it, so the code and the
/// game that the window starts agree.
fn copy_share(
    definition: &Definition,
    list: &mut OptionList,
    clipboard: Option<&mut Clipboard>,
) -> Result<String> {
    let clipboard = clipboard.context("No clipboard is available.")?;
    let text = text_value(list, "seed");
    let seed = seed_of(&text);
    if text.trim().is_empty() {
        set_text(list, "seed", seed.to_string());
    }
    let code = encode_share(definition, seed, &chosen_options(definition, list));
    clipboard
        .set_text(code.clone())
        .map_err(|failure| anyhow!("{failure}"))?;
    Ok(format!("Copied {code}"))
}

/// Sets the seed and the options from the share code in the clipboard;
/// returns the help text that confirms it.
fn paste_share(
    definition: &Definition,
    list: &mut OptionList,
    clipboard: Option<&mut Clipboard>,
) -> Result<String> {
    let clipboard = clipboard.context("No clipboard is available.")?;
    let text = clipboard
        .fetch_text()
        .poll_result()
        .context("The clipboard is not ready.")?
        .map_err(|failure| anyhow!("{failure}"))?;
    let (seed, options) = decode_share(definition, &text)?;
    set_text(list, "seed", seed.to_string());
    apply_preset(definition, list, &OptionPreset { options });
    refresh_option_rows(definition, list);
    Ok("Pasted the share code.".to_string())
}

/// Loads the selected preset; returns the help text that confirms it.
fn load_preset(definition: &Definition, list: &mut OptionList) -> Result<String> {
    let Some(name) = selected_preset(list) else {
        bail!("No preset exists.");
    };
    let path = preset_dir()?.join(format!("{name}.toml"));
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let preset = OptionPreset::parse(&text)?;
    apply_preset(definition, list, &preset);
    refresh_option_rows(definition, list);
    Ok(format!("Loaded preset {name}."))
}

/// Deletes the selected preset; returns the help text that confirms it.
fn delete_preset(list: &mut OptionList) -> Result<String> {
    let Some(name) = selected_preset(list) else {
        bail!("No preset exists.");
    };
    let path = preset_dir()?.join(format!("{name}.toml"));
    fs::remove_file(&path).with_context(|| format!("delete {}", path.display()))?;
    set_preset_row(list, None);
    Ok(format!("Deleted preset {name}."))
}

/// Saves the options under the preset name; returns the help text that confirms it.
fn save_preset(definition: &Definition, list: &mut OptionList) -> Result<String> {
    let name = text_value(list, "preset_name");
    if !valid_preset_name(&name) {
        bail!("Use letters, digits, spaces, - and _.");
    }
    let dir = preset_dir()?;
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let preset = OptionPreset {
        options: chosen_options(definition, list),
    };
    let path = dir.join(format!("{name}.toml"));
    fs::write(&path, preset.to_toml()?).with_context(|| format!("write {}", path.display()))?;
    set_preset_row(list, Some(&name));
    Ok(format!("Saved preset {name}."))
}

/// Lists the preset files again in the preset row and selects a name.
fn set_preset_row(list: &mut OptionList, selected: Option<&str>) {
    if let Some(row) = list
        .pages
        .iter_mut()
        .flat_map(|page| &mut page.rows)
        .find(|row| row.key == "preset")
    {
        row.value = preset_choice(selected);
    }
}
