//! Encodes the seed and the options of a game as a share code.
//!
//! A share code is [`SHARE_PREFIX`] followed by URL-safe base64 without
//! padding of these bytes:
//!
//! | Bytes | Content |
//! | --- | --- |
//! | 4 | Low 32 bits of the definition version, little endian |
//! | 8 | Seed, little endian |
//! | 1 per toggle or choice, 2 per range | Each option in definition order: a toggle as 0 or 1, a choice as the index of its value, a range as its value minus the minimum, little endian |
//!
//! A code of another definition version is refused, because its options and
//! placement would differ.

use crate::definition::{Definition, OptionKind};
use crate::rule::OptionValue;

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

/// Text that every share code starts with.
pub const SHARE_PREFIX: &str = "LS1-";

/// Characters of URL-safe base64, by 6-bit value.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Returns the URL-safe base64 text of bytes, without padding.
fn encode_base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let value = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |value, (index, byte)| {
                value | u32::from(*byte) << (16 - 8 * index)
            });
        for index in 0..=chunk.len() {
            let sextet = (value >> (18 - 6 * index)) & 0x3f;
            text.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    text
}

/// Returns the bytes of URL-safe base64 text without padding.
fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut value = 0_u32;
    let mut bits = 0;
    for character in text.bytes() {
        let sextet = ALPHABET
            .iter()
            .position(|candidate| *candidate == character)
            .with_context(|| {
                format!(
                    "the character {} is no share code character",
                    char::from(character)
                )
            })?;
        value = value << 6 | u32::try_from(sextet).unwrap_or(0);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from((value >> bits) & 0xff).unwrap_or(0));
        }
    }
    Ok(bytes)
}

/// Returns the share code of a seed and its options; options without a
/// value use their default.
pub fn encode_share(
    definition: &Definition,
    seed: u64,
    options: &BTreeMap<String, OptionValue>,
) -> String {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(definition.version as u32).to_le_bytes());
    bytes.extend_from_slice(&seed.to_le_bytes());
    for option in &definition.options {
        let value = options.get(&option.key);
        match &option.kind {
            OptionKind::Toggle { default } => {
                let on = match value {
                    Some(OptionValue::Integer(number)) => *number == 1,
                    _ => *default,
                };
                bytes.push(u8::from(on));
            }
            OptionKind::Choice {
                values, default, ..
            } => {
                let text = match value {
                    Some(OptionValue::Text(text)) => text,
                    _ => default,
                };
                let index = values
                    .iter()
                    .position(|candidate| candidate == text)
                    .unwrap_or(0);
                bytes.push(u8::try_from(index).unwrap_or(0));
            }
            OptionKind::Range {
                min, max, default, ..
            } => {
                let number = match value {
                    Some(OptionValue::Integer(number)) => *number,
                    _ => *default,
                };
                let offset = u16::try_from(number.clamp(*min, *max) - min).unwrap_or(0);
                bytes.extend_from_slice(&offset.to_le_bytes());
            }
        }
    }
    format!("{SHARE_PREFIX}{}", encode_base64(&bytes))
}

/// Returns the seed and the options of a share code.
///
/// Fails for text that is no share code, a code of another definition
/// version, or a value outside its option.
pub fn decode_share(
    definition: &Definition,
    code: &str,
) -> Result<(u64, BTreeMap<String, OptionValue>)> {
    let body = code
        .trim()
        .strip_prefix(SHARE_PREFIX)
        .context("the text is no share code")?;
    let bytes = decode_base64(body)?;
    let mut rest = bytes.as_slice();
    let mut take = |count: usize| -> Result<&[u8]> {
        if rest.len() < count {
            bail!("the share code is too short");
        }
        let (head, tail) = rest.split_at(count);
        rest = tail;
        Ok(head)
    };
    let version = u32::from_le_bytes(take(4)?.try_into()?);
    if version != definition.version as u32 {
        bail!("the share code belongs to another version of the game");
    }
    let seed = u64::from_le_bytes(take(8)?.try_into()?);
    let mut options = BTreeMap::new();
    for option in &definition.options {
        let value = match &option.kind {
            OptionKind::Toggle { .. } => {
                let byte = take(1)?[0];
                if byte > 1 {
                    bail!("option {} has no value {byte}", option.key);
                }
                OptionValue::Integer(i64::from(byte))
            }
            OptionKind::Choice { values, .. } => {
                let index = usize::from(take(1)?[0]);
                OptionValue::Text(
                    values
                        .get(index)
                        .with_context(|| format!("option {} has no value {index}", option.key))?
                        .clone(),
                )
            }
            OptionKind::Range { min, max, .. } => {
                let offset = i64::from(u16::from_le_bytes(take(2)?.try_into()?));
                let number = min + offset;
                if number > *max {
                    bail!("option {} has no value {number}", option.key);
                }
                OptionValue::Integer(number)
            }
        };
        options.insert(option.key.clone(), value);
    }
    Ok((seed, options))
}
