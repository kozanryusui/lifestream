//! Names saved memory and places it in the catalog or in its owners.
//!
//! Saved memory is the five 256-byte banks `bank1` to `bank5`. All languages
//! share it, so its names live in two places (see `doc/languages/COMMON.md`):
//!
//! | Declared in | Memory |
//! | --- | --- |
//! | `definitions.def` of the catalog | Memory that more than one owner uses |
//! | The `definitions` file of an owner | Memory that only that owner uses |
//!
//! `test2` reads the catalog declarations, [`SavedNames`] resolves
//! names, and [`check_overlaps`] reports declarations that share bits
//! (`L023`). On the decompiler side, [`Placement`] collects the saved bytes
//! of every owner and decides which of them the catalog declares.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::declaration::{Declaration, Place};

use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// Identifies a byte of saved memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SavedByte {
    /// Bank number, 1 to 5.
    pub bank: u8,
    /// Byte offset in the bank.
    pub offset: u8,
}

impl SavedByte {
    /// Returns the byte of a saved byte index: 0 is `bank1[0]`, 0x4FF is `bank5[255]`.
    ///
    /// Returns `None` for an index above 0x4FF.
    pub fn from_index(index: u32) -> Option<Self> {
        let bank = u8::try_from(index / 256 + 1)
            .ok()
            .filter(|bank| *bank <= 5)?;
        Some(Self {
            bank,
            offset: (index % 256) as u8,
        })
    }

    /// Returns the saved byte index, 0 to 0x4FF.
    pub fn index(&self) -> u32 {
        u32::from(self.bank - 1) * 256 + u32::from(self.offset)
    }

    /// Returns the bank of an area name `bank1` to `bank5`.
    pub fn bank(area: &str) -> Option<u8> {
        area.strip_prefix("bank")
            .and_then(|digit| digit.parse::<u8>().ok())
            .filter(|bank| (1..=5).contains(bank))
    }

    /// Returns the generated name of the byte as a whole `u8` variable, such as `bank1_84`.
    pub fn generated_name(&self) -> String {
        format!("bank{}_{}", self.bank, self.offset)
    }
}

/// Lists the types of saved variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedType {
    /// `u8` that covers its first byte.
    U8,
    /// `u16`, low byte first.
    U16,
    /// `i16`, low byte first.
    I16,
}

/// Describes the memory that a saved name covers.
#[derive(Clone, Debug)]
pub enum SavedSymbol {
    /// Typed variable that starts at a saved byte.
    Variable {
        /// First byte.
        at: SavedByte,
        /// Type; 16-bit types also cover the next byte.
        kind: SavedType,
    },
    /// A bit of a byte.
    Flag {
        /// The byte.
        at: SavedByte,
        /// Bit number, 0 to 7.
        bit: u8,
    },
}

impl SavedSymbol {
    /// Returns the covered bits as saved bit indexes: byte index × 8 + bit.
    fn bits(&self) -> std::ops::Range<u32> {
        match self {
            Self::Variable { at, kind } => {
                let start = at.index() * 8;
                let length = match kind {
                    SavedType::U8 => 8,
                    SavedType::U16 | SavedType::I16 => 16,
                };
                start..start + length
            }
            Self::Flag { at, bit } => {
                let index = at.index() * 8 + u32::from(*bit);
                index..index + 1
            }
        }
    }
}

/// Describes a saved memory declaration and where it is.
#[derive(Clone, Debug)]
pub struct SavedDeclaration {
    /// Declared name.
    pub name: String,
    /// Covered memory.
    pub symbol: SavedSymbol,
    /// Whether the declaration is part of another one: an `alias` or a flag of a variable.
    pub part: bool,
    /// Path of the declaring file.
    pub path: PathBuf,
    /// Byte range of the declaration line.
    pub span: Span,
}

/// Holds saved memory names.
#[derive(Default)]
pub struct SavedNames {
    /// Declarations by name.
    pub declarations: BTreeMap<String, SavedDeclaration>,
}

