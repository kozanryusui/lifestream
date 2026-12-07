//! Compatibility results retain parser errors and deterministic summary ordering.

use anyhow::{bail, Error, Result};
use std::collections::BTreeMap;

/// Describes whether a file was checked and accepted by its selected parser.
pub(super) enum CheckOutcome {
    /// The selected parser accepted the file.
    Passed,
    /// The selected parser rejected the file.
    Failed(
        /// Parser or file-access error owned by the report.
        Error,
    ),
    /// No parser was selected, or an unused maplist destination was absent.
    Skipped,
}

/// Collects file outcomes until the scan has finished.
#[derive(Default)]
pub(super) struct Report {
    /// Checked and skipped files ordered by virtual path.
    files: BTreeMap<String, (String, CheckOutcome)>,
}

impl Report {
    /// Records a virtual path and its format category for the final report.
    pub(super) fn record(&mut self, category: &str, path: &str, outcome: CheckOutcome) {
        self.files
            .insert(path.to_owned(), (category.to_owned(), outcome));
    }

    /// Prints deterministic totals and rejects scans with failures or no successful checks.
    pub(super) fn finish(self, filenames: bool) -> Result<()> {
        let mut passed = BTreeMap::<String, usize>::new();
        let mut failed = BTreeMap::<String, usize>::new();
        let mut skipped = BTreeMap::<String, usize>::new();
        for (path, (category, outcome)) in self.files {
            let (totals, label) = match outcome {
                CheckOutcome::Passed => (&mut passed, "PASS"),
                CheckOutcome::Failed(error) => {
                    eprintln!("FAIL {path}: {error:#}");
                    (&mut failed, "FAIL")
                }
                CheckOutcome::Skipped => (&mut skipped, "SKIP"),
            };
            *totals.entry(category).or_default() += 1;
            if filenames {
                println!("{label} {path}");
            }
        }
        println!("Success: {passed:?}");
        println!("Fails: {failed:?}");
        println!("Skipped: {skipped:?}");
        let failures: usize = failed.values().sum();
        if failures != 0 {
            bail!("{failures} selected compatibility checks failed");
        }
        if passed.is_empty() {
            bail!("no selected files were checked");
        }
        Ok(())
    }
}
