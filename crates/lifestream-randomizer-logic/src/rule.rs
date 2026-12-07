//! Parses and evaluates the rule expressions of the definition.
//!
//! | Form | Meaning |
//! | --- | --- |
//! | `highwind` | Has the item |
//! | `huge_materia >= 3` | Has at least 3 copies of the item |
//! | `boss_defeated >= option.boss_hunt_count` | Has at least as many copies as the range option says |
//! | `a & b`, `a \| b`, `( ... )` | And, or, grouping; `&` binds tighter than `\|` |
//! | `region.corel`, `location.psdun_3_tent`, `event.jenova_life` | Can reach the region or location, or has reached the event |
//! | `option.keys`, `!option.keys` | The toggle option is on or off |
//! | `option.limits == "items"`, `option.party != 3` | The option has or lacks the value |
//! | `option.shop_slots >= 2`, `option.shop_slots < 2` | The range option is at least, or below, the number |
//! | `true`, `false` | Constants |
//!
//! Derived counts are item tests without an item: `boss_defeated` counts
//! reachable boss locations, `<group>_defeated` the reachable locations of a
//! group such as `jenova`, and `characters` the character items owned.
//!
//! `!` applies to option conditions only: an item rule is never negated,
//! because receiving more items must never close a location.

use anyhow::{anyhow, Result};
use nom::branch::alt;
use nom::bytes::complete::{tag, take_while1};
use nom::character::complete::{alpha1, alphanumeric1, char, digit1, multispace0};
use nom::combinator::{all_consuming, map, map_res, opt, recognize};
use nom::multi::{many0, many0_count};
use nom::sequence::{delimited, pair, preceded};
use nom::{IResult, Parser};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Holds a value that an option condition compares.
///
/// Saves and presets write it as a bare string or integer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OptionValue {
    /// A choice value.
    Text(String),
    /// A range value.
    Integer(i64),
}

/// Holds the number of copies that an item test needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Count {
    /// A fixed number, at least 1.
    Fixed(u32),
    /// The value of a range option.
    Option(String),
}

/// Lists the parsed rule forms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Always holds.
    True,
    /// Never holds.
    False,
    /// Has at least `count` copies of the item.
    Has {
        /// Item key, or a derived count such as `boss_defeated`.
        item: String,
        /// Copies needed.
        count: Count,
    },
    /// The region is reachable.
    Region(String),
    /// The location is reachable.
    Location(String),
    /// The event is reached.
    Event(String),
    /// The option is on, has the value, or is at least the value; `negated`
    /// inverts the test.
    Option {
        /// Option key.
        option: String,
        /// Compared value; `None` tests a toggle.
        value: Option<OptionValue>,
        /// Whether the test is `option >= value` for a number instead of equality.
        at_least: bool,
        /// Whether the condition holds when the test fails.
        negated: bool,
    },
    /// Every part holds.
    And(Vec<Rule>),
    /// At least one part holds.
    Or(Vec<Rule>),
}

/// Holds the state that rules test.
#[derive(Default)]
pub struct State<'a> {
    /// Item counts by item key.
    pub items: HashMap<&'a str, u32>,
    /// Reachable regions by key.
    pub regions: HashSet<&'a str>,
    /// Reachable locations by key.
    pub locations: HashSet<&'a str>,
    /// Reached events by key.
    pub events: HashSet<&'a str>,
    /// Option values by key; toggles are 0 or 1.
    pub options: HashMap<&'a str, OptionValue>,
}

impl Rule {
    /// Parses a rule expression; an empty text is [`Rule::True`].
    pub fn parse(text: &str) -> Result<Rule> {
        if text.trim().is_empty() {
            return Ok(Rule::True);
        }
        all_consuming(delimited(multispace0, or_expr, multispace0))
            .parse(text)
            .map(|(_, rule)| rule)
            .map_err(|error| anyhow!("rule `{text}`: {error}"))
    }

    /// Returns whether the rule holds in the state.
    pub fn holds(&self, state: &State) -> bool {
        match self {
            Rule::True => true,
            Rule::False => false,
            Rule::Has { item, count } => {
                let needed = match count {
                    Count::Fixed(count) => i64::from(*count),
                    Count::Option(option) => match state.options.get(option.as_str()) {
                        Some(OptionValue::Integer(value)) => *value,
                        _ => return false,
                    },
                };
                i64::from(state.items.get(item.as_str()).copied().unwrap_or(0)) >= needed
            }
            Rule::Region(region) => state.regions.contains(region.as_str()),
            Rule::Location(location) => state.locations.contains(location.as_str()),
            Rule::Event(event) => state.events.contains(event.as_str()),
            Rule::Option {
                option,
                value,
                at_least,
                negated,
            } => {
                let current = state.options.get(option.as_str());
                let matched = match (value, at_least) {
                    (None, _) => current == Some(&OptionValue::Integer(1)),
                    (Some(OptionValue::Integer(minimum)), true) => {
                        matches!(current, Some(OptionValue::Integer(number)) if number >= minimum)
                    }
                    (Some(value), _) => current == Some(value),
                };
                matched != *negated
            }
            Rule::And(parts) => parts.iter().all(|part| part.holds(state)),
            Rule::Or(parts) => parts.iter().any(|part| part.holds(state)),
        }
    }

