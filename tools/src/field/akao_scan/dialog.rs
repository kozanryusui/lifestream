//! Determines dialog boundaries without treating control operands as terminators.
//!
//! The scan stops before the first AKAO block. A malformed table or unterminated
//! string produces an unknown end instead of borrowing bytes from a block.

use super::layout::{classify_bytes, read_u16, ByteClass};

use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;

/// Records a dialog table boundary and its relation to the first AKAO block.
#[derive(Serialize)]
pub(super) struct DialogLayout {
    /// Classification of the table as valid, absent, or unknown.
    pub status: String,
    /// Reason the end cannot be established for an unknown table.
    pub reason: Option<String>,
    /// Section-relative dialog table byte offset.
    pub offset: Option<usize>,
    /// Count word before the stock 256-entry convention is applied.
    pub raw_count: Option<u16>,
    /// Number of entries after the stock 256-entry convention is applied.
    pub count: Option<usize>,
    /// Byte offset following all terminated dialog strings and the offset table.
    pub end: Option<usize>,
    /// First AKAO pointer minus the established dialog end, in bytes.
    pub gap_to_first_block: Option<i64>,
    /// Byte contents between the established dialog end and first AKAO pointer.
    pub gap: Option<ByteClass>,
}

/// Reads bounded dialog metadata and preserves unknown boundaries explicitly.
pub(super) fn scan(section: &[u8], first_block: Option<usize>) -> DialogLayout {
    let mut report = DialogLayout {
        status: "unknown".to_owned(),
        reason: None,
        offset: None,
        raw_count: None,
        count: None,
        end: None,
        gap_to_first_block: None,
        gap: None,
    };
    match read_u16(section, 4) {
        Ok(0) => {
            report.status = "absent".to_owned();
            return report;
        }
        Ok(offset) => report.offset = Some(usize::from(offset)),
        Err(error) => {
            report.reason = Some(error.to_string());
            return report;
        }
    }
    match read_table(section, first_block, &mut report) {
        Ok(end) => {
            report.status = "valid".to_owned();
            report.end = Some(end);
            if let Some(first) = first_block {
                // Both offsets are bounded by the same in-memory section.
                if let (Ok(first_signed), Ok(end_signed)) =
                    (i64::try_from(first), i64::try_from(end))
                {
                    report.gap_to_first_block = Some(first_signed - end_signed);
                }
                report.gap = section.get(end..first).map(classify_bytes);
            }
        }
        Err(error) => report.reason = Some(format!("{error:#}")),
    }
    report
}

/// Establishes the last terminated dialog byte before the first AKAO block.
fn read_table(
    section: &[u8],
    first_block: Option<usize>,
    report: &mut DialogLayout,
) -> Result<usize> {
    let offset = report.offset.context("missing dialog offset")?;
    let limit = first_block.unwrap_or(section.len());
    ensure!(
        offset < limit,
        "dialog table starts at or after the first AKAO pointer"
    );
    let bounded = section
        .get(..limit)
        .context("dialog boundary exceeds section")?;
    let raw_count = read_u16(bounded, offset)?;
    report.raw_count = Some(raw_count);
    let count = if raw_count == 0 && read_u16(bounded, offset + 2).ok() == Some(0x0202) {
        256
    } else {
        usize::from(raw_count)
    };
    report.count = Some(count);
    let table_length = 2 + count * 2;
    let table_end = offset
        .checked_add(table_length)
        .context("dialog table overflow")?;
    ensure!(
        table_end <= bounded.len(),
        "dialog offset table crosses its boundary"
    );
    if count > 0 {
        ensure!(
            usize::from(read_u16(bounded, offset + 2)?) == table_length,
            "first dialog offset disagrees with count"
        );
    }
    let mut end = table_end;
    for index in 0..count {
        let relative = usize::from(read_u16(bounded, offset + 2 + index * 2)?);
        ensure!(
            relative >= table_length,
            "dialog {index} points inside its offset table"
        );
        let start = offset
            .checked_add(relative)
            .context("dialog string offset overflow")?;
        let mut position = start;
        loop {
            let byte = *bounded
                .get(position)
                .with_context(|| format!("dialog {index} has no terminator before its boundary"))?;
            let width = match byte {
                0xff => {
                    end = end.max(position + 1);
                    break;
                }
                0xfa..=0xfd => 2,
                0xfe => match bounded.get(position + 1) {
                    Some(0xdd) => 4,
                    Some(0xe2) => 6,
                    Some(_) => 2,
                    None => bail!("dialog {index} has a truncated control"),
                },
                _ => 1,
            };
            let next = position
                .checked_add(width)
                .context("dialog cursor overflow")?;
            ensure!(
                next <= bounded.len(),
                "dialog {index} has a truncated operand"
            );
            position = next;
        }
    }
    Ok(end)
}
