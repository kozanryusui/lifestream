//! Reads symbols files and applies their names to a decompiled catalog.
//!
//! A symbols file maps the generated names that the decompilers write
//! (`bank1_24w`, `local_4w`, `slot3`, `L0012`, `dialog_6`) to descriptive
//! names, so that names survive a new decompile. `doc/languages/COMMON.md`
//! (symbols) describes the file. The scopes are:
//!
//! | Table | Key | Renames |
//! | --- | --- | --- |
//! | `[saved]` | `bank1_24w` | The name in every script file of the catalog |
//! | `[owner."<path>"]` | `local_4w`, `dialog_6`, `kind15`, `event12` | The name in the files below the owner folder |
//! | `[owner."<path>"]` | `<file>.slot3` | Field entry of the entity file `<file>`, and `<file>.slot3` in the owner |
//! | `[owner."<path>"]` | `<file>.L2` | Label in the file `<file>` |
//!
//! [`read`] reads and checks the files. [`apply`] runs after the decompilers
//! have written the catalog. It renames identifier tokens and the names of
//! text blocks, so comments, strings, and text bodies stay unchanged. A
//! renamed numbered entry is written as `name[N]` in its entry header. A
//! renamed world event gets an `.event` declaration in the owner's
//! `definitions.wmasm`. [`extract`] writes a symbols file from the names of
//! an edited catalog.

use crate::project::{collect, read as read_file, SCRIPT_EXTENSIONS};
use crate::syntax::is_identifier;
use crate::syntax::lexer::{lex, TokenKind};
use crate::syntax::text;

use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item};

mod extract;

pub use extract::extract;

/// Lists the words that the languages reserve for statements and blocks.
const KEYWORDS: [&str; 18] = [
    "entry",
    "text",
    "if",
    "else",
    "while",
    "loop",
    "break",
    "goto",
    "unless",
    "switch",
    "case",
    "default",
    "fallthrough",
    "not",
    "true",
    "false",
    "end",
    "return",
];

/// Lists the area prefixes of generated memory names.
const AREAS: [&str; 9] = [
    "bank1_", "bank2_", "bank3_", "bank4_", "bank5_", "temp_", "local_", "battle_", "status_",
];

/// Lists the prefixes of generated names that end in a decimal number.
const NUMBERED: [&str; 6] = ["slot", "kind", "stream", "event", "text", "dialog_"];

/// Lists the prefixes of generated entry names that the compilers accept as `name[N]`.
const ENTRIES: [&str; 3] = ["slot", "kind", "stream"];

/// Holds the names of the symbols files.
#[derive(Default)]
pub struct Symbols {
    /// New names of saved memory, by generated name.
    saved: BTreeMap<String, String>,
    /// New names of each owner, by owner folder relative to the catalog, then by key.
    owners: BTreeMap<String, BTreeMap<String, String>>,
}

impl Symbols {
    /// Returns whether the files hold no symbol.
    pub fn is_empty(&self) -> bool {
        self.saved.is_empty() && self.owners.is_empty()
    }

    /// Returns the owner folder of a catalog-relative path: the longest owner key that contains it.
    fn owner_of(&self, relative: &Path) -> Option<&str> {
        self.owners
            .keys()
            .filter(|owner| relative.starts_with(owner.as_str()))
            .max_by_key(|owner| owner.len())
            .map(String::as_str)
    }
}

/// Reads and merges symbols files.
///
/// Fails with every problem of the files: an unknown table, a key in two
/// files, a new name that is no identifier, a reserved word, or a generated
/// name, and two symbols of a scope with the same new name.
pub fn read(paths: &[PathBuf]) -> Result<Symbols> {
    let mut symbols = Symbols::default();
    let mut errors = Vec::new();
    for path in paths {
        let file = path.display();
        let document: DocumentMut = read_file(path)?
            .parse()
            .with_context(|| format!("parsing {file}"))?;
        if document.get("schema_version").and_then(Item::as_integer) != Some(1) {
            errors.push(format!("{file}: `schema_version` needs 1"));
        }
        for (key, item) in document.iter() {
            match key {
                "schema_version" => {}
                "saved" => add_table(&mut symbols.saved, item, &format!("{file} [saved]"), &mut errors),
                "owner" => {
                    let Some(owners) = item.as_table_like() else {
                        errors.push(format!("{file}: `owner` needs tables `[owner.\"<path>\"]`"));
                        continue;
                    };
                    for (owner, table) in owners.iter() {
                        let names = symbols.owners.entry(owner.to_string()).or_default();
                        add_table(names, table, &format!("{file} [owner.\"{owner}\"]"), &mut errors);
                    }
                }
                other => errors.push(format!(
                    "{file}: unknown key `{other}`; the keys are `schema_version`, `saved`, and `owner`"
                )),
            }
        }
    }
    check_unique(&symbols, &mut errors);
    if !errors.is_empty() {
        bail!("{}", errors.join("\n"));
    }
    Ok(symbols)
}

