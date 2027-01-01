//! Shows the tracker: goal progress, checks per area and the reachable checks.
//!
//! While a session exists, Assist on the party menu's top level opens the
//! tracker as a read-only option list. The content is built once when it
//! opens:
//!
//! | Page | Rows |
//! | --- | --- |
//! | Goal | The goal, whether the crater barrier and the final descent are open, each active condition with its counter, the checks of the item conditions, the WEAPONs of the Weapon Hunt and the target level of enemy level scaling |
//! | Areas | Checked out of all randomized locations, in total and per tracker group of the regions |
//! | Reachable | "Show available checks."; OK lists the unchecked locations that the logic reaches with the items the game holds |
//! | Enemies | OK lists reachable enemies with unchecked drops, steals or Morph rewards |
//! | Entrances | With the entrance shuffle on, the shuffled world map entrances that the party tried to enter, as "area: world map entrance" |
//! | Shops | The shops whose window the player opened; OK lists the regular offers of the shop |
//!
//! The Reachable and Enemies pages hide their lists behind a key press, so
//! a player who does not want spoilers can use the other pages. OK on an
//! enemy lists the reachable regions whose random encounters contain it.
//! OK on an Enemy Skill check shows its reachable sources.
//!
//! Areas, checks and shops follow the order of the story, with the world map
//! first and the bosses of an area after its other checks. An area without
//! unchecked locations is green.
//!
//! In both lists, Switch hides the selected entry or shows it again, and
//! Menu shows or omits the hidden entries, which are grey. The save keeps the
//! hidden entries.
//!
//! The reachable set uses the same logic as the generators, with the items
//! of [`owned_items`]. Locations of kinds that do not take part hold no item
//! and do not show. Each list that OK opens shows above the list below it,
//! and Cancel returns to that list.