impl SavedNames {
    /// Adds a `.var` or `.flag` declaration of saved memory.
    ///
    /// Returns `Ok(false)` when the declaration does not place saved memory,
    /// so that the language can interpret it. A flag of a variable must name
    /// a variable of `self` or of `outer`.
    pub fn add(
        &mut self,
        declaration: &Declaration,
        path: &Path,
        outer: Option<&SavedNames>,
    ) -> Result<bool, Diagnostic> {
        let error =
            |message: String| Diagnostic::error(Code::Memory, declaration.span.clone(), message);
        let symbol = match (declaration.keyword.as_str(), &declaration.place) {
            ("var", Some(Place::Indexed { area, index })) => {
                let Some(bank) = SavedByte::bank(area) else {
                    return Ok(false);
                };
                let offset = u8::try_from(*index)
                    .map_err(|_| error(format!("`{area}` has bytes 0 to 255, not {index}")))?;
                let kind = match declaration.width.as_deref() {
                    Some("u8") => SavedType::U8,
                    Some("u16") => SavedType::U16,
                    Some("i16") => SavedType::I16,
                    _ => {
                        return Err(error(
                            "saved variables are `u8`, `u16`, or `i16`".to_string(),
                        ))
                    }
                };
                if kind != SavedType::U8 && offset == 255 {
                    return Err(Diagnostic::error(
                        Code::Represent,
                        declaration.span.clone(),
                        "a 16-bit variable cannot start at byte 255 of a bank",
                    ));
                }
                SavedSymbol::Variable {
                    at: SavedByte { bank, offset },
                    kind,
                }
            }
            ("flag", Some(place)) => {
                let bit = declaration
                    .bit
                    .and_then(|bit| u8::try_from(bit).ok())
                    .filter(|bit| *bit < 8)
                    .ok_or_else(|| error("a flag needs `bit` 0 to 7".to_string()))?;
                let at = match place {
                    Place::Indexed { area, index } => {
                        let Some(bank) = SavedByte::bank(area) else {
                            return Ok(false);
                        };
                        let offset = u8::try_from(*index).map_err(|_| {
                            error(format!("`{area}` has bytes 0 to 255, not {index}"))
                        })?;
                        SavedByte { bank, offset }
                    }
                    Place::Parts(_) => return Ok(false),
                    Place::Name(name) => {
                        let found = self
                            .declarations
                            .get(name)
                            .or_else(|| outer.and_then(|outer| outer.declarations.get(name)));
                        match found.map(|found| &found.symbol) {
                            Some(SavedSymbol::Variable { at, .. }) => *at,
                            Some(SavedSymbol::Flag { .. }) => {
                                return Err(error(format!("`{name}` is a flag, not a variable")))
                            }
                            None => return Ok(false),
                        }
                    }
                };
                SavedSymbol::Flag { at, bit }
            }
            _ => return Ok(false),
        };
        let part = declaration.alias.is_some() || matches!(declaration.place, Some(Place::Name(_)));
        if self.declarations.contains_key(&declaration.name)
            || outer.is_some_and(|outer| outer.declarations.contains_key(&declaration.name))
        {
            return Err(Diagnostic::error(
                Code::Name,
                declaration.span.clone(),
                format!("`{}` is declared twice", declaration.name),
            ));
        }
        self.declarations.insert(
            declaration.name.clone(),
            SavedDeclaration {
                name: declaration.name.clone(),
                symbol,
                part,
                path: path.to_path_buf(),
                span: declaration.span.clone(),
            },
        );
        Ok(true)
    }
}

/// Returns an `L023` warning for each declaration that shares bits with an earlier one.
///
/// Declarations that are part of another one do not overlap it. Each
/// warning comes with the path of the file that has the later declaration.
pub fn check_overlaps(declarations: &[&SavedDeclaration]) -> Vec<(PathBuf, Diagnostic)> {
    let mut warnings = Vec::new();
    for (position, later) in declarations.iter().enumerate() {
        if later.part {
            continue;
        }
        let bits = later.symbol.bits();
        let earlier = declarations.iter().take(position).find(|earlier| {
            let other = earlier.symbol.bits();
            !earlier.part && bits.start < other.end && other.start < bits.end
        });
        if let Some(earlier) = earlier {
            warnings.push((
                later.path.clone(),
                Diagnostic::warning(
                    Code::Overlap,
                    later.span.clone(),
                    format!(
                        "`{}` shares bits with `{}` of {}; mark intended overlap with `alias` or a flag of the variable",
                        later.name,
                        earlier.name,
                        earlier.path.display()
                    ),
                ),
            ));
        }
    }
    warnings
}

/// Identifies a decompiled saved variable: its first byte and whether it is 16 bits wide.
type UseKey = (SavedByte, bool);

/// Describes how code uses a saved byte or word.
#[derive(Clone, Default)]
struct Usage {
    /// Whether code reads or writes the whole value, not only single bits.
    whole: bool,
    /// Whether a signed read uses the word.
    signed: bool,
    /// Whether an unsigned read uses the word.
    unsigned: bool,
    /// Bits 0 to 7 that code reads or writes alone.
    bits: BTreeSet<u8>,
}

