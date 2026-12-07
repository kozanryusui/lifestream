//! Reads typed keys of asset configuration files and collects diagnostics.
//!
//! [`Reader`] wraps a parsed TOML document. Each read method returns a value
//! of the requested type and records a [`Diagnostic`] at the key, or at the
//! enclosing table when the key is missing, if the value does not fit. The
//! readers continue after errors with a placeholder value, so a file reports
//! all of its problems at once. [`load`] reads a source file and reports a
//! missing file as a diagnostic. [`records`] and [`parse_number`] read the
//! dense text tables.

use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::{SourceFile, Span};

use std::fs;
use std::path::Path;
use toml_edit::{Document, Item, Table, Value};

/// Collects the problems found while reading a configuration file.
pub struct Reader {
    /// Problems found so far.
    pub diagnostics: Vec<Diagnostic>,
}

/// Returns the parsed document, or the syntax error as a checked file.
pub fn parse(source: &SourceFile) -> Result<Document<&str>, CheckedFile> {
    Document::parse(source.text.as_str()).map_err(|error| CheckedFile {
        source: SourceFile::new(source.path.clone(), source.text.clone()),
        diagnostics: vec![Diagnostic::error(
            Code::Syntax,
            error.span().unwrap_or(0..0),
            error.message().to_string(),
        )],
    })
}

/// Returns source file `name` of `folder`, or a checked file that reports it missing.
pub fn load(folder: &Path, name: &str) -> Result<SourceFile, CheckedFile> {
    let path = folder.join(name);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(SourceFile::new(path, text)),
        Err(error) => Err(CheckedFile {
            source: SourceFile::new(path, String::new()),
            diagnostics: vec![Diagnostic::error(
                Code::Header,
                0..0,
                format!("the file cannot be read: {error}"),
            )],
        }),
    }
}

/// Returns the span of an item, or `fallback` when it has none.
fn span_of(item: Option<&Item>, fallback: &Span) -> Span {
    item.and_then(Item::span)
        .unwrap_or_else(|| fallback.clone())
}

impl Reader {
    /// Creates a reader without diagnostics.
    pub fn new() -> Self {
        Self {
            diagnostics: Vec::new(),
        }
    }

