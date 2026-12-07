//! Converts text block bodies to native bytes and back.
//!
//! This version covers two domains:
//!
//! | Domain | Content |
//! | --- | --- |
//! | `tutorial` | Characters only, on one line |
//! | `battle` | Characters, line breaks, and the battle tokens of `doc/languages/TEXT.md`, for battle AI `text.show` |
//! | `world` | Characters, line breaks, and the field tokens without tabs, ligatures, variables, and inline data |
//!
//! `{glyph:N}` writes a glyph that has no character of its own. The escapes
//! `\{`, `\}`, and `\\` write visible braces and backslashes. The other
//! domains follow with their languages.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

use lifestream_formats::common::text::{glyph, glyph_byte, Glyph};

/// Lists the character names of `{name:...}` by character number.
const CHARACTER_NAMES: [&str; 9] = [
    "cloud",
    "barret",
    "tifa",
    "aerith",
    "red_xiii",
    "yuffie",
    "cait_sith",
    "vincent",
    "cid",
];

/// Lists the battle substitution tokens with a word value: token byte and source name.
///
/// The value `0xffff` is `next`: the game takes the next text parameter.
const BATTLE_WORD_TOKENS: [(u8, &str); 7] = [
    (0xea, "name"),
    (0xeb, "item"),
    (0xec, "number"),
    (0xed, "target"),
    (0xee, "skill"),
    (0xef, "letter"),
    (0xf0, "element"),
];

/// Lists the battle tokens without a value: token byte and source name.
const BATTLE_SIMPLE_TOKENS: [(u8, &str); 4] = [
    (0xe0, "tab.wide"),
    (0xe1, "tab"),
    (0xe7, "line"),
    (0xe8, "page"),
];

/// Returns the body of a tutorial text for its native bytes.
///
/// Returns `None` for a byte that is not a glyph; the tutorial domain has no
/// control codes.
pub fn decode_tutorial(bytes: &[u8]) -> Option<String> {
    let mut body = String::new();
    for byte in bytes {
        push_glyph(&mut body, *byte)?;
    }
    Some(body)
}

/// Returns the native bytes of a tutorial text body.
///
/// `body` is the byte range of the body in `source`; diagnostics point into it.
pub fn encode_tutorial(source: &str, body: &Span) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let content = source.get(body.clone()).unwrap_or("");
    let mut bytes = Vec::new();
    let mut diagnostics = Vec::new();
    let mut chars = content.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        let at = body.start + index;
        let character = match character {
            '\\' => match chars.next() {
                Some((_, escaped @ ('{' | '}' | '\\'))) => escaped,
                _ => {
                    diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..at + 1,
                        "invalid escape; use `\\{`, `\\}`, or `\\\\`",
                    ));
                    continue;
                }
            },
            '{' => {
                let mut token = String::new();
                for (_, c) in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    token.push(c);
                }
                let end = at + token.len() + 2;
                match token.strip_prefix("glyph:").map(str::parse::<u8>) {
                    Some(Ok(byte)) if glyph(byte).is_some() => bytes.push(byte),
                    Some(_) => diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..end,
                        "`{glyph:N}` needs a glyph number from 0 to 223 that the font shows",
                    )),
                    None => diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..end,
                        format!(
                            "tutorial captions allow no token `{{{token}}}`; only `{{glyph:N}}`"
                        ),
                    )),
                }
                continue;
            }
            '\n' | '\r' => {
                diagnostics.push(Diagnostic::error(
                    Code::Text,
                    at..at + 1,
                    "a tutorial caption has one line",
                ));
                continue;
            }
            other => other,
        };
        match glyph_byte(character) {
            Some(byte) => bytes.push(byte),
            None => diagnostics.push(Diagnostic::error(
                Code::Text,
                at..at + character.len_utf8(),
                format!("no glyph shows `{character}`"),
            )),
        }
    }
    // The game copies at most 255 bytes of a caption.
    if bytes.len() > 255 {
        diagnostics.push(Diagnostic::error(
            Code::Length,
            body.clone(),
            format!("the caption has {} bytes; at most 255 fit", bytes.len()),
        ));
    }
    match diagnostics.is_empty() {
        true => Ok(bytes),
        false => Err(diagnostics),
    }
}

