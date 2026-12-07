//! Prints the ending credits lines and checks the credits archive.
//!
//! The command reads `people.bin` of `cd/cr_us.lgp`, prints every line with
//! its style, CLUT row and advance, prints the scroll length and parses every
//! texture member of the archive.

use crate::data::DataPath;

use anyhow::{Context, Result};
use clap::Args;
use lifestream_formats::{
    credits::{CreditGlyph, CreditLines},
    Parsable, LGP, TEX,
};
use std::path::PathBuf;

/// Lines that scroll before the end wipe starts.
const SCROLLED_LINES: usize = 0x210;
/// Scroll speed in hi-res pixels per update.
const SCROLL_SPEED: u32 = 2;
/// Scroll updates per second.
const SCROLL_RATE: f64 = 39.0;

/// Options of the credits command.
#[derive(Args)]
pub struct Options {
    /// Credits archive; defaults to `cd/cr_us.lgp` under the data path.
    #[arg(long)]
    archive: Option<PathBuf>,
}

/// Prints the lines and parses the archive members.
pub fn run(options: Options, data: &DataPath) -> Result<()> {
    let path = options
        .archive
        .unwrap_or_else(|| data.data_path.join("cd/cr_us.lgp"));
    let lgp = LGP::from_path(&path).with_context(|| format!("cannot open {}", path.display()))?;
    let credits = CreditLines::from_bytes(&lgp.get("people.bin")?).context("people.bin")?;
    for (index, line) in credits.lines.iter().enumerate() {
        println!(
            "{index:3} {:?} clut {} advance {:2} {}",
            line.style,
            line.clut,
            line.advance,
            text(&line.glyphs)
        );
    }
    let distance: u32 = credits
        .lines
        .iter()
        .take(SCROLLED_LINES)
        .map(|line| u32::from(line.advance))
        .sum();
    let updates = distance / SCROLL_SPEED;
    println!(
        "{} lines, scroll of {distance} hi-res pixels in {updates} updates ({:.1} s)",
        credits.lines.len(),
        f64::from(updates) / SCROLL_RATE
    );
    let mut parsed = 0;
    for member in lgp.file_list() {
        if !member.ends_with(".tex") {
            continue;
        }
        let tex = TEX::from_bytes(&lgp.get(member)?)
            .with_context(|| format!("member {member} does not parse"))?;
        println!("{member}: {} by {} pixels", tex.width, tex.height);
        parsed += 1;
    }
    println!("parsed {parsed} texture members");
    Ok(())
}

/// Returns a line as text; cells other than letters, punctuation and the
/// space print as their number.
fn text(glyphs: &[CreditGlyph]) -> String {
    glyphs
        .iter()
        .map(|glyph| match glyph {
            CreditGlyph::Cell(cell @ 0..=25) => char::from(b'A' + cell).to_string(),
            CreditGlyph::Cell(0x1d) => ",".to_string(),
            CreditGlyph::Cell(0x1e) => ".".to_string(),
            CreditGlyph::Cell(0x1f) => "&".to_string(),
            CreditGlyph::Cell(0x2f) => " ".to_string(),
            CreditGlyph::Cell(cell) => format!("{{{cell}}}"),
            CreditGlyph::Center => " | ".to_string(),
        })
        .collect()
}
