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
//! | Enemies | "Show available enemies.", while enemy drops take part; OK lists the reachable unchecked enemy locations |
//! | Entrances | With the entrance shuffle on, the shuffled world map entrances that the party tried to enter, as "area: world map entrance" |
//! | Shops | The shops whose window the player opened; OK lists the regular offers of the shop |
//!
//! The Reachable and Enemies pages hide their lists behind a key press, so
//! a player who does not want spoilers can use the other pages. OK on an
//! enemy lists the reachable regions whose random encounters contain it.
//!
//! The reachable set uses the same logic as the generators, with the items
//! of [`owned_items`]. Locations of kinds that do not take part hold no item
//! and do not show. Each list that OK opens shows above the list below it,
//! and Cancel returns to that list.

use crate::ending::{EMERALD_DEFEATED, RUBY_DEFEATED, WEAPON_FLAGS};
use crate::goal::{owned_items, session_options};
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use anyhow::{Context, Result};
use bevy::prelude::{Local, MessageReader, MessageWriter, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::resource::ItemCatalog;
use lifestream_battle::checks::EnemyStatParameters;
use lifestream_field::vm::FieldScriptAnswers;
use lifestream_menu::actions::{PartyMenuAction, PartyMenuActionBinding, PartyMenuActions};
use lifestream_menu::option_list::{
    OpenOptionList, OptionList, OptionListCancel, OptionListEvent, OptionListEventKind,
    OptionListLayout, OptionListPage, OptionListRow, OptionListValue, PushOptionList,
};
use lifestream_menu::{ShopData, ShopExtensions, ShopOffer};
use lifestream_randomizer_logic::definition::{Binding, Definition, LocationKind};
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::{OptionValue, Rule, State};
use lifestream_randomizer_logic::save::checks_needed;
use lifestream_state::{BankId, FF7Memory};
use log::error;
use std::collections::BTreeMap;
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
/// Row key of the Reachable page.
const CHECKS_ROW: &str = "reveal:checks";
/// Row key of the Enemies page.
const ENEMIES_ROW: &str = "reveal:enemies";
/// Prefix of the row keys of the enemy list; the enemy id follows.
const ENEMY_ROW: &str = "enemy:";

/// Holds the lists of the open tracker that OK opens above it.
pub(crate) struct TrackerLists {
    /// Reachable unchecked locations.
    checks: OptionList,
    /// Reachable unchecked enemy locations.
    enemies: OptionList,
    /// Reachable regions that contain the enemy, by enemy id.
    enemy_areas: BTreeMap<u16, OptionList>,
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
    OptionListRow {
        key: String::new(),
        label: label.to_string(),
        help: String::new(),
        hidden: false,
        indent: 0,
        value: OptionListValue::Choice {
            values: vec![value],
            selected: 0,
        },
    }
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
    OptionListRow {
        key: String::new(),
        label: label.to_string(),
        help: help.to_string(),
        hidden: false,
        indent: 0,
        value: OptionListValue::Action,
    }
}

/// Returns the goal page from the goal query answers, the checked locations,
/// the WEAPON defeat flags and the target level of enemy level scaling.
///
/// `enemy_level` is the level that scaled enemies move toward, or `None`
/// while level scaling moves no enemy.
fn goal_page(
    options: &BTreeMap<&str, OptionValue>,
    answers: &FieldScriptAnswers,
    session: &RandomizerSession,
    memory: &FF7Memory,
    enemy_level: Option<u8>,
) -> OptionListPage {
    let answer = |query: u16| answers.0 .0.get(&query).copied().unwrap_or(0);
    let text = |key: &str| match options.get(key) {
        Some(OptionValue::Text(value)) => value.as_str(),
        _ => "",
    };
    let number = |key: &str| match options.get(key) {
        Some(OptionValue::Integer(value)) => u32::try_from(*value).unwrap_or(0),
        _ => 0,
    };
    let goal = match text("goal") {
        "holy" => "Holy Materia hunt",
        "weapon_hunt" => "Weapon Hunt",
        "item_collection" => "Item Collection",
        _ => "Beat Sephiroth",
    };
    let mut rows = vec![
        value_row("Goal", goal.to_string()),
        // Query 2 opens the crater barrier, query 1 the final descent.
        value_row(
            "Crater barrier",
            if answer(2) == 1 { "Open" } else { "Closed" }.to_string(),
        ),
        value_row(
            "Final descent",
            if answer(1) == 1 { "Open" } else { "Closed" }.to_string(),
        ),
    ];
    // Queries 3 to 12 hold owned and needed counts; a needed count of 0 marks
    // a condition that is off.
    for (label, owned, needed) in [
        ("Huge Materia", 3, 4),
        ("Jenova bosses", 5, 6),
        ("Bosses", 7, 8),
        ("Holy Materia fragments", 9, 10),
        ("Characters", 11, 12),
    ] {
        if answer(needed) > 0 {
            rows.push(value_row(
                label,
                format!("{}/{}", answer(owned), answer(needed)),
            ));
        }
    }
    // The checks count past the 255 of a query answer, so they come from the save state.
    let checks = text("goal") == "item_collection"
        || (text("goal") == "sephiroth"
            && options.get("item_hunt") == Some(&OptionValue::Integer(1)));
    if checks {
        let (checked, total) = session.state.check_counts();
        let needed = checks_needed(total, number("item_collection_percent"));
        rows.push(value_row("Checks", format!("{checked}/{needed}")));
    }
    if text("goal") == "weapon_hunt" {
        let flags = memory.read_u8(&BankId::Bank1U8, WEAPON_FLAGS);
        let target = text("weapon_hunt_target");
        for (label, bit, shown) in [
            ("Emerald WEAPON", EMERALD_DEFEATED, target != "ruby"),
            ("Ruby WEAPON", RUBY_DEFEATED, target != "emerald"),
        ] {
            if shown {
                let state = if flags & bit != 0 {
                    "Defeated"
                } else {
                    "Alive"
                };
                rows.push(value_row(label, state.to_string()));
            }
        }
    }
    if let Some(level) = enemy_level {
        rows.push(value_row("Enemy level", level.to_string()));
    }
    OptionListPage {
        name: "Goal".to_string(),
        rows,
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
    let group_of = |region: &str| {
        definition
            .regions
            .iter()
            .find(|candidate| candidate.key == region)
            .map_or(region.to_string(), |region| region.group.clone())
    };

    // Checked and total randomized locations per tracker group, in definition order.
    let mut areas: Vec<(String, u32, u32)> = Vec::new();
    let mut reachable = Vec::new();
    let mut enemy_checks = false;
    let mut enemies = Vec::new();
    let mut enemy_areas = BTreeMap::new();
    for (index, location) in definition.locations.iter().enumerate() {
        if !state.is_filled(location.id) {
            continue;
        }
        enemy_checks |= location.kind == LocationKind::Enemy;
        let checked = state.checked.contains(&location.id);
        // A moved boss counts in the area of its site and shows the name of
        // the site, so the tracker does not tell which boss fights there.
        let site = logic.site(index).unwrap_or(location);
        let group = group_of(&site.region);
        let name = site.name.clone();
        match areas.iter_mut().find(|(name, ..)| *name == group) {
            Some((_, done, total)) => {
                *done += u32::from(checked);
                *total += 1;
            }
            None => areas.push((group.clone(), u32::from(checked), 1)),
        }
        if checked {
            continue;
        }
        if !reach.locations.contains(location.key.as_str()) {
            continue;
        }
        reachable.push(label_row(&name, &group));
        let Binding::Enemy(check) = &location.binding else {
            continue;
        };
        // The lowest enemy id names the row of the check.
        let Some(&row) = check.enemies.first() else {
            continue;
        };
        let mut areas: Vec<OptionListRow> = Vec::new();
        let sources = check.enemies.iter().flat_map(|enemy| {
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
            // A region can list the enemy for several sources.
            if !areas.iter().any(|row| row.label == region) {
                areas.push(label_row(region, ""));
            }
        }
        let enemy = name.strip_prefix("Enemy: ").unwrap_or(&name);
        enemies.push(OptionListRow {
            key: format!("{ENEMY_ROW}{row}"),
            ..label_row(enemy, "Shows the regions of the enemy.")
        });
        enemy_areas.insert(
            row,
            single_page_list(
                ENEMY_AREAS_OWNER,
                "Enemy",
                enemy.to_string(),
                areas,
                "No reachable regions",
            ),
        );
    }
    let ordered: BTreeMap<&str, OptionValue> = options.into_iter().collect();
    let (all_done, all_total) = areas
        .iter()
        .fold((0, 0), |(done, total), (_, area_done, area_total)| {
            (done + area_done, total + area_total)
        });
    let mut pages = vec![
        goal_page(&ordered, answers, session, &memory.memory, enemy_level),
        OptionListPage {
            name: "Areas".to_string(),
            rows: iter::once(value_row("Total", format!("{all_done}/{all_total}")))
                .chain(
                    areas
                        .into_iter()
                        .map(|(name, done, total)| value_row(&name, format!("{done}/{total}"))),
                )
                .collect(),
        },
        OptionListPage {
            name: "Reachable".to_string(),
            rows: vec![OptionListRow {
                key: CHECKS_ROW.to_string(),
                ..label_row("Show available checks.", "Lists the reachable checks.")
            }],
        },
    ];
    if enemy_checks {
        pages.push(OptionListPage {
            name: "Enemies".to_string(),
            rows: vec![OptionListRow {
                key: ENEMIES_ROW.to_string(),
                ..label_row(
                    "Show available enemies.",
                    "Lists the reachable enemy checks.",
                )
            }],
        });
    }
    let shops: Vec<OptionListRow> = state
        .visited_shops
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
            "No reachable checks",
        ),
        enemies: single_page_list(
            ENEMIES_OWNER,
            "Tracker",
            "Enemies".to_string(),
            enemies,
            "No reachable enemies",
        ),
        enemy_areas,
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
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Res<GameMemory>,
    answers: Res<FieldScriptAnswers>,
    shop_data: Option<Res<ShopData>>,
    shop_extensions: Res<ShopExtensions>,
    catalog: Option<Res<ItemCatalog>>,
    enemy_stats: Res<EnemyStatParameters>,
    mut lists: MessageWriter<OpenOptionList>,
    mut pushes: MessageWriter<PushOptionList>,
    mut open: Local<Option<TrackerLists>>,
) {
    let opened = actions
        .read()
        .any(|PartyMenuAction(id)| *id == TRACKER_ACTION);
    let activated: Vec<String> = events
        .read()
        .filter(|event| {
            matches!(event.owner, TRACKER_OWNER | ENEMIES_OWNER)
                && event.kind == OptionListEventKind::Activated
        })
        .map(|event| event.key.clone())
        .collect();
    let Some(session) = session else {
        return;
    };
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
        } else if let Some(enemy) = key
            .strip_prefix(ENEMY_ROW)
            .and_then(|id| id.parse::<u16>().ok())
        {
            open.as_ref()
                .and_then(|open| open.enemy_areas.get(&enemy))
                .cloned()
        } else if key == CHECKS_ROW {
            open.as_ref().map(|open| open.checks.clone())
        } else if key == ENEMIES_ROW {
            open.as_ref().map(|open| open.enemies.clone())
        } else {
            None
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