/// Appends a glyph byte to a body: its character, escaped where needed, or `{glyph:N}`.
///
/// Returns `None` for a byte that is not a glyph.
fn push_glyph(body: &mut String, byte: u8) -> Option<()> {
    match glyph(byte)? {
        Glyph::Character(character) => {
            if matches!(character, '{' | '}' | '\\') {
                body.push('\\');
            }
            body.push(character);
        }
        Glyph::Unnamed => body.push_str(&format!("{{glyph:{byte}}}")),
    }
    Some(())
}

/// Returns the body of a battle text for its native bytes without the `0xff` terminator.
///
/// Returns `None` for bytes that the battle domain has no source for.
/// Line breaks are source line breaks; a line break at the start or the end
/// of the body is `{line}`. `0xe9` runs the same code as `0xe8` and becomes `{page}`.
pub fn decode_battle(bytes: &[u8]) -> Option<String> {
    let mut body = String::new();
    let mut position = 0;
    while let Some(&byte) = bytes.get(position) {
        position += 1;
        if byte < 0xe0 {
            push_glyph(&mut body, byte)?;
            continue;
        }
        if byte == 0xe7 {
            body.push('\n');
            continue;
        }
        if byte == 0xe9 {
            body.push_str("{page}");
            continue;
        }
        if let Some((_, name)) = BATTLE_SIMPLE_TOKENS
            .iter()
            .find(|(token, _)| *token == byte)
        {
            body.push_str(&format!("{{{name}}}"));
            continue;
        }
        if let Some((_, name)) = BATTLE_WORD_TOKENS.iter().find(|(token, _)| *token == byte) {
            let high = *bytes.get(position)?;
            let low = *bytes.get(position + 1)?;
            position += 2;
            let value = u16::from_be_bytes([high, low]);
            let text = match (value, *name) {
                (0xffff, _) => "next".to_string(),
                (value, "name") => CHARACTER_NAMES
                    .get(usize::from(value))
                    .map_or_else(|| value.to_string(), |name| name.to_string()),
                (value, _) => value.to_string(),
            };
            body.push_str(&format!("{{{name}:{text}}}"));
            continue;
        }
        match byte {
            0xf1 => {
                let family = *bytes.get(position)?;
                let index = *bytes.get(position + 1)?;
                position += 2;
                body.push_str(&format!("{{text:{index},family={family}}}"));
            }
            0xf8 if bytes.get(position) == Some(&0x02) => {
                position += 1;
                body.push_str("{window.color:red}");
            }
            _ => return None,
        }
    }
    // The line breaks after `{` and before `}` are not part of the text.
    if body.starts_with('\n') {
        body.replace_range(0..1, "{line}");
    }
    if body.ends_with('\n') {
        body.pop();
        body.push_str("{line}");
    }
    Some(body)
}