    /// Calls `visit` for this rule and every nested rule.
    pub fn visit(&self, visit: &mut impl FnMut(&Rule)) {
        visit(self);
        if let Rule::And(parts) | Rule::Or(parts) = self {
            for part in parts {
                part.visit(visit);
            }
        }
    }
}

/// Parses an identifier: a letter or `_`, then letters, digits or `_`.
fn identifier(input: &str) -> IResult<&str, &str> {
    recognize(pair(
        alt((alpha1, tag("_"))),
        many0_count(alt((alphanumeric1, tag("_")))),
    ))
    .parse(input)
}

/// Parses a value of an option condition: a quoted text or an integer.
fn option_value(input: &str) -> IResult<&str, OptionValue> {
    alt((
        map(
            delimited(char('"'), take_while1(|c: char| c != '"'), char('"')),
            |text: &str| OptionValue::Text(text.to_string()),
        ),
        map_res(recognize(pair(opt(char('-')), digit1)), |digits: &str| {
            digits.parse::<i64>().map(OptionValue::Integer)
        }),
    ))
    .parse(input)
}

/// Parses `option.NAME`, optionally followed by `==`, `!=`, `>=` or `<` and a value.
fn option_condition(input: &str) -> IResult<&str, Rule> {
    let (input, name) = preceded(tag("option."), identifier).parse(input)?;
    let (input, comparison) = opt(pair(
        delimited(
            multispace0,
            alt((tag("=="), tag("!="), tag(">="), tag("<"))),
            multispace0,
        ),
        option_value,
    ))
    .parse(input)?;
    // `<` is the negation of `>=`.
    let (value, at_least, negated) = match comparison {
        Some((operator, value)) => (
            Some(value),
            matches!(operator, ">=" | "<"),
            matches!(operator, "!=" | "<"),
        ),
        None => (None, false, false),
    };
    Ok((
        input,
        Rule::Option {
            option: name.to_string(),
            value,
            at_least,
            negated,
        },
    ))
}

/// Parses an item test: `NAME` or `NAME >= COUNT`.
fn item(input: &str) -> IResult<&str, Rule> {
    let (input, name) = identifier(input)?;
    let (input, count) = opt(preceded(
        delimited(multispace0, tag(">="), multispace0),
        alt((
            map_res(digit1, |digits: &str| {
                digits.parse::<u32>().map(Count::Fixed)
            }),
            map(preceded(tag("option."), identifier), |key: &str| {
                Count::Option(key.to_string())
            }),
        )),
    ))
    .parse(input)?;
    let rule = match name {
        "true" => Rule::True,
        "false" => Rule::False,
        _ => Rule::Has {
            item: name.to_string(),
            count: count.unwrap_or(Count::Fixed(1)),
        },
    };
    Ok((input, rule))
}

/// Parses an operand: a group, a reference, an option condition or an item test.
fn primary(input: &str) -> IResult<&str, Rule> {
    delimited(
        multispace0,
        alt((
            delimited(char('('), or_expr, char(')')),
            map(preceded(tag("region."), identifier), |key: &str| {
                Rule::Region(key.to_string())
            }),
            map(preceded(tag("location."), identifier), |key: &str| {
                Rule::Location(key.to_string())
            }),
            map(preceded(tag("event."), identifier), |key: &str| {
                Rule::Event(key.to_string())
            }),
            map(preceded(char('!'), option_condition), |rule| match rule {
                Rule::Option {
                    option,
                    value,
                    at_least,
                    negated,
                } => Rule::Option {
                    option,
                    value,
                    at_least,
                    negated: !negated,
                },
                other => other,
            }),
            option_condition,
            item,
        )),
        multispace0,
    )
    .parse(input)
}

/// Parses operands joined by `&`.
fn and_expr(input: &str) -> IResult<&str, Rule> {
    let (input, first) = primary(input)?;
    let (input, rest) = many0(preceded(char('&'), primary)).parse(input)?;
    Ok((input, join(first, rest, Rule::And)))
}

/// Parses `&` groups joined by `|`.
fn or_expr(input: &str) -> IResult<&str, Rule> {
    let (input, first) = and_expr(input)?;
    let (input, rest) = many0(preceded(char('|'), and_expr)).parse(input)?;
    Ok((input, join(first, rest, Rule::Or)))
}

/// Returns the first rule, or all rules combined by `combine`.
fn join(first: Rule, rest: Vec<Rule>, combine: fn(Vec<Rule>) -> Rule) -> Rule {
    if rest.is_empty() {
        return first;
    }
    let mut parts = vec![first];
    parts.extend(rest);
    combine(parts)
}