/// Adds the symbols of a TOML table to `names` and records the problems of its keys and names.
fn add_table(
    names: &mut BTreeMap<String, String>,
    item: &Item,
    scope: &str,
    errors: &mut Vec<String>,
) {
    let Some(table) = item.as_table_like() else {
        errors.push(format!(
            "{scope}: needs a table of `generated = \"name\"` pairs"
        ));
        return;
    };
    for (key, value) in table.iter() {
        let Some(name) = value.as_str() else {
            errors.push(format!("{scope}: `{key}` needs a name in quotes"));
            continue;
        };
        if !key.split('.').all(is_identifier) || key.split('.').count() > 2 {
            errors.push(format!(
                "{scope}: `{key}` is no generated name or `<file>.<name>`"
            ));
        }
        if !is_identifier(name) {
            errors.push(format!("{scope}: `{name}` is no identifier"));
        } else if KEYWORDS.contains(&name) {
            errors.push(format!("{scope}: `{name}` is a reserved word"));
        } else if is_generated(name) {
            errors.push(format!(
                "{scope}: `{name}` has the form of a generated name"
            ));
        }
        if names.insert(key.to_string(), name.to_string()).is_some() {
            errors.push(format!("{scope}: `{key}` is defined twice"));
        }
    }
}

/// Records new names that two symbols of a scope share.
///
/// Saved names and the plain names of each owner form one scope. Entries
/// and labels of `<file>.<name>` keys form a scope per file and kind.
fn check_unique(symbols: &Symbols, errors: &mut Vec<String>) {
    let mut saved = BTreeMap::new();
    for (key, name) in &symbols.saved {
        if let Some(other) = saved.insert(name.as_str(), key.as_str()) {
            errors.push(format!(
                "[saved]: `{other}` and `{key}` both get the name `{name}`"
            ));
        }
    }
    for (owner, names) in &symbols.owners {
        let mut scopes: BTreeMap<(&str, bool), BTreeMap<&str, &str>> = BTreeMap::new();
        for (key, name) in names {
            let (file, generated) = key.split_once('.').unwrap_or(("", key.as_str()));
            if file.is_empty() {
                if let Some(other) = saved.get(name.as_str()) {
                    errors.push(format!(
                        "[owner.\"{owner}\"]: `{key}` gets the name `{name}` of the saved symbol `{other}`"
                    ));
                }
            }
            let scope = scopes.entry((file, is_label(generated))).or_default();
            if let Some(other) = scope.insert(name.as_str(), key.as_str()) {
                errors.push(format!(
                    "[owner.\"{owner}\"]: `{other}` and `{key}` both get the name `{name}`"
                ));
            }
        }
    }
}

/// Returns whether a name has the form of a generated name.
fn is_generated(name: &str) -> bool {
    let decimal = |rest: &str| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit());
    AREAS.iter().any(|area| {
        name.strip_prefix(area)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    }) || NUMBERED
        .iter()
        .any(|prefix| name.strip_prefix(prefix).is_some_and(decimal))
        || name.strip_prefix("anim_").is_some_and(decimal)
        || is_label(name)
}

/// Returns whether a name has the form of a generated label: `L` and hexadecimal digits.
fn is_label(name: &str) -> bool {
    name.strip_prefix('L')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Returns the number of a generated numbered name with `prefix`, such as 3 for `slot3`.
fn number(name: &str, prefix: &str) -> Option<u32> {
    name.strip_prefix(prefix)
        .filter(|digits| !digits.starts_with('0') || *digits == "0")
        .and_then(|digits| digits.parse().ok())
}

/// Identifies a symbol: the owner folder, or `None` for `[saved]`, and the key.
type SymbolKey = (Option<String>, String);

/// Describes the scope that a renamed name must not collide with.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    /// Every script file of the catalog.
    Catalog,
    /// The files of an owner folder.
    Owner(String),
    /// A file, for labels.
    File(PathBuf),
}

/// Holds the state of [`apply`] while it reads the catalog files.
#[derive(Default)]
struct Pass {
    /// Renamed file texts by path.
    files: BTreeMap<PathBuf, String>,
    /// Matched symbols with their new names and collision scopes.
    matched: BTreeMap<SymbolKey, (String, Scope)>,
    /// Identifiers of the files before renaming, by scope.
    names: BTreeMap<Scope, HashSet<String>>,
    /// Renamed world events by owner folder: number and name.
    events: BTreeMap<String, BTreeMap<u32, String>>,
}