/// Returns the native bytes of a battle text body, without the `0xff` terminator.
///
/// `body` is the byte range of the body in `source`; diagnostics point into it.
pub fn encode_battle(source: &str, body: &Span) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let content = source.get(body.clone()).unwrap_or("");
    let mut bytes = Vec::new();
    let mut diagnostics = Vec::new();
    let mut chars = content.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        let at = body.start + index;
        let character = match character {
            '\\' => match chars.next() {
                Some((_, escaped @ ('{' | '}' | '\\'))) => escaped,
                _ => {
                    diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..at + 1,
                        "invalid escape; use `\\{`, `\\}`, or `\\\\`",
                    ));
                    continue;
                }
            },
            '\n' => {
                bytes.push(0xe7);
                continue;
            }
            '\r' => continue,
            '{' => {
                let mut token = String::new();
                for (_, c) in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    token.push(c);
                }
                let end = at + token.len() + 2;
                match battle_token(&token) {
                    Ok(mut encoded) => bytes.append(&mut encoded),
                    Err(message) => {
                        diagnostics.push(Diagnostic::error(Code::Text, at..end, message))
                    }
                }
                continue;
            }
            other => other,
        };
        match glyph_byte(character) {
            Some(byte) => bytes.push(byte),
            None => diagnostics.push(Diagnostic::error(
                Code::Text,
                at..at + character.len_utf8(),
                format!("no glyph shows `{character}`"),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(bytes),
        false => Err(diagnostics),
    }
}

/// Returns the bytes of a battle token written without its braces, or why it is invalid.
fn battle_token(token: &str) -> Result<Vec<u8>, String> {
    let (name, value) = match token.split_once(':') {
        Some((name, value)) => (name, Some(value)),
        None => (token, None),
    };
    if let (Some((byte, _)), None) = (
        BATTLE_SIMPLE_TOKENS
            .iter()
            .find(|(_, simple)| *simple == name),
        value,
    ) {
        return Ok(vec![*byte]);
    }
    let number = |text: &str, max: u32| -> Result<u32, String> {
        text.parse::<u32>()
            .ok()
            .filter(|value| *value <= max)
            .ok_or_else(|| format!("`{{{token}}}` needs a value from 0 to {max}"))
    };
    if let (Some((byte, _)), Some(value)) = (
        BATTLE_WORD_TOKENS.iter().find(|(_, word)| *word == name),
        value,
    ) {
        let word = match value {
            "next" => 0xffff,
            _ => match CHARACTER_NAMES
                .iter()
                .position(|character| *character == value)
            {
                Some(index) if name == "name" => index as u32,
                _ => number(value, 0xfffe)?,
            },
        };
        let [high, low] = (word as u16).to_be_bytes();
        return Ok(vec![*byte, high, low]);
    }
    match (name, value) {
        ("glyph", Some(value)) => {
            let byte = number(value, 223)? as u8;
            match glyph(byte) {
                Some(_) => Ok(vec![byte]),
                None => Err(format!("glyph {byte} is empty")),
            }
        }
        ("text", Some(value)) => {
            let parsed = value.split_once(',').and_then(|(index, family)| {
                let family = family.trim().strip_prefix("family=")?;
                Some((index.trim().parse::<u8>().ok()?, family.parse::<u8>().ok()?))
            });
            match parsed {
                Some((index, family)) => Ok(vec![0xf1, family, index]),
                None => {
                    Err("write `{text:INDEX,family=FAMILY}` with values from 0 to 255".to_string())
                }
            }
        }
        ("window.color", Some("red")) => Ok(vec![0xf8, 0x02]),
        ("window.color", _) => Err("battle AI text has only `{window.color:red}`".to_string()),
        _ => Err(format!("battle text has no token `{{{token}}}`")),
    }
}

/// Lists the domains that use the field tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldDomain {
    /// Field dialog.
    Field,
    /// World map messages: no tabs, ligatures, variables, or inline data.
    World,
}

/// Lists the field tokens of one byte that only the field domain has: token byte and source text.
const FIELD_ONLY_TOKENS: [(u8, &str); 6] = [
    (0xe0, "{tab.wide}"),
    (0xe1, "{tab}"),
    (0xe2, "{ligature:comma_space}"),
    (0xe3, "{ligature:period_quote}"),
    (0xe4, "{ligature:ellipsis_quote}"),
    (0xe6, "{ligature:xiii}"),
];

/// Lists the button symbols of field and world text: byte and character.
const BUTTON_SYMBOLS: [(u8, char); 4] = [(0xf6, '〇'), (0xf7, '△'), (0xf8, '☐'), (0xf9, '✕')];

/// Lists the color tokens after `0xfe`: control byte and color name.
const COLORS: [(u8, &str); 11] = [
    (0xd2, "grey"),
    (0xd3, "blue"),
    (0xd4, "red"),
    (0xd5, "purple"),
    (0xd6, "green"),
    (0xd7, "cyan"),
    (0xd8, "yellow"),
    (0xd9, "white"),
    (0xda, "flash"),
    (0xdb, "rainbow"),
    (0xe9, "normal"),
];

/// Lists the controls after `0xfe` without a value that every field domain has: control byte and source text.
const FE_TOKENS: [(u8, &str); 2] = [(0xdc, "{confirm}"), (0xe0, "{scroll.confirm}")];

