//! Writes the hints of the hint sites and reports shown hints.
//!
//! Each hint site has a fixed hint per game, drawn from the game seed and
//! the hint id: `joke_hints` percent of the sites tell a joke of the
//! definition, the others name a progression item of this game and the
//! location that holds it, such as "Highwind waits at / Kalm Item Shop:
//! Check 1". With `hints` off the sites keep their original words.
//!
//! A shown hint sends `SIGNAL` [`HINT_SIGNAL_BASE`] plus its id. In
//! Archipelago games [`HintShown`] then asks the client to record the hint on
//! the server.

use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{Message, MessageReader, MessageWriter, Res};
use lifestream_field::vm::FieldScriptSignal;
use lifestream_formats::common::text::{Character, Field as FieldText, Text};
use lifestream_randomizer_logic::definition::{Category, Definition, HINT_SIGNAL_BASE};
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::SaveState;
use log::info;

/// Characters per dialog line; the hint text breaks between words to fit.
const LINE_LENGTH: usize = 38;

/// Reports a shown hint about a location of this game.
///
/// The hint system writes it; the Archipelago client records the hint on
/// the server.
#[derive(Message, Debug, Clone, Copy)]
pub struct HintShown {
    /// Location id that the hint names.
    pub location: u32,
}

/// Returns the dialog text of lines, with line breaks between them.
fn dialog_text(lines: &[String]) -> Text<FieldText> {
    let mut text = Text::<FieldText>::from_str_lossy("");
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.text.push(Character::EndOfLine);
        }
        text.text
            .extend(Text::<FieldText>::from_str_lossy(line).text);
    }
    text
}

/// Breaks a text between words into lines of at most [`LINE_LENGTH`] characters.
fn wrap(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= LINE_LENGTH => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Returns the hint text of a site and the location it names, or `None`
/// while hints are off.
pub(crate) fn hint_text(
    definition: &Definition,
    state: &SaveState,
    hint: u16,
) -> Option<(Text<FieldText>, Option<u32>)> {
    if state.option(definition, "hints") != Some(OptionValue::Integer(1)) {
        return None;
    }
    let jokes = match state.option(definition, "joke_hints") {
        Some(OptionValue::Integer(percent)) => usize::try_from(percent).unwrap_or(0),
        _ => 0,
    };
    // A fixed salt keeps the hints apart from the other draws of the seed.
    let mut rng = SeedRng::new(state.game_seed() ^ 0x4849_4e54 ^ u64::from(hint) << 32);
    let candidates: Vec<(u32, &str, &str)> = definition
        .locations
        .iter()
        .filter_map(|location| {
            let item = state.placement.get(&location.id)?;
            let item = definition
                .items
                .iter()
                .find(|candidate| candidate.id == *item)?;
            item.categories.contains(&Category::Progression).then_some((
                location.id,
                item.name.as_str(),
                location.name.as_str(),
            ))
        })
        .collect();
    let joke = rng.below(100) < jokes || candidates.is_empty();
    if joke && !definition.jokes.is_empty() {
        let text = &definition.jokes[rng.below(definition.jokes.len())];
        return Some((dialog_text(&wrap(text)), None));
    }
    let (location, item, place) = *candidates.get(rng.below(candidates.len()))?;
    let lines = [format!("{item} waits at"), format!("{place}.")];
    Some((dialog_text(&lines), Some(location)))
}

/// Reports the shown hints of the field scripts.
///
/// Runs while a session exists, next to the location signals, which ignore
/// the hint signal ids.
pub(crate) fn handle_hint_signals(
    mut signals: MessageReader<FieldScriptSignal>,
    session: Res<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    mut shown: MessageWriter<HintShown>,
) {
    for FieldScriptSignal(signal) in signals.read() {
        let Some(hint) = signal.id.checked_sub(HINT_SIGNAL_BASE) else {
            continue;
        };
        info!("Randomizer hint {hint} shows");
        if session.state.remote.is_none() {
            continue;
        }
        if let Some((_, Some(location))) = hint_text(&definition.0, &session.state, hint) {
            shown.write(HintShown { location });
        }
    }
}