/// Holds the symbols that apply to a file.
struct FileScope<'a> {
    /// Symbols of `[saved]`.
    saved: &'a BTreeMap<String, String>,
    /// Owner folder and its symbols, if an owner contains the file.
    owner: Option<(&'a str, &'a BTreeMap<String, String>)>,
    /// File name without extension.
    stem: &'a str,
    /// File extension.
    extension: &'a str,
    /// Path of the file.
    path: &'a Path,
}

/// Applies the symbols to the script and text files of a decompiled catalog.
///
/// Fails without changing a file when a new name is already an identifier
/// of its scope. Returns warnings for owners without a folder and symbols
/// that match no name.
pub fn apply(catalog: &Path, symbols: &Symbols) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    collect(catalog, &mut paths)?;
    paths.sort();
    let mut pass = Pass::default();
    for path in &paths {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("");
        if extension != "fftext" && !SCRIPT_EXTENSIONS.contains(&extension) {
            continue;
        }
        let relative = path.strip_prefix(catalog).unwrap_or(path);
        let owner = symbols.owner_of(relative);
        let scope = FileScope {
            saved: &symbols.saved,
            owner: owner
                .and_then(|owner| symbols.owners.get_key_value(owner))
                .map(|(owner, names)| (owner.as_str(), names)),
            stem: path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(""),
            extension,
            path,
        };
        let source = read_file(path)?;
        let renamed = match extension {
            "fftext" => rename_texts(&source, &scope, &mut pass),
            _ => rename_script(&source, &scope, &mut pass),
        };
        if renamed != source {
            pass.files.insert(path.clone(), renamed);
        }
    }
    let mut errors = Vec::new();
    for ((owner, key), (name, scope)) in &pass.matched {
        if pass
            .names
            .get(scope)
            .is_some_and(|names| names.contains(name))
        {
            let place = match (owner, scope) {
                (_, Scope::File(path)) => path.display().to_string(),
                (Some(owner), _) => format!("owner `{owner}`"),
                (None, _) => "the catalog".to_string(),
            };
            errors.push(format!(
                "`{key}` gets the name `{name}`, which {place} already uses"
            ));
        }
    }
    if !errors.is_empty() {
        bail!("{}", errors.join("\n"));
    }
    for (owner, events) in &pass.events {
        let path = catalog.join(owner).join("definitions.wmasm");
        let mut text = match pass.files.remove(&path) {
            Some(text) => text,
            None if path.exists() => read_file(&path)?,
            None => ".language world 1\n".to_string(),
        };
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push('\n');
        for (number, name) in events {
            text.push_str(&format!(".event {name} = {number}\n"));
        }
        pass.files.insert(path, text);
    }
    for (path, text) in &pass.files {
        fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(warnings(catalog, symbols, &pass))
}

/// Returns the warnings for owners without a folder and for symbols that matched nothing.
fn warnings(catalog: &Path, symbols: &Symbols, pass: &Pass) -> Vec<String> {
    let mut warnings = Vec::new();
    for key in symbols.saved.keys() {
        if !pass.matched.contains_key(&(None, key.clone())) {
            warnings.push(format!("[saved] symbol `{key}` matches no name"));
        }
    }
    for (owner, names) in &symbols.owners {
        if !catalog.join(owner).is_dir() {
            warnings.push(format!("owner `{owner}` has no folder in the catalog"));
            continue;
        }
        for key in names.keys() {
            if !pass
                .matched
                .contains_key(&(Some(owner.clone()), key.clone()))
            {
                warnings.push(format!("symbol `{key}` of owner `{owner}` matches no name"));
            }
        }
    }
    warnings
}

/// Returns the text of a script file with the symbols applied, and records names and matches in `pass`.
fn rename_script(source: &str, scope: &FileScope, pass: &mut Pass) -> String {
    let (tokens, _) = lex(source);
    let mut out = String::with_capacity(source.len());
    let mut copied = 0;
    // The two significant tokens before the current one on its line.
    let mut previous: [Option<(&TokenKind, &str)>; 2] = [None, None];
    let mut header = false;
    for token in &tokens {
        let word = source.get(token.span.clone()).unwrap_or("");
        match token.kind {
            TokenKind::Space | TokenKind::Comment => continue,
            TokenKind::Newline => {
                previous = [None, None];
                header = false;
                continue;
            }
            _ => {}
        }
        if previous[0].is_none() {
            header = token.kind == TokenKind::Ident && word == "entry";
        }
        if token.kind == TokenKind::Ident {
            record_name(scope, word, pass);
            if let Some(replacement) = resolve(word, previous, header, scope, pass) {
                out.push_str(source.get(copied..token.span.start).unwrap_or(""));
                out.push_str(&replacement);
                copied = token.span.end;
            }
        }
        previous = [Some((&token.kind, word)), previous[0]];
    }
    out.push_str(source.get(copied..).unwrap_or(""));
    out
}

