//! Parser for model resource descriptor files (`.rsd`).
//!
//! RSD files are plain-text descriptors that bind a joint in an [`HRC`](crate::HRC)
//! skeleton to its geometry and textures. Each file contains key-value lines:
//!
//! ```text
//! @RSD940102          <- version header (ignored)
//! PLY=model.p         <- polygon geometry file
//! GRP=model.grp       <- group file (unused by this parser)
//! MAT=model.mat       <- material file (unused by this parser)
//! NTEX=2              <- number of textures
//! TEX[0]=skin.tex     <- texture by index
//! TEX[1]=eyes.tex
//! ```
//!
//! Texture indices may be sparse or unsorted — the parser normalizes them
//! into an ordered `Vec<Option<String>>` where `None` marks missing slots.
//!
//! [`ResourceFile`] is the lossless layer: it keeps every line, comment, and
//! the line endings and writes the file back byte for byte.
//!
use crate::common::lines::{join_lines, split_lines, TextLayout};
use crate::Parsable;
use anyhow::{anyhow, Result};
use log::{debug, error, trace, warn};
use nom::bytes::complete::{tag, take_while1};
use nom::character::complete::{alpha1, digit1};
use nom::combinator::{all_consuming, opt, recognize, rest};
use nom::sequence::{delimited, terminated};
use nom::{IResult, Parser};

/// RSD file with its exact text layout.
///
/// Writing it reproduces the file byte for byte. Reading rejects lines the
/// writer cannot reproduce, such as spaces around `=`.
#[derive(Debug, Clone)]
pub struct ResourceFile {
    /// Lines in file order.
    pub lines: Vec<ResourceLine>,
    /// Line ending and final line ending.
    pub layout: TextLayout,
}

/// Line of an RSD file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceLine {
    /// Version line starting with `@`, such as `@RSD940102`.
    Header(String),
    /// Comment line, including the leading `#`.
    Comment(String),
    /// Assignment `KEY=value`, such as `PLY=AAAC.PLY` or `TEX[0]=AAAD.TIM`.
    Entry {
        /// Key text before `=`, such as `NTEX` or `TEX[1]`.
        key: String,
        /// Value text after `=`.
        value: String,
    },
    /// Empty line.
    Blank,
}

/// Returns the key and value of an assignment line.
fn entry(input: &str) -> IResult<&str, (&str, &str)> {
    (
        terminated(
            recognize((alpha1, opt(delimited(tag("["), digit1, tag("]"))))),
            tag("="),
        ),
        rest,
    )
        .parse(input)
}

impl ResourceFile {
    /// Reads an RSD file.
    pub fn parse(source: &str) -> Result<Self> {
        let (texts, layout) = split_lines(source)?;
        let mut lines = Vec::with_capacity(texts.len());
        for text in texts {
            let line = if text.is_empty() {
                ResourceLine::Blank
            } else if text.starts_with('@') {
                ResourceLine::Header(text.to_string())
            } else if text.starts_with('#') {
                ResourceLine::Comment(text.to_string())
            } else {
                let parsed: IResult<&str, (&str, &str)> = all_consuming(entry).parse(text);
                let (_, (key, value)) =
                    parsed.map_err(|_| anyhow!("RSD line `{text}` is not `KEY=value`"))?;
                let checked: IResult<&str, &str> =
                    all_consuming(take_while1(|c: char| !c.is_whitespace())).parse(value);
                checked.map_err(|_| anyhow!("RSD value `{value}` contains whitespace"))?;
                ResourceLine::Entry {
                    key: key.to_string(),
                    value: value.to_string(),
                }
            };
            lines.push(line);
        }
        Ok(Self { lines, layout })
    }

    /// Returns the text of the RSD file.
    pub fn to_text(&self) -> String {
        let lines: Vec<String> = self
            .lines
            .iter()
            .map(|line| match line {
                ResourceLine::Header(text) | ResourceLine::Comment(text) => text.clone(),
                ResourceLine::Entry { key, value } => format!("{key}={value}"),
                ResourceLine::Blank => String::new(),
            })
            .collect();
        join_lines(&lines, &self.layout)
    }
}

impl Parsable for ResourceFile {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("rsd")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut source = String::new();
        reader.read_to_string(&mut source)?;
        Self::parse(&source)
    }
}

/// RSD descriptor referencing model and texture assets.
pub struct RSD {
    /// Name of the associated polygon file (`.p`), without extension.
    pub ply: String,
    /// Name of the associated material file, without extension.
    pub mat: String,
    /// Name of the associated group file, without extension.
    pub grp: String,
    /// Optional texture names in index order.
    pub texture_names: Vec<Option<String>>,
}

impl Parsable for RSD {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("rsd")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let file = ResourceFile::from_reader(reader)?;

        let mut ply: Option<String> = None;
        let mut mat: Option<String> = None;
        let mut grp: Option<String> = None;
        let mut ntex: Option<usize> = None;
        let mut tex = Vec::<(usize, String)>::new();

        fn parse_texture(input: &str) -> IResult<&str, &str> {
            all_consuming(delimited(tag("TEX["), digit1, tag("]"))).parse(input)
        }

        for line in &file.lines {
            let ResourceLine::Entry { key, value } = line else {
                continue;
            };
            if let Ok((_, index)) = parse_texture(key) {
                debug!("TEX: {0} {1}", index, value);
                tex.push((index.parse::<usize>().unwrap_or(0), value.to_lowercase()));
                continue;
            }
            match key.to_lowercase().as_str() {
                "ply" => ply = Some(value.clone()),
                "mat" => mat = Some(value.clone()),
                "grp" => grp = Some(value.clone()),
                "ntex" => ntex = Some(value.parse::<usize>().unwrap_or(0)),
                _ => warn!("Unknown assignment: {0} = {1}", key, value),
            }
        }

        if ply.is_none() || mat.is_none() || grp.is_none() || ntex.is_none() {
            error!(
                "Incomplete RSD: PLY={:?}, MAT={:?}, GRP={:?}, NTEX={:?}",
                ply, mat, grp, ntex
            );
            return Err(anyhow::Error::msg("RSD parsing error (missing field)"));
        }

        // The texture listing in the RSD file might be unsorted or have holes.
        // That probably would be a spec violation, but we don't want to take any chances.
        // Effectively, we just ignore NTEX and calculate everything ourselves.
        let tex_count = tex
            .iter()
            .max_by_key(|&(index, _)| index)
            .map(|&(index, _)| index + 1)
            .unwrap_or(0);
        let mut tex_sorted = Vec::<Option<String>>::with_capacity(tex_count);
        for i in 0..tex_count {
            let tex_name = tex
                .iter()
                .find(|&(index, _)| *index == i)
                .map(|(_, name)| name.clone());
            tex_sorted.push(tex_name);
        }

        debug!(
            "PLY = {:?}, MAT = {:?}, GRP = {:?}, NTEX = {:?}",
            ply, mat, grp, ntex
        );
        trace!("Textures: {:?}", tex_sorted);

        Ok(Self {
            ply: ply.unwrap_or("".to_string()),
            mat: mat.unwrap_or("".to_string()),
            grp: grp.unwrap_or("".to_string()),
            texture_names: tex_sorted,
        })
    }
}
