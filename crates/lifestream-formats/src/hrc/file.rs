//! Lossless text layer of HRC skeleton files.
//!
//! [`SkeletonFile`] keeps the header values, every joint record with the
//! exact decimal spelling of its length, the comment lines, and the
//! [`TextLayout`]. Writing it reproduces the file byte for byte. Reading
//! rejects layouts the writer cannot reproduce, such as indentation or blank
//! lines outside the place before each joint record.
//!
//! Layout: `:HEADER_BLOCK n`, `:SKELETON name`, `:BONES n`, then per joint a
//! blank line and four lines: name, parent, length, and the RSD count with the
//! RSD names. Field files end the part line with a space only when the count
//! is zero (`0 `); some other archives also end positive counts with a space
//! or write `0` without one, so each record keeps its trailing space.

use crate::common::lines::{join_lines, split_lines, TextLayout};

use anyhow::{anyhow, bail, ensure, Context, Result};
use nom::bytes::complete::{tag, take_while1};
use nom::character::complete::{char, digit1, u32 as decimal};
use nom::combinator::{all_consuming, opt, recognize};
use nom::multi::many0;
use nom::sequence::{preceded, separated_pair};
use nom::{IResult, Parser};

/// Skeleton file with its exact text layout.
#[derive(Debug, Clone)]
pub struct SkeletonFile {
    /// Value of the `:HEADER_BLOCK` line.
    pub header_blocks: u32,
    /// Skeleton name of the `:SKELETON` line.
    pub name: String,
    /// Declared bone count of the `:BONES` line; zero-bone skeletons still have a `null` record.
    pub declared_bones: u32,
    /// Joint records in file order.
    pub joints: Vec<JointRecord>,
    /// Blank lines after the last joint record; 0 in field files.
    pub trailing_blank_lines: u32,
    /// Line ending and final line ending.
    pub layout: TextLayout,
}

/// Joint record of a skeleton file.
#[derive(Debug, Clone)]
pub struct JointRecord {
    /// Joint name.
    pub name: String,
    /// Parent joint name; `root` is the implicit root.
    pub parent: String,
    /// Length in model units, as the decimal text of the file.
    pub length: String,
    /// RSD names attached to the joint.
    pub parts: Vec<String>,
    /// Whether the part line ends with a space.
    pub trailing_space: bool,
    /// Comment lines, including `#`, before the name, parent, length, and part lines.
    pub comments: [Vec<String>; 4],
}

/// Returns the decimal text of a joint length: digits, a dot, and digits.
fn length_text(input: &str) -> IResult<&str, &str> {
    recognize(separated_pair(digit1, char('.'), digit1)).parse(input)
}

/// Returns the RSD count, the names, and the trailing space of a part line.
///
/// Words are separated by single spaces; a single space can end the line.
fn part_line(input: &str) -> IResult<&str, (u32, Vec<&str>, bool)> {
    let (input, count) = decimal(input)?;
    let (input, names) = many0(preceded(
        char(' '),
        take_while1(|c: char| !c.is_whitespace()),
    ))
    .parse(input)?;
    let (input, trailing) = opt(char(' ')).parse(input)?;
    Ok((input, (count, names, trailing.is_some())))
}

/// Returns the value of a header line `key value`.
fn header<'a>(line: &'a str, key: &str) -> Result<&'a str> {
    let parsed: IResult<&str, &str> = all_consuming(preceded(
        (tag(key), tag(" ")),
        take_while1(|c: char| !c.is_whitespace()),
    ))
    .parse(line);
    parsed
        .map(|(_, value)| value)
        .map_err(|_| anyhow!("HRC line `{line}` is not `{key} <value>`"))
}

/// Returns whether a line is a single whitespace-free word.
fn is_word(line: &str) -> bool {
    !line.is_empty() && !line.contains(char::is_whitespace)
}