/// Returns the generated name of a saved variable, such as `bank1_84` or `bank4_0w`.
///
/// A word that a signed use reads is `<byte>w` (`i16`); a word that an
/// unsigned comparison reads is `<byte>u` (`u16`).
fn variable_name(key: &UseKey) -> String {
    match key.1 {
        true => format!("{}w", key.0.generated_name()),
        false => key.0.generated_name(),
    }
}

/// Returns the declaration lines of a variable that code uses as a whole.
///
/// A word gets an `i16` declaration for its signed uses and a `u16`
/// declaration for its unsigned uses; with both, the `u16` name is an
/// `alias` of the `i16` name. With `byte_alias`, the first word declaration
/// is an `alias` of the byte declaration at the same address.
fn whole_lines(key: &UseKey, usage: &Usage, location: &str, byte_alias: bool) -> Vec<String> {
    let name = variable_name(key);
    if !key.1 {
        return vec![format!(".var {name}: u8 at {location}")];
    }
    let unsigned = format!("{}u", key.0.generated_name());
    let alias = match byte_alias {
        true => format!(" alias {}", variable_name(&(key.0, false))),
        false => String::new(),
    };
    match (usage.signed, usage.unsigned) {
        (true, true) => vec![
            format!(".var {name}: i16 at {location}{alias}"),
            format!(".var {unsigned}: u16 at {location} alias {name}"),
        ],
        (false, true) => vec![format!(".var {unsigned}: u16 at {location}{alias}")],
        _ => vec![format!(".var {name}: i16 at {location}{alias}")],
    }
}

/// Returns the generated name of a flag of a variable.
fn flag_name(variable: &str, bit: u8) -> String {
    format!("{variable}_bit{bit}")
}

/// Collects the saved memory that a decompiled owner uses.
#[derive(Default)]
pub struct SavedUses {
    /// Uses by variable.
    uses: BTreeMap<UseKey, Usage>,
}

impl SavedUses {
    /// Records a whole-value use and returns the variable name.
    ///
    /// `signed` marks a 16-bit read as signed; byte reads ignore it.
    pub fn variable(&mut self, byte: SavedByte, word: bool, signed: bool) -> String {
        let name = match (word, signed) {
            (true, false) => format!("{}u", byte.generated_name()),
            _ => variable_name(&(byte, word)),
        };
        let key = (byte, word);
        let usage = self.uses.entry(key).or_default();
        usage.whole = true;
        if word {
            match signed {
                true => usage.signed = true,
                false => usage.unsigned = true,
            }
        }
        name
    }

    /// Records a use of bit `bit` of a byte and returns the flag name.
    pub fn flag(&mut self, byte: SavedByte, bit: u8) -> String {
        let key = (byte, false);
        let name = flag_name(&variable_name(&key), bit);
        self.uses.entry(key).or_default().bits.insert(bit);
        name
    }
}

/// Records the owners that use a saved variable.
struct Entry {
    /// Use merged over all owners.
    usage: Usage,
    /// Owners that use any part of the variable.
    users: Vec<String>,
    /// Owners that use the whole value.
    whole_users: Vec<String>,
    /// Owners that use each flag bit.
    bit_users: BTreeMap<u8, Vec<String>>,
}

/// Collects the saved memory of all decompiled owners and places it.
///
/// Memory that more than one owner uses goes to the catalog; the rest stays
/// in its owner's `definitions` file. A variable that any owner uses as a
/// whole moves with all its flags. The bits of a byte that every owner uses
/// only bit by bit move one flag at a time.
#[derive(Default)]
pub struct Placement {
    /// Entries by variable, with owner names in the order added.
    entries: BTreeMap<UseKey, Entry>,
}

impl Placement {
    /// Adds the saved memory of an owner, such as `enemy:guard_hound`.
    pub fn add(&mut self, owner: &str, uses: &SavedUses) {
        for (key, usage) in &uses.uses {
            let entry = self.entries.entry(*key).or_insert(Entry {
                usage: Usage::default(),
                users: Vec::new(),
                whole_users: Vec::new(),
                bit_users: BTreeMap::new(),
            });
            entry.usage.whole |= usage.whole;
            entry.usage.signed |= usage.signed;
            entry.usage.unsigned |= usage.unsigned;
            entry.users.push(owner.to_string());
            if usage.whole {
                entry.whole_users.push(owner.to_string());
            }
            for bit in &usage.bits {
                entry.usage.bits.insert(*bit);
                entry
                    .bit_users
                    .entry(*bit)
                    .or_default()
                    .push(owner.to_string());
            }
        }
    }