/// Lists the controls after `0xfe` without a value that only the field domain has.
const FE_FIELD_TOKENS: [(u8, &str); 3] = [
    (0xde, "{variable:decimal}"),
    (0xdf, "{variable:hex}"),
    (0xe1, "{variable:padded}"),
];

/// Returns the body of a field or world text for its native bytes without the `0xff` terminator.
///
/// Returns `None` for bytes that the domain has no source for. Line breaks
/// are source line breaks; a line break at the start or the end of the body
/// is `{line}`. `0xe9` runs the same code as `0xe8` and becomes `{page}`.
pub fn decode_field(bytes: &[u8], domain: &FieldDomain) -> Option<String> {
    let field = *domain == FieldDomain::Field;
    let mut body = String::new();
    let mut position = 0;
    while let Some(&byte) = bytes.get(position) {
        position += 1;
        match byte {
            0x00..=0xdf => push_glyph(&mut body, byte)?,
            0xe7 => body.push('\n'),
            0xe8 | 0xe9 => body.push_str("{page}"),
            0xea..=0xf2 => {
                let name = CHARACTER_NAMES.get(usize::from(byte - 0xea))?;
                body.push_str(&format!("{{name:{name}}}"));
            }
            0xf3..=0xf5 => body.push_str(&format!("{{party:{}}}", byte - 0xf3)),
            0xf6..=0xf9 => {
                let (_, symbol) = BUTTON_SYMBOLS.iter().find(|(code, _)| *code == byte)?;
                body.push(*symbol);
            }
            0xfe => {
                let control = *bytes.get(position)?;
                position += 1;
                if let Some((_, name)) = COLORS.iter().find(|(code, _)| *code == control) {
                    body.push_str(&format!("{{color:{name}}}"));
                } else if let Some((_, text)) = FE_TOKENS.iter().find(|(code, _)| *code == control)
                {
                    body.push_str(text);
                } else if let (true, Some((_, text))) = (
                    field,
                    FE_FIELD_TOKENS.iter().find(|(code, _)| *code == control),
                ) {
                    body.push_str(text);
                } else if control == 0xdd {
                    let low = *bytes.get(position)?;
                    let high = *bytes.get(position + 1)?;
                    position += 2;
                    body.push_str(&format!("{{wait:{}}}", u16::from_le_bytes([low, high])));
                } else if field && control == 0xe2 {
                    let payload = bytes.get(position..position + 4)?;
                    position += 4;
                    let offset = u16::from_le_bytes([*payload.first()?, *payload.get(1)?]);
                    let length = u16::from_le_bytes([*payload.get(2)?, *payload.get(3)?]);
                    body.push_str(&format!("{{inline:{offset},length={length}}}"));
                } else {
                    return None;
                }
            }
            byte => match (
                field,
                FIELD_ONLY_TOKENS.iter().find(|(code, _)| *code == byte),
            ) {
                (true, Some((_, text))) => body.push_str(text),
                _ => return None,
            },
        }
    }
    // The line breaks after `{` and before `}` are not part of the text.
    if body.starts_with('\n') {
        body.replace_range(0..1, "{line}");
    }
    if body.ends_with('\n') {
        body.pop();
        body.push_str("{line}");
    }
    Some(body)
}

