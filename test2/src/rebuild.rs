//! Reports the result of rebuilding stock program units.
//!
//! A rebuild decompiles a stock unit, parses the source again, compiles it,
//! and compares the bytes with the stock unit. Each unit ends in one of
//! three states: identical bytes, a documented normalization of
//! `doc/languages/LOWERING.md`, or a failure.

use std::fmt::Write;

/// Describes the result of rebuilding one unit.
pub enum Outcome {
    /// The rebuilt bytes equal the stock bytes.
    Identical,
    /// The bytes differ only by a documented normalization.
    Normalized(String),
    /// The unit did not rebuild; the text says why.
    Failed(String),
}

/// Collects the outcomes of a rebuild run.
#[derive(Default)]
pub struct Report {
    /// Unit names and their outcomes, in rebuild order.
    pub units: Vec<(String, Outcome)>,
}

impl Report {
    /// Returns whether no unit failed.
    pub fn passed(&self) -> bool {
        !self
            .units
            .iter()
            .any(|(_, outcome)| matches!(outcome, Outcome::Failed(_)))
    }

    /// Returns the report as text: a summary line, then the normalized and failed units.
    pub fn render(&self) -> String {
        let count = |state: fn(&Outcome) -> bool| {
            self.units
                .iter()
                .filter(|(_, outcome)| state(outcome))
                .count()
        };
        let mut out = String::new();
        let _ = writeln!(
            out,
            "{} units: {} identical, {} normalized, {} failed",
            self.units.len(),
            count(|outcome| matches!(outcome, Outcome::Identical)),
            count(|outcome| matches!(outcome, Outcome::Normalized(_))),
            count(|outcome| matches!(outcome, Outcome::Failed(_)))
        );
        for (name, outcome) in &self.units {
            match outcome {
                Outcome::Identical => {}
                Outcome::Normalized(note) => {
                    let _ = writeln!(out, "normalized {name}: {note}");
                }
                Outcome::Failed(reason) => {
                    let _ = writeln!(out, "failed {name}: {reason}");
                }
            }
        }
        out
    }
}

/// Returns the offset of the first byte where two units differ, or `None` when they are equal.
pub fn first_difference(stock: &[u8], rebuilt: &[u8]) -> Option<usize> {
    if stock == rebuilt {
        return None;
    }
    Some(
        stock
            .iter()
            .zip(rebuilt)
            .position(|(a, b)| a != b)
            .unwrap_or(stock.len().min(rebuilt.len())),
    )
}