use crate::goal::{owned_items, session_options};
use crate::progress::{
    area_counts, area_name, area_rank, counted_conditions, goal_name, hunted_weapons,
    location_areas,
};
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use anyhow::{Context, Result};
use bevy::prelude::{Local, MessageReader, MessageWriter, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::resource::ItemCatalog;
use lifestream_battle::checks::EnemyStatParameters;
use lifestream_field::vm::FieldScriptAnswers;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_menu::actions::{PartyMenuAction, PartyMenuActionBinding, PartyMenuActions};
use lifestream_menu::option_list::{
    OpenOptionList, OptionList, OptionListCancel, OptionListEvent, OptionListEventKind,
    OptionListLayout, OptionListPage, OptionListRow, OptionListValue, PushOptionList,
};
use lifestream_menu::{ShopData, ShopExtensions, ShopOffer};
use lifestream_randomizer_logic::definition::{Binding, Definition, LocationKind};
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::{Rule, State};
use lifestream_randomizer_logic::save::SAVE_SECTION;
use lifestream_state::FF7Memory;
use lifestream_ui::resources::FontColor;
use log::error;
use std::collections::{BTreeMap, BTreeSet};
use std::iter;

/// Action id of the tracker on the party menu.
const TRACKER_ACTION: u16 = 1;
/// Owner id of the tracker window.
const TRACKER_OWNER: u16 = 3;
/// Owner id of the offer list of a tracked shop.
const SHOP_OWNER: u16 = 5;
/// Owner id of the reachable check list.
const CHECKS_OWNER: u16 = 8;
/// Owner id of the reachable enemy list.
const ENEMIES_OWNER: u16 = 9;
/// Owner id of the region list of an enemy.
const ENEMY_AREAS_OWNER: u16 = 10;
/// Prefix of the row keys of the Shops page; the shop id follows.
const SHOP_ROW: &str = "shop:";
/// Help text of the rows that open the reachable check and enemy lists.
const HIDE_HELP: &str = "[SWITCH] hides an entry, [MENU] shows hidden ones.";
/// Row key of the Reachable page.
const CHECKS_ROW: &str = "reveal:checks";
/// Row key of the Enemies page.
const ENEMIES_ROW: &str = "reveal:enemies";
/// Prefix of the row keys of the reachable check and enemy lists; the
/// location id follows.
const CHECK_ROW: &str = "check:";

/// Holds the lists of the open tracker that OK opens above it.
pub(crate) struct TrackerLists {
    /// Reachable unchecked locations.
    checks: OptionList,
    /// Reachable unchecked enemy locations.
    enemies: OptionList,
    /// Reachable regions that contain the enemy, by enemy location id.
    enemy_areas: BTreeMap<u32, OptionList>,
    /// Whether the lists show the hidden entries.
    show_hidden: bool,
}

/// Returns the location id of a row of the reachable check and enemy lists.
fn check_row_location(key: &str) -> Option<u32> {
    key.strip_prefix(CHECK_ROW)?.parse().ok()
}

/// Sets the rows of a reachable check or enemy list from the hidden
/// locations, and moves the selection to a shown row.
fn refresh_hidden_rows(
    list: &mut OptionList,
    hidden: &BTreeSet<u32>,
    seen: &BTreeSet<u32>,
    show_hidden: bool,
) {
    let selected = list.row;
    let Some(page) = list.pages.first_mut() else {
        return;
    };
    for row in &mut page.rows {
        let is_hidden = check_row_location(&row.key).is_some_and(|id| hidden.contains(&id));
        row.hidden = is_hidden && !show_hidden;
        row.color = Some(if is_hidden {
            FontColor::Normal
        } else if check_row_location(&row.key).is_some_and(|id| seen.contains(&id)) {
            FontColor::Cyan
        } else {
            FontColor::White
        });
    }
    let has_checks = page
        .rows
        .iter()
        .any(|row| !row.key.is_empty() && !row.hidden);
    // The row without a key tells that the list is empty.
    for row in page.rows.iter_mut().filter(|row| row.key.is_empty()) {
        row.hidden = has_checks;
    }
    let shown = |index: &usize| page.rows.get(*index).is_some_and(|row| !row.hidden);
    list.row = (selected..page.rows.len())
        .find(shown)
        .or_else(|| (0..selected).rev().find(shown))
        .unwrap_or(0);
}

/// Returns a list of a page; `empty` is the label of the only row when
/// `rows` is empty.
fn single_page_list(
    owner: u16,
    title: &str,
    page: String,
    rows: Vec<OptionListRow>,
    empty: &str,
) -> OptionList {
    OptionList {
        owner,
        title: title.to_string(),
        pages: vec![OptionListPage {
            name: page,
            rows: if rows.is_empty() {
                vec![label_row(empty, "")]
            } else {
                rows
            },
        }],
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    }
}
/// Name of the Shops page.
const SHOPS_PAGE: &str = "Shops";

/// Returns a row that shows a value.
fn value_row(label: &str, value: String) -> OptionListRow {
    OptionListRow::new(
        "",
        label,
        "",
        OptionListValue::Choice {
            values: vec![value],
            selected: 0,
        },
    )
}

/// Returns the name of a shop: the name of its check locations without the
/// check number, such as "Kalm Item Shop", or "Shop" and the id.
fn shop_name(definition: &Definition, shop: u8) -> String {
    definition
        .locations
        .iter()
        .find_map(|location| match &location.binding {
            Binding::Shop(slot) if slot.shop == u16::from(shop) => location
                .name
                .split_once(": ")
                .map(|(name, _)| name.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| format!("Shop {shop}"))
}

/// Returns the position of the area of a shop in the lists of the tracker.
fn shop_rank(definition: &Definition, shop: u8) -> usize {
    definition
        .locations
        .iter()
        .find(|location| {
            matches!(&location.binding, Binding::Shop(slot) if slot.shop == u16::from(shop))
        })
        .map_or(usize::MAX, |location| {
            area_rank(&area_name(definition, location))
        })
}

/// Returns the offer list of a shop: the regular offers that the shop sells
/// in this game, without the check offers.
fn shop_list(
    definition: &Definition,
    shop: u8,
    shops: &ShopData,
    extensions: &ShopExtensions,
    catalog: &ItemCatalog,
) -> OptionList {
    let offers: &[ShopOffer] = match extensions.stock.get(&shop) {
        Some(stock) => stock,
        None => shops
            .original_offers()
            .find(|(id, _)| *id == shop)
            .map_or(&[], |(_, offers)| offers),
    };
    let rows: Vec<OptionListRow> = offers
        .iter()
        .filter_map(|offer| {
            let name = match offer {
                ShopOffer::Item(id) => &catalog.0.item(id)?.name,
                ShopOffer::Materia(id) => &catalog.0.materia(id)?.name,
                ShopOffer::Check(_) => return None,
            };
            let name: String = name.iter().map(ToString::to_string).collect();
            Some(label_row(&name, ""))
        })
        .collect();
    single_page_list(
        SHOP_OWNER,
        "Shop",
        shop_name(definition, shop),
        rows,
        "No offers",
    )
}

/// Returns a row that shows a label only.
fn label_row(label: &str, help: &str) -> OptionListRow {
    OptionListRow::new("", label, help, OptionListValue::Action)
}

/// Returns the goal page from the goal query answers, the checked locations,
/// the WEAPON defeat flags and the target level of enemy level scaling.
///
/// `enemy_level` is the level that scaled enemies move toward, or `None`
/// while level scaling moves no enemy.
fn goal_page(
    definition: &Definition,
    answers: &FieldScriptAnswers,
    session: &RandomizerSession,
    memory: &FF7Memory,
    enemy_level: Option<u8>,
) -> OptionListPage {
    let open = |query: u16| {
        let answer = answers.0 .0.get(&query).copied().unwrap_or(0);
        if answer == 1 { "Open" } else { "Closed" }.to_string()
    };
    let mut rows = vec![
        value_row("Goal", goal_name(definition, session).to_string()),
        // Query 2 opens the crater barrier, query 1 the final descent.
        value_row("Crater barrier", open(2)),
        value_row("Final descent", open(1)),
    ];
    for condition in counted_conditions(definition, session, answers) {
        rows.push(value_row(
            &condition.name,
            format!("{}/{}", condition.current, condition.needed),
        ));
    }
    for (weapon, defeated) in hunted_weapons(definition, session, memory) {
        let state = if defeated { "Defeated" } else { "Alive" };
        rows.push(value_row(weapon, state.to_string()));
    }
    if let Some(level) = enemy_level {
        rows.push(value_row("Enemy level", level.to_string()));
    }
    OptionListPage {
        name: "Goal".to_string(),
        rows,
    }
}

/// Collects encounter events on satisfied paths through a skill requirement.
fn skill_sources(rule: &Rule, reached: &State, enemies: &mut Vec<u16>) {
    if !rule.holds(reached) {
        return;
    }
    match rule {
        Rule::And(parts) | Rule::Or(parts) => {
            for part in parts {
                skill_sources(part, reached, enemies);
            }
        }
        Rule::Event(key) => {
            if let Some(id) = key.strip_prefix("enemy_").and_then(|id| id.parse().ok()) {
                enemies.push(id);
            }
        }
        _ => {}
    }
}

/// Returns the tracker window of the session and the lists that OK opens above it.
fn tracker_list(
    definition: &Definition,
    session: &RandomizerSession,
    memory: &GameMemory,
    answers: &FieldScriptAnswers,
    enemy_level: Option<u8>,
) -> Result<(OptionList, TrackerLists)> {
    let logic = Logic::new(definition)?
        .with_bosses(&session.state.boss_map)
        .with_formations(&session.state.formation_map)
        .with_entrances(&session.state.entrance_map);
    let options = session_options(&logic, session);
    let items = owned_items(definition, session, &memory.memory);
    let reach = logic.reach(&items, &options);
    // Encounter source rules test the reached state, such as the Chocobo Lure.
    let reached = State {
        items: items.clone(),
        regions: reach.regions.clone(),
        locations: reach.locations.clone(),
        events: reach.events.clone(),
        options: options.clone(),
    };
    let state = &session.state;
    // Checked and total randomized locations per tracker group, in definition order.
    let areas = area_counts(definition, session, &location_areas(&logic));
    let mut reachable: Vec<(usize, bool, OptionListRow)> = Vec::new();
    let mut enemy_checks = false;
    let mut enemies = Vec::new();
    let mut enemy_areas = BTreeMap::new();
    for (index, location) in definition.locations.iter().enumerate() {
        if !state.is_filled(location.id) {
            continue;
        }
        enemy_checks |= matches!(
            location.kind,
            LocationKind::Enemy | LocationKind::EnemySteal | LocationKind::EnemyMorph
        );
        if state.checked.contains(&location.id) {
            continue;
        }
        // A moved boss shows the area and the name of its site, so the
        // tracker does not tell which boss fights there.
        let site = logic.site(index).unwrap_or(location);
        let group = area_name(definition, site);
        let name = site.name.clone();
        if !reach.locations.contains(location.key.as_str()) {
            continue;
        }
        let key = format!("{CHECK_ROW}{}", location.id);
        reachable.push((
            area_rank(&group),
            location.kind == LocationKind::Boss,
            OptionListRow {
                key: key.clone(),
                ..label_row(&name, &group)
            },
        ));
        let mut areas: Vec<OptionListRow> = Vec::new();
        let mut casters = Vec::new();
        let ids = match &location.binding {
            Binding::Enemy(check) | Binding::EnemySteal(check) | Binding::EnemyMorph(check) => {
                &check.enemies
            }
            Binding::EnemySkill(12) => {
                // Beta comes from the marsh pursuit outside the encounter tables.
                areas.push(label_row("Midgar Zolom - Marsh", ""));
                &casters
            }
            Binding::EnemySkill(_) => {
                let rule = logic.locations.get(index).context("missing skill rule")?;
                skill_sources(rule, &reached, &mut casters);
                &casters
            }
            _ => continue,
        };
        let sources = ids.iter().flat_map(|enemy| {
            logic
                .enemy_sources(*enemy)
                .map(move |source| (enemy, source))
        });
        for (enemy, source) in sources {
            let rule = Rule::parse(source.requires.as_deref().unwrap_or(""))
                .with_context(|| format!("source {} of enemy {enemy}", source.region))?;
            if !reach.regions.contains(source.region.as_str()) || !rule.holds(&reached) {
                continue;
            }
            let region = definition
                .regions
                .iter()
                .find(|region| region.key == source.region)
                .map_or(source.region.as_str(), |region| region.name.as_str());
            let label = match &source.field {
                Some(field) => format!("{region} ({field})"),
                None => region.to_string(),
            };
            let label = if location.kind == LocationKind::EnemySkill {
                let caster = definition
                    .locations
                    .iter()
                    .find_map(|other| match &other.binding {
                        Binding::Enemy(check) if check.enemies.contains(enemy) => {
                            other.name.strip_prefix("Enemy: ")
                        }
                        _ => None,
                    });
                // Chocobos have no defeat check. Mu and Trickplay supply
                // L4 Suicide for Chocobuckle in the learning modes.
                let caster = match (caster, enemy) {
                    (Some(name), _) => name,
                    (None, 340 | 350) => "Chocobo",
                    _ => continue,
                };
                format!("{caster} - {label}")
            } else {
                label
            };
            if !areas.iter().any(|row| row.label == label) {
                areas.push(label_row(&label, ""));
            }
        }
        let enemy = name.strip_prefix("Enemy: ").unwrap_or(&name);
        if matches!(
            location.kind,
            LocationKind::Enemy | LocationKind::EnemySteal | LocationKind::EnemyMorph
        ) {
            enemies.push(OptionListRow {
                key,
                ..label_row(enemy, "Shows the regions of the enemy.")
            });
        }
        enemy_areas.insert(
            location.id,
            single_page_list(
                ENEMY_AREAS_OWNER,
                "Enemy",
                enemy.to_string(),
                areas,
                "No reachable regions",
            ),
        );
    }
    reachable.sort_by_key(|(area, boss, _)| (*area, *boss));
    let mut reachable: Vec<OptionListRow> = reachable.into_iter().map(|(.., row)| row).collect();
    reachable.push(label_row("No reachable checks", ""));
    enemies.push(label_row("No reachable enemies", ""));
    let (all_done, all_total) = areas.iter().fold((0, 0), |(done, total), area| {
        (done + area.current, total + area.needed)
    });
    let mut pages = vec![
        goal_page(definition, answers, session, &memory.memory, enemy_level),
        OptionListPage {
            name: "Areas".to_string(),
            rows: iter::once(value_row("Total", format!("{all_done}/{all_total}")))
                .chain(areas.iter().map(|area| OptionListRow {
                    color: (area.current == area.needed).then_some(FontColor::Green),
                    ..value_row(&area.name, format!("{}/{}", area.current, area.needed))
                }))
                .collect(),
        },
        OptionListPage {
            name: "Reachable".to_string(),
            rows: vec![OptionListRow {
                key: CHECKS_ROW.to_string(),
                ..label_row("Show available checks.", HIDE_HELP)
            }],
        },
    ];
    if enemy_checks {
        pages.push(OptionListPage {
            name: "Enemies".to_string(),
            rows: vec![OptionListRow {
                key: ENEMIES_ROW.to_string(),
                ..label_row("Show available enemies.", HIDE_HELP)
            }],
        });
    }
    let mut shops: Vec<u8> = state.visited_shops.iter().copied().collect();
    shops.sort_by_key(|shop| shop_rank(definition, *shop));
    let shops: Vec<OptionListRow> = shops
        .iter()
        .map(|shop| OptionListRow {
            key: format!("{SHOP_ROW}{shop}"),
            ..label_row(&shop_name(definition, *shop), "Shows the offers.")
        })
        .collect();
    if !state.entrance_map.is_empty() {
        // Each found trigger shows the area that it enters, as "area: trigger".
        let entrance_name = |destination: u8| {
            definition
                .world_entrances
                .iter()
                .find(|entrance| entrance.destination == destination)
                .map_or_else(|| destination.to_string(), |entrance| entrance.name.clone())
        };
        let rows: Vec<OptionListRow> = state
            .found_entrances
            .iter()
            .filter_map(|trigger| {
                state.entrance_map.get(trigger).map(|area| {
                    let text = format!("{}: {}", entrance_name(*area), entrance_name(*trigger));
                    label_row(&text, "")
                })
            })
            .collect();
        pages.push(OptionListPage {
            name: "Entrances".to_string(),
            rows: if rows.is_empty() {
                vec![label_row("No entrances found", "")]
            } else {
                rows
            },
        });
    }
    pages.push(OptionListPage {
        name: SHOPS_PAGE.to_string(),
        rows: if shops.is_empty() {
            vec![label_row("No shops visited", "")]
        } else {
            shops
        },
    });
    let lists = TrackerLists {
        checks: single_page_list(
            CHECKS_OWNER,
            "Tracker",
            "Reachable".to_string(),
            reachable,
            "",
        ),
        enemies: single_page_list(ENEMIES_OWNER, "Tracker", "Enemies".to_string(), enemies, ""),
        enemy_areas,
        show_hidden: false,
    };
    let tracker = OptionList {
        owner: TRACKER_OWNER,
        title: "Tracker".to_string(),
        pages,
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    };
    Ok((tracker, lists))
}

/// Binds Assist on the party menu to the tracker while a session exists.
pub(crate) fn sync_tracker_action(
    session: Option<Res<RandomizerSession>>,
    mut actions: ResMut<PartyMenuActions>,
    mut bound: Local<bool>,
) {
    let wanted = session.is_some();
    if *bound == wanted {
        return;
    }
    *bound = wanted;
    actions.0.retain(|binding| binding.id != TRACKER_ACTION);
    if wanted {
        actions.0.push(PartyMenuActionBinding {
            button: InputButton::Assist,
            id: TRACKER_ACTION,
        });
    }
}

/// Opens the tracker when the party menu reports its action, and a list
/// above the open list when OK activates a row that opens one.
///
/// The lists that OK opens are built with the tracker and stay until the
/// tracker opens again. Shop offer lists are built when OK activates the row.
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_tracker(
    mut actions: MessageReader<PartyMenuAction>,
    mut events: MessageReader<OptionListEvent>,
    session: Option<ResMut<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut memory: ResMut<GameMemory>,
    answers: Res<FieldScriptAnswers>,
    shop_data: Option<Res<ShopData>>,
    shop_extensions: Res<ShopExtensions>,
    catalog: Option<Res<ItemCatalog>>,
    enemy_stats: Res<EnemyStatParameters>,
    mut lists: MessageWriter<OpenOptionList>,
    mut pushes: MessageWriter<PushOptionList>,
    mut sounds: MessageWriter<PlaySound>,
    mut shown: Option<ResMut<OptionList>>,
    mut open: Local<Option<TrackerLists>>,
) {
    let opened = actions
        .read()
        .any(|PartyMenuAction(id)| *id == TRACKER_ACTION);
    let mut activated = Vec::new();
    let mut hiding = Vec::new();
    for event in events.read() {
        match (event.owner, &event.kind) {
            (TRACKER_OWNER | ENEMIES_OWNER, OptionListEventKind::Activated) => {
                activated.push(event.key.clone());
            }
            (
                CHECKS_OWNER | ENEMIES_OWNER,
                kind @ (OptionListEventKind::Switched | OptionListEventKind::Menu),
            ) => hiding.push((kind.clone(), event.key.clone())),
            _ => {}
        }
    }
    let Some(mut session) = session else {
        return;
    };
    for (kind, key) in hiding {
        let (Some(open), Some(list)) = (open.as_mut(), shown.as_mut()) else {
            continue;
        };
        if kind == OptionListEventKind::Menu {
            open.show_hidden = !open.show_hidden;
        } else {
            let Some(location) = check_row_location(&key) else {
                continue;
            };
            let hidden = &mut session.state.hidden_checks;
            if !hidden.remove(&location) {
                hidden.insert(location);
            }
            if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
                error!("Randomizer save section: {failure:#}");
            }
        }
        refresh_hidden_rows(
            list,
            &session.state.hidden_checks,
            &session.state.seen_offers,
            open.show_hidden,
        );
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }
    for key in activated {
        let pushed = if let Some(shop) = key
            .strip_prefix(SHOP_ROW)
            .and_then(|id| id.parse::<u8>().ok())
        {
            match (&shop_data, &catalog) {
                (Some(shop_data), Some(catalog)) => Some(shop_list(
                    &definition.0,
                    shop,
                    shop_data,
                    &shop_extensions,
                    catalog,
                )),
                _ => None,
            }
        } else if let Some(enemy) = check_row_location(&key) {
            open.as_ref()
                .and_then(|open| open.enemy_areas.get(&enemy))
                .cloned()
        } else {
            open.as_ref().and_then(|open| {
                let mut list = match key.as_str() {
                    CHECKS_ROW => open.checks.clone(),
                    ENEMIES_ROW => open.enemies.clone(),
                    _ => return None,
                };
                refresh_hidden_rows(
                    &mut list,
                    &session.state.hidden_checks,
                    &session.state.seen_offers,
                    open.show_hidden,
                );
                Some(list)
            })
        };
        if let Some(list) = pushed {
            pushes.write(PushOptionList(list));
            return;
        }
    }
    if !opened {
        return;
    }
    // The scaling target level, while level scaling moves enemies.
    let enemy_level = enemy_stats.level.as_ref().map(|scaling| scaling.anchor);
    match tracker_list(&definition.0, &session, &memory, &answers, enemy_level) {
        Ok((tracker, details)) => {
            lists.write(OpenOptionList(tracker));
            *open = Some(details);
        }
        Err(failure) => error!("Randomizer tracker: {failure:#}"),
    }
}