    /// Returns the diagnostics as a checked file of `source`, or `None` without diagnostics.
    pub fn finish(self, source: &SourceFile) -> Option<CheckedFile> {
        (!self.diagnostics.is_empty()).then(|| CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: self.diagnostics,
        })
    }

    /// Records an error at `item`, or at `table` when the item is missing.
    pub fn error(&mut self, item: Option<&Item>, table: &Table, message: impl Into<String>) {
        let fallback = table.span().unwrap_or(0..0);
        self.diagnostics.push(Diagnostic::error(
            Code::Kind,
            span_of(item, &fallback),
            message,
        ));
    }

    /// Records an error at an inline `value`, or at `table` when the value is missing.
    pub fn value_error(
        &mut self,
        value: Option<&Value>,
        table: &Table,
        message: impl Into<String>,
    ) {
        let fallback = table.span().unwrap_or(0..0);
        self.diagnostics.push(Diagnostic::error(
            Code::Kind,
            value.and_then(Value::span).unwrap_or(fallback),
            message,
        ));
    }

    /// Records a capacity error at `item`, or at `table` when the item is missing.
    pub fn capacity(&mut self, item: Option<&Item>, table: &Table, message: impl Into<String>) {
        let fallback = table.span().unwrap_or(0..0);
        self.diagnostics.push(Diagnostic::error(
            Code::Capacity,
            span_of(item, &fallback),
            message,
        ));
    }

    /// Returns integer key `key` of `table`, from `min` to `max`.
    pub fn integer(&mut self, table: &Table, key: &str, min: i64, max: i64) -> i64 {
        let item = table.get(key);
        match item.and_then(Item::as_integer) {
            Some(value) if (min..=max).contains(&value) => value,
            Some(value) => {
                let fallback = table.span().unwrap_or(0..0);
                self.diagnostics.push(Diagnostic::error(
                    Code::Range,
                    span_of(item, &fallback),
                    format!("`{key}` = {value} is outside {min} to {max}"),
                ));
                0
            }
            None => {
                self.error(
                    item,
                    table,
                    format!("`{key}` needs an integer from {min} to {max}"),
                );
                0
            }
        }
    }

    /// Returns integer key `key` of `table`, or `default` when the key is missing.
    pub fn optional_integer(
        &mut self,
        table: &Table,
        key: &str,
        min: i64,
        max: i64,
        default: i64,
    ) -> i64 {
        match table.contains_key(key) {
            true => self.integer(table, key, min, max),
            false => default,
        }
    }

    /// Returns boolean key `key` of `table`, or `default` when the key is missing.
    pub fn optional_bool(&mut self, table: &Table, key: &str, default: bool) -> bool {
        let item = table.get(key);
        match item {
            None => default,
            Some(entry) => entry.as_bool().unwrap_or_else(|| {
                self.error(item, table, format!("`{key}` needs `true` or `false`"));
                default
            }),
        }
    }

    /// Returns boolean key `key` of `table`.
    pub fn boolean(&mut self, table: &Table, key: &str) -> bool {
        if !table.contains_key(key) {
            self.error(None, table, format!("`{key}` needs `true` or `false`"));
        }
        self.optional_bool(table, key, false)
    }

    /// Returns string key `key` of `table`, or `None` when the key is missing.
    pub fn optional_string(&mut self, table: &Table, key: &str) -> Option<String> {
        let item = table.get(key);
        match item {
            None => None,
            Some(entry) => match entry.as_str() {
                Some(text) => Some(text.to_string()),
                None => {
                    self.error(item, table, format!("`{key}` needs a string"));
                    None
                }
            },
        }
    }

    /// Returns string key `key` of `table`.
    pub fn string(&mut self, table: &Table, key: &str) -> String {
        if !table.contains_key(key) {
            self.error(None, table, format!("`{key}` needs a string"));
        }
        self.optional_string(table, key).unwrap_or_default()
    }

    /// Returns key `key` of `table` as one of `choices`, by name.
    pub fn choice<T: Clone>(
        &mut self,
        table: &Table,
        key: &str,
        choices: &[(&str, T)],
    ) -> Option<T> {
        let name = self.string(table, key);
        let found = choices
            .iter()
            .find(|(choice, _)| *choice == name)
            .map(|(_, value)| value.clone());
        if found.is_none() {
            let names: Vec<String> = choices
                .iter()
                .map(|(name, _)| format!("`{name}`"))
                .collect();
            self.error(
                table.get(key),
                table,
                format!("`{key}` needs one of {}", names.join(", ")),
            );
        }
        found
    }

    /// Returns array key `key` of `table` with `N` integers from `min` to `max`.
    pub fn integers<const N: usize>(
        &mut self,
        table: &Table,
        key: &str,
        min: i64,
        max: i64,
    ) -> [i64; N] {
        let item = table.get(key);
        match self.list(item, min, max).map(<[i64; N]>::try_from) {
            Some(Ok(values)) => values,
            _ => {
                self.error(
                    item,
                    table,
                    format!("`{key}` needs {N} integers from {min} to {max}"),
                );
                [0; N]
            }
        }
    }

    /// Returns array key `key` of `table` with integers from `min` to `max`, or
    /// `None` when the key is missing.
    pub fn optional_list(
        &mut self,
        table: &Table,
        key: &str,
        min: i64,
        max: i64,
    ) -> Option<Vec<i64>> {
        let item = table.get(key)?;
        let values = self.list(Some(item), min, max);
        if values.is_none() {
            self.error(
                Some(item),
                table,
                format!("`{key}` needs a list of integers from {min} to {max}"),
            );
        }
        values
    }

    /// Returns the integers of an array item when all lie from `min` to `max`.
    fn list(&self, item: Option<&Item>, min: i64, max: i64) -> Option<Vec<i64>> {
        let array = item.and_then(Item::as_array)?;
        array
            .iter()
            .map(|value| {
                value
                    .as_integer()
                    .filter(|value| (min..=max).contains(value))
            })
            .collect()
    }

    /// Returns the tables of array-of-tables key `key` of `table`; an empty list when it is missing.
    pub fn tables<'a>(&mut self, table: &'a Table, key: &str) -> Vec<&'a Table> {
        match table.get(key) {
            None => Vec::new(),
            Some(item) => match item.as_array_of_tables() {
                Some(array) => array.iter().collect(),
                None => {
                    self.error(
                        Some(item),
                        table,
                        format!("`{key}` needs `[[{key}]]` records"),
                    );
                    Vec::new()
                }
            },
        }
    }

    /// Returns table key `key` of `table`, or `None` when it is missing.
    pub fn optional_table<'a>(&mut self, table: &'a Table, key: &str) -> Option<&'a Table> {
        let item = table.get(key)?;
        let found = item.as_table();
        if found.is_none() {
            self.error(
                Some(item),
                table,
                format!("`{key}` needs a `[{key}]` table"),
            );
        }
        found
    }

    /// Checks that `table` has no keys other than `known`.
    pub fn known_keys(&mut self, table: &Table, known: &[&str]) {
        for (key, item) in table.iter() {
            if !known.contains(&key) {
                self.error(Some(item), table, format!("unknown key `{key}`"));
            }
        }
    }

    /// Returns the integer of an inline value from `min` to `max`.
    pub fn value_integer(
        &mut self,
        value: &Value,
        table: &Table,
        key: &str,
        min: i64,
        max: i64,
    ) -> i64 {
        match value
            .as_integer()
            .filter(|value| (min..=max).contains(value))
        {
            Some(value) => value,
            None => {
                let fallback = table.span().unwrap_or(0..0);
                self.diagnostics.push(Diagnostic::error(
                    Code::Range,
                    value.span().unwrap_or(fallback),
                    format!("`{key}` needs integers from {min} to {max}"),
                ));
                0
            }
        }
    }
}

/// Returns the lines of a text table after its header, as spans and tokens, and the header diagnostics.
///
/// Blank lines and `#` comments are left out.
pub(crate) fn records<'a>(
    source: &'a SourceFile,
    header: &str,
) -> (Vec<(Span, Vec<&'a str>)>, Vec<Diagnostic>) {
    let mut lines = Vec::new();
    let mut diagnostics = Vec::new();
    let mut seen = false;
    let mut offset = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        // A `#` starts a comment that runs to the end of the line.
        let content = line.split_once('#').map_or(line, |(content, _)| content);
        let tokens: Vec<&str> = content.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        if !seen {
            seen = true;
            if tokens.join(" ") != header {
                diagnostics.push(Diagnostic::error(
                    Code::Header,
                    span,
                    format!("the file needs the header `{header}`"),
                ));
            }
            continue;
        }
        lines.push((span, tokens));
    }
    if !seen {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            0..0,
            format!("the file needs the header `{header}`"),
        ));
    }
    (lines, diagnostics)
}

/// Returns the integer of a decimal or `0x` hexadecimal text, with an optional minus sign.
pub(crate) fn parse_number<T: TryFrom<i64>>(text: &str) -> Option<T> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<i64>().ok()?,
    };
    T::try_from(if negative { -value } else { value }).ok()
}