impl SkeletonFile {
    /// Reads a skeleton file.
    pub fn parse(source: &str) -> Result<Self> {
        let (lines, layout) = split_lines(source)?;
        let mut lines = lines.into_iter();
        let mut next = |what: &str| {
            lines
                .next()
                .with_context(|| format!("HRC ends before {what}"))
        };
        let header_blocks = header(next(":HEADER_BLOCK")?, ":HEADER_BLOCK")?
            .parse()
            .context("invalid :HEADER_BLOCK count")?;
        let name = header(next(":SKELETON")?, ":SKELETON")?.to_string();
        let declared_bones = header(next(":BONES")?, ":BONES")?
            .parse()
            .context("invalid :BONES count")?;
        let rest: Vec<&str> = lines.collect();
        let mut joints = Vec::new();
        let mut index = 0;
        let mut trailing_blank_lines = 0;
        while index < rest.len() {
            // Blank lines that only reach the end of the file follow the last record.
            let tail = rest.get(index..).unwrap_or_default();
            if !joints.is_empty() && tail.iter().all(|line| line.is_empty()) {
                trailing_blank_lines = u32::try_from(tail.len())?;
                break;
            }
            ensure!(
                rest.get(index).is_some_and(|line| line.is_empty()),
                "HRC joint record {} does not start with a blank line",
                joints.len()
            );
            index += 1;
            let mut comments: [Vec<String>; 4] = Default::default();
            let mut fields = Vec::with_capacity(4);
            for slot in &mut comments {
                while let Some(line) = rest.get(index).filter(|line| line.starts_with('#')) {
                    slot.push((*line).to_string());
                    index += 1;
                }
                let line = rest.get(index).context("HRC ends inside a joint record")?;
                fields.push(*line);
                index += 1;
            }
            let [name, parent, length, parts] = fields.as_slice() else {
                bail!("HRC joint record needs four lines");
            };
            ensure!(
                is_word(name) && is_word(parent),
                "HRC joint names must be single words"
            );
            let parsed: IResult<&str, &str> = all_consuming(length_text).parse(length);
            parsed.map_err(|_| anyhow!("HRC length `{length}` is not an unsigned decimal"))?;
            let parsed: IResult<&str, (u32, Vec<&str>, bool)> =
                all_consuming(part_line).parse(parts);
            let (_, (count, names, trailing_space)) =
                parsed.map_err(|_| anyhow!("HRC part line `{parts}` is malformed"))?;
            ensure!(
                count as usize == names.len(),
                "HRC part line `{parts}` counts {count} names but has {}",
                names.len()
            );
            let record = JointRecord {
                name: (*name).to_string(),
                parent: (*parent).to_string(),
                length: (*length).to_string(),
                parts: names.iter().map(|name| (*name).to_string()).collect(),
                trailing_space,
                comments,
            };
            ensure!(
                record.part_line() == *parts,
                "HRC part line `{parts}` has other spacing than the writer produces"
            );
            joints.push(record);
        }
        Ok(Self {
            header_blocks,
            name,
            declared_bones,
            joints,
            trailing_blank_lines,
            layout,
        })
    }

    /// Returns the text of the skeleton file.
    pub fn to_text(&self) -> String {
        let mut lines = vec![
            format!(":HEADER_BLOCK {}", self.header_blocks),
            format!(":SKELETON {}", self.name),
            format!(":BONES {}", self.declared_bones),
        ];
        for joint in &self.joints {
            lines.push(String::new());
            let fields = [
                joint.name.clone(),
                joint.parent.clone(),
                joint.length.clone(),
                joint.part_line(),
            ];
            for (comments, field) in joint.comments.iter().zip(fields) {
                lines.extend(comments.iter().cloned());
                lines.push(field);
            }
        }
        for _ in 0..self.trailing_blank_lines {
            lines.push(String::new());
        }
        join_lines(&lines, &self.layout)
    }
}

impl JointRecord {
    /// Returns the part line: the count, the names, and the trailing space.
    fn part_line(&self) -> String {
        let mut line = self.parts.len().to_string();
        for part in &self.parts {
            line.push(' ');
            line.push_str(part);
        }
        if self.trailing_space {
            line.push(' ');
        }
        line
    }
}
