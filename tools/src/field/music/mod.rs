//! Lists and changes field AKAO song identifiers.
//!
//! The tool resolves field IDs through `maplist`, resolves song names through
//! `music.idx`, and rebuilds `flevel.lgp` before replacing the installed archive.

mod tool;

use crate::data::DataPath;

use anyhow::{anyhow, bail, Result};
use clap::Args;

/// Selects the field-music operation.
#[derive(Args)]
pub struct Options {
    /// Lists song identifiers and names from `music.idx`.
    #[arg(long, conflicts_with_all = ["field", "set"])]
    list: bool,
    /// Lists AKAO references for a field name or numeric `maplist` ID.
    #[arg(long, required_unless_present = "list")]
    field: Option<String>,
    /// Replaces an AKAO entry using `<index> <song ID>`.
    #[arg(long, num_args = 2, value_names = ["INDEX", "SONG_ID"], requires = "field")]
    set: Option<Vec<u16>>,
}

/// Runs the selected operation on the archive below the data path.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    if args.list {
        return tool::list_songs(&data.data_path);
    }

    let field = args
        .field
        .as_deref()
        .ok_or_else(|| anyhow!("--field is required unless --list is used"))?;
    match args.set.as_deref() {
        None => tool::list_field(&data.data_path, field),
        Some([index, song_id]) => {
            tool::set_song(&data.data_path, field, usize::from(*index), *song_id)
        }
        Some(_) => bail!("--set requires exactly an AKAO index and song ID"),
    }
}