/// Returns the native bytes of a field or world text body, without the `0xff` terminator.
///
/// `body` is the byte range of the body in `source`; diagnostics point into it.
pub fn encode_field(
    source: &str,
    body: &Span,
    domain: &FieldDomain,
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let content = source.get(body.clone()).unwrap_or("");
    let mut bytes = Vec::new();
    let mut diagnostics = Vec::new();
    let mut chars = content.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        let at = body.start + index;
        let character = match character {
            '\\' => match chars.next() {
                Some((_, escaped @ ('{' | '}' | '\\'))) => escaped,
                _ => {
                    diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..at + 1,
                        "invalid escape; use `\\{`, `\\}`, or `\\\\`",
                    ));
                    continue;
                }
            },
            '\n' => {
                bytes.push(0xe7);
                continue;
            }
            '\r' => continue,
            '{' => {
                let mut token = String::new();
                for (_, c) in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    token.push(c);
                }
                let end = at + token.len() + 2;
                match field_token(&token, domain) {
                    Ok(mut encoded) => bytes.append(&mut encoded),
                    Err(message) => {
                        diagnostics.push(Diagnostic::error(Code::Text, at..end, message))
                    }
                }
                continue;
            }
            other => other,
        };
        let byte = glyph_byte(character).or_else(|| {
            BUTTON_SYMBOLS
                .iter()
                .find(|(_, symbol)| *symbol == character)
                .map(|(code, _)| *code)
        });
        match byte {
            Some(byte) => bytes.push(byte),
            None => diagnostics.push(Diagnostic::error(
                Code::Text,
                at..at + character.len_utf8(),
                format!("no glyph shows `{character}`"),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(bytes),
        false => Err(diagnostics),
    }
}

/// Returns the bytes of a field token written without its braces, or why the domain does not allow it.
fn field_token(token: &str, domain: &FieldDomain) -> Result<Vec<u8>, String> {
    let field = *domain == FieldDomain::Field;
    let text = format!("{{{token}}}");
    let not_here = || format!("world text has no token `{text}`");
    match token {
        "line" => return Ok(vec![0xe7]),
        "page" => return Ok(vec![0xe8]),
        _ => {}
    }
    if let Some((code, _)) = FIELD_ONLY_TOKENS.iter().find(|(_, known)| *known == text) {
        return match field {
            true => Ok(vec![*code]),
            false => Err(not_here()),
        };
    }
    if let Some((code, _)) = FE_TOKENS.iter().find(|(_, known)| *known == text) {
        return Ok(vec![0xfe, *code]);
    }
    if let Some((code, _)) = FE_FIELD_TOKENS.iter().find(|(_, known)| *known == text) {
        return match field {
            true => Ok(vec![0xfe, *code]),
            false => Err(not_here()),
        };
    }
    let (name, value) = token
        .split_once(':')
        .ok_or_else(|| format!("unknown text token `{text}`"))?;
    match name {
        "name" => CHARACTER_NAMES
            .iter()
            .position(|character| *character == value)
            .map(|index| vec![0xea + index as u8])
            .ok_or_else(|| {
                format!(
                    "`{text}` needs a character name: {}",
                    CHARACTER_NAMES.join(", ")
                )
            }),
        "party" => match value.parse::<u8>() {
            Ok(slot @ 0..=2) => Ok(vec![0xf3 + slot]),
            _ => Err("`{party:N}` needs a party slot from 0 to 2".to_string()),
        },
        "color" => COLORS
            .iter()
            .find(|(_, color)| *color == value)
            .map(|(code, _)| vec![0xfe, *code])
            .ok_or_else(|| format!("unknown text color `{value}`")),
        "wait" => value
            .parse::<u16>()
            .map(|frames| {
                let [low, high] = frames.to_le_bytes();
                vec![0xfe, 0xdd, low, high]
            })
            .map_err(|_| "`{wait:N}` needs a frame count from 0 to 65535".to_string()),
        "glyph" => match value.parse::<u8>() {
            Ok(byte) if byte < 0xe0 && glyph(byte).is_some() => Ok(vec![byte]),
            _ => Err(
                "`{glyph:N}` needs a glyph number from 0 to 223 that the font shows".to_string(),
            ),
        },
        "inline" if field => {
            let parsed = value.split_once(',').and_then(|(offset, length)| {
                let length = length.trim().strip_prefix("length=")?;
                Some((
                    offset.trim().parse::<u16>().ok()?,
                    length.parse::<u16>().ok()?,
                ))
            });
            match parsed {
                Some((offset, length)) => {
                    let mut bytes = vec![0xfe, 0xe2];
                    bytes.extend_from_slice(&offset.to_le_bytes());
                    bytes.extend_from_slice(&length.to_le_bytes());
                    Ok(bytes)
                }
                None => {
                    Err("write `{inline:OFFSET,length=N}` with values from 0 to 65535".to_string())
                }
            }
        }
        _ if !field && matches!(name, "inline" | "variable" | "ligature") => Err(not_here()),
        _ => Err(format!("unknown text token `{text}`")),
    }
}
