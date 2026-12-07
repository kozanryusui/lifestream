//! Decodes hexadecimal LMD word arrays into binary resource bytes.
//!
//! The mesh reader selects this decoder for brace-delimited text. Each word
//! contributes four little-endian bytes before binary geometry parsing.

use anyhow::{anyhow, Result};
use nom::bytes::complete::tag_no_case;
use nom::character::complete::{char, hex_digit1, multispace0};
use nom::combinator::{all_consuming, map_res, opt};
use nom::multi::separated_list1;
use nom::sequence::{delimited, preceded, terminated};
use nom::{IResult, Parser};

/// Converts brace-delimited hexadecimal words to little-endian bytes.
pub(super) fn decode(source: &[u8]) -> Result<Vec<u8>> {
    let source = std::str::from_utf8(source)?;
    let (_, words) = all_consuming(delimited(
        multispace0,
        terminated(
            delimited(
                char('{'),
                terminated(
                    separated_list1(delimited(multispace0, char(','), multispace0), word),
                    (multispace0, opt(char(',')), multispace0),
                ),
                char('}'),
            ),
            (multispace0, opt(char(';'))),
        ),
        multispace0,
    ))
    .parse(source)
    .map_err(|error| anyhow!("invalid LMD word array: {error}"))?;
    Ok(words.into_iter().flat_map(u32::to_le_bytes).collect())
}

/// Reads a hexadecimal word surrounded by whitespace.
fn word(input: &str) -> IResult<&str, u32> {
    delimited(
        multispace0,
        map_res(preceded(tag_no_case("0x"), hex_digit1), |digits| {
            u32::from_str_radix(digits, 16)
        }),
        multispace0,
    )
    .parse(input)
}