    /// Returns whether the catalog declares a variable as a whole.
    fn shared_whole(&self, key: &UseKey) -> bool {
        self.entries
            .get(key)
            .is_some_and(|entry| entry.usage.whole && entry.users.len() > 1)
    }

    /// Returns whether the catalog declares a flag of a byte that no owner uses as a whole.
    fn shared_flag(&self, key: &UseKey, bit: u8) -> bool {
        self.entries.get(key).is_some_and(|entry| {
            !entry.usage.whole
                && entry
                    .bit_users
                    .get(&bit)
                    .is_some_and(|users| users.len() > 1)
        })
    }

    /// Returns the declarations of the memory of an owner that the catalog does not declare.
    ///
    /// The type of a variable comes from the uses of all owners.
    pub fn owner_declarations(&self, uses: &SavedUses) -> String {
        let mut out = String::new();
        for (key, usage) in &uses.uses {
            if self.shared_whole(key) {
                continue;
            }
            let merged = self.entries.get(key).map_or(usage, |entry| &entry.usage);
            let name = variable_name(key);
            let location = format!("bank{}[{}]", key.0.bank, key.0.offset);
            if usage.whole {
                // A word that starts at a byte that is declared as a whole is an alias of it.
                let byte = (key.0, false);
                let byte_alias = key.1
                    && (uses.uses.get(&byte).is_some_and(|usage| usage.whole)
                        || self.shared_whole(&byte));
                for line in whole_lines(key, merged, &location, byte_alias) {
                    let _ = writeln!(out, "{line}");
                }
            }
            for bit in &usage.bits {
                if self.shared_flag(key, *bit) {
                    continue;
                }
                let storage = match usage.whole {
                    true => &name,
                    false => &location,
                };
                let _ = writeln!(
                    out,
                    ".flag {} at {storage} bit {bit}",
                    flag_name(&name, *bit)
                );
            }
        }
        out
    }

    /// Returns the text of `definitions.def` with the shared memory.
    ///
    /// A comment before each declaration lists the owners that use the
    /// variable or flag, wrapped at 80 columns.
    pub fn render_catalog(&self) -> String {
        let mut out = String::from(".language definitions 1\n");
        for (key, entry) in &self.entries {
            let name = variable_name(key);
            let location = format!("bank{}[{}]", key.0.bank, key.0.offset);
            if self.shared_whole(key) {
                out.push('\n');
                push_users(&mut out, &entry.whole_users);
                let byte_alias = key.1 && self.shared_whole(&(key.0, false));
                for line in whole_lines(key, &entry.usage, &location, byte_alias) {
                    let _ = writeln!(out, "{line}");
                }
                for bit in &entry.usage.bits {
                    let _ = writeln!(out, ".flag {} at {name} bit {bit}", flag_name(&name, *bit));
                }
                continue;
            }
            for (bit, users) in &entry.bit_users {
                if self.shared_flag(key, *bit) {
                    out.push('\n');
                    push_users(&mut out, users);
                    let _ = writeln!(
                        out,
                        ".flag {} at {location} bit {bit}",
                        flag_name(&name, *bit)
                    );
                }
            }
        }
        out
    }
}

/// Holds the `definitions` file of a decompiled owner until the placement of saved memory is known.
pub struct PendingDefinitions {
    /// Path of the file.
    pub path: PathBuf,
    /// Text before the saved memory: the header and the other declarations.
    pub prefix: String,
    /// Saved memory of the owner.
    pub uses: SavedUses,
}

impl PendingDefinitions {
    /// Writes the file with the saved memory that the catalog does not declare.
    ///
    /// Writes nothing when the file would hold the header only.
    pub fn write(&self, placement: &Placement) -> Result<()> {
        let saved = placement.owner_declarations(&self.uses);
        let mut text = self.prefix.clone();
        if !saved.is_empty() {
            text.push('\n');
            text.push_str(&saved);
        }
        if text.lines().filter(|line| !line.trim().is_empty()).count() > 1 {
            fs::write(&self.path, text)
                .with_context(|| format!("writing {}", self.path.display()))?;
        }
        Ok(())
    }
}

/// Appends a `# users (N):` comment that lists owner names, wrapped at 80 columns.
fn push_users(out: &mut String, users: &[String]) {
    let mut line = format!("# users ({}):", users.len());
    for user in users {
        if line.len() + user.len() + 1 > 80 {
            let _ = writeln!(out, "{line}");
            line = String::from("#  ");
        }
        line.push(' ');
        line.push_str(user);
    }
    let _ = writeln!(out, "{line}");
}