/// Records an identifier of a file in the scopes that contain the file.
fn record_name(scope: &FileScope, word: &str, pass: &mut Pass) {
    let mut scopes = vec![Scope::Catalog, Scope::File(scope.path.to_path_buf())];
    if let Some((owner, _)) = scope.owner {
        scopes.push(Scope::Owner(owner.to_string()));
    }
    for key in scopes {
        pass.names.entry(key).or_default().insert(word.to_string());
    }
}

/// Returns the replacement of an identifier, or `None` when no symbol names it.
///
/// `previous` holds the two significant tokens before the identifier on its
/// line, nearest first. `header` is set on entry header lines.
fn resolve(
    word: &str,
    previous: [Option<(&TokenKind, &str)>; 2],
    header: bool,
    scope: &FileScope,
    pass: &mut Pass,
) -> Option<String> {
    let after =
        |text: &str| matches!(previous[0], Some((TokenKind::Punct, punct)) if punct == text);
    let member = after(".");
    let qualifier = match previous[1] {
        Some((TokenKind::Ident, qualifier)) if member => Some(qualifier),
        _ => None,
    };
    let owner = scope.owner;
    if after("@") {
        let key = format!("{}.{word}", scope.stem);
        let (folder, names) = owner?;
        let name = names.get(&key)?;
        pass.matched.insert(
            (Some(folder.to_string()), key),
            (name.clone(), Scope::File(scope.path.to_path_buf())),
        );
        return Some(name.clone());
    }
    if scope.extension == "fasm" && number(word, "slot").is_some() {
        let file = match (member, qualifier) {
            (false, _) => scope.stem,
            (true, Some(qualifier)) => qualifier,
            (true, None) => return None,
        };
        let key = format!("{file}.{word}");
        let (folder, names) = owner?;
        let name = names.get(&key)?;
        pass.matched.insert(
            (Some(folder.to_string()), key),
            (name.clone(), Scope::Owner(folder.to_string())),
        );
        return Some(entry_name(word, name, header && !member));
    }
    if let Some((folder, names)) = owner {
        if let Some(name) = names.get(word) {
            pass.matched.insert(
                (Some(folder.to_string()), word.to_string()),
                (name.clone(), Scope::Owner(folder.to_string())),
            );
            if scope.extension == "wmasm" {
                if let Some(event) = number(word, "event") {
                    pass.events
                        .entry(folder.to_string())
                        .or_default()
                        .insert(event, name.clone());
                    return Some(name.clone());
                }
            }
            return Some(entry_name(word, name, header && !member));
        }
    }
    let name = scope.saved.get(word)?;
    pass.matched
        .insert((None, word.to_string()), (name.clone(), Scope::Catalog));
    Some(name.clone())
}

/// Returns the new name of a generated name, with its entry number in an entry header: `appear[3]`.
fn entry_name(generated: &str, name: &str, header: bool) -> String {
    let entry = ENTRIES.iter().find_map(|prefix| number(generated, prefix));
    match (header, entry) {
        (true, Some(number)) => format!("{name}[{number}]"),
        _ => name.to_string(),
    }
}

/// Returns the text of a text file with the owner symbols applied to its block names.
fn rename_texts(source: &str, scope: &FileScope, pass: &mut Pass) -> String {
    let (file, _) = text::parse(source);
    let Some((folder, names)) = scope.owner else {
        return source.to_string();
    };
    let mut out = String::with_capacity(source.len());
    let mut copied = 0;
    let mut seen = BTreeSet::new();
    for block in &file.blocks {
        seen.insert(block.name.clone());
        let Some(name) = names.get(&block.name) else {
            continue;
        };
        pass.matched.insert(
            (Some(folder.to_string()), block.name.clone()),
            (name.clone(), Scope::Owner(folder.to_string())),
        );
        out.push_str(source.get(copied..block.name_span.start).unwrap_or(""));
        out.push_str(name);
        copied = block.name_span.end;
    }
    out.push_str(source.get(copied..).unwrap_or(""));
    pass.names
        .entry(Scope::Owner(folder.to_string()))
        .or_default()
        .extend(seen);
    out
}
