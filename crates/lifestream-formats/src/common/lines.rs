//! Splits text resources into lines and joins them back with their original layout.
//!
//! The lossless text layers of HRC and RSD files keep each line and the
//! [`TextLayout`]: the line ending and whether the last line ends with one.
//! A file must use one line ending throughout; mixed endings are rejected,
//! because the writer cannot reproduce them.

use anyhow::{anyhow, bail, Result};
use nom::bytes::complete::{tag, take_until};
use nom::combinator::rest;
use nom::{IResult, Parser};

/// Line ending and final line ending of a text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextLayout {
    /// Whether lines end with CRLF; otherwise LF.
    pub crlf: bool,
    /// Whether the last line ends with a line ending.
    pub final_newline: bool,
}

impl TextLayout {
    /// Returns the line ending text.
    fn ending(&self) -> &'static str {
        match self.crlf {
            true => "\r\n",
            false => "\n",
        }
    }
}

/// Returns the next line and the rest of the input, split at the next LF.
fn line(input: &str) -> IResult<&str, &str> {
    let (remaining, text) = take_until("\n")(input)?;
    let (remaining, _) = tag("\n")(remaining)?;
    Ok((remaining, text))
}

/// Splits `source` into lines without their endings and returns the layout.
///
/// Fails when the file mixes CRLF and LF endings.
pub fn split_lines(source: &str) -> Result<(Vec<&str>, TextLayout)> {
    let mut lines = Vec::new();
    let mut input = source;
    let mut crlf = None;
    while !input.is_empty() {
        match line(input) {
            Ok((remaining, text)) => {
                let (text, has_cr) = match text.strip_suffix('\r') {
                    Some(text) => (text, true),
                    None => (text, false),
                };
                if crlf.is_some_and(|crlf| crlf != has_cr) {
                    bail!("the text mixes CRLF and LF line endings");
                }
                crlf = Some(has_cr);
                lines.push(text);
                input = remaining;
            }
            Err(_) => {
                let parsed: IResult<&str, &str> = rest.parse(input);
                let (_, text) = parsed.map_err(|error| anyhow!("invalid text line: {error}"))?;
                if text.contains('\r') {
                    bail!("the last line contains a carriage return");
                }
                lines.push(text);
                return Ok((
                    lines,
                    TextLayout {
                        crlf: crlf.unwrap_or(true),
                        final_newline: false,
                    },
                ));
            }
        }
    }
    Ok((
        lines,
        TextLayout {
            crlf: crlf.unwrap_or(true),
            final_newline: true,
        },
    ))
}

/// Joins lines with the line ending of `layout`.
pub fn join_lines<S: AsRef<str>>(lines: &[S], layout: &TextLayout) -> String {
    let ending = layout.ending();
    let mut text = lines
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<&str>>()
        .join(ending);
    if layout.final_newline && !lines.is_empty() {
        text.push_str(ending);
    }
    text
}
