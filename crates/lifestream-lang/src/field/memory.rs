//! Names field memory and converts it to and from bank selectors.
//!
//! An operand that accepts a variable has a 4-bit bank selector next to it;
//! selector 0 means the operand is a literal. The other selectors name a
//! bank and a width (see `doc/languages/LOWERING.md`):
//!
//! | Bank | 8-bit | 16-bit |
//! | --- | --- | --- |
//! | `bank1` | 1 | 2 |
//! | `bank2` | 3 | 4 |
//! | `bank3` | B | C |
//! | `bank4` | D | E |
//! | `bank5` | F | 7 |
//! | `temp` | 5 | 6 |
//!
//! Selectors 8 to A read 0 and have no source form. The operand value is the
//! byte offset in the bank.
//!
//! A wide variable ([`Symbol::Wide`]) names the parts of a `u32` or `u24`
//! argument. It does not reserve memory: the decompiler also declares each
//! memory part as a variable of its own.

use crate::diagnostic::{Code, Diagnostic};
use crate::memory::{SavedByte, SavedNames, SavedSymbol, SavedType, SavedUses};
use crate::syntax::declaration::{Declaration, Part as DeclaredPart, Place};

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

/// Describes memory that an operand reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variable {
    /// Bank selector, 1 to 15 without 8 to A.
    pub selector: u8,
    /// Byte offset in the bank.
    pub address: u8,
}

impl Variable {
    /// Returns the bank number (1 to 5, or 0 for `temp`) and whether the selector is 16 bits wide.
    ///
    /// Returns `None` for selectors 0 and 8 to A.
    pub fn bank(selector: u8) -> Option<(u8, bool)> {
        Some(match selector {
            1 => (1, false),
            2 => (1, true),
            3 => (2, false),
            4 => (2, true),
            5 => (0, false),
            6 => (0, true),
            7 => (5, true),
            0xB => (3, false),
            0xC => (3, true),
            0xD => (4, false),
            0xE => (4, true),
            0xF => (5, false),
            _ => return None,
        })
    }

    /// Returns the selector of a bank (0 for `temp`) and width.
    pub fn selector(bank: u8, wide: bool) -> Option<u8> {
        (1..=15).find(|selector| Self::bank(*selector) == Some((bank, wide)))
    }
}

/// Describes what a name of the field stands for.
#[derive(Clone, Debug)]
pub enum Symbol {
    /// A variable: its selector, address, and whether it is signed.
    Variable {
        /// Memory.
        variable: Variable,
        /// Whether a 16-bit variable is `i16`.
        signed: bool,
    },
    /// A flag: the 8-bit memory of its byte and the bit.
    Flag {
        /// Memory of the byte.
        variable: Variable,
        /// Bit number, 0 to 7.
        bit: u8,
    },
    /// Value of a `.const` declaration.
    Constant(i64),
    /// A dialogue window number, 0 to 3.
    Window(u8),
    /// A `u32` of two word parts or a `u24` of three byte parts, least significant first.
    Wide(Vec<WidePart>),
}

/// Describes a part of a wide variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidePart {
    /// Memory: a 16-bit selector for a `u32`, an 8-bit selector for a `u24`.
    Memory(Variable),
    /// Literal part value, used where the bank selector is 0.
    Constant(u16),
}

/// Collects the memory that a decompiled field uses and gives it names.
#[derive(Default)]
pub struct Usage {
    /// Saved memory.
    pub saved: SavedUses,
    /// Declaration lines of the generated `temp` names and wide variables, by name.
    pub temp: BTreeMap<String, String>,
    /// Descriptions of the normalized instruction bytes, for a rebuild report.
    pub notes: BTreeSet<String>,
}

impl Usage {
    /// Returns the name of a variable operand of a byte instruction.
    ///
    /// The byte helpers of the game reach the same byte through the 8-bit and
    /// the 16-bit selector of a bank, so the name is the `u8` name either way.
    pub fn byte(&mut self, variable: &Variable) -> Option<String> {
        let (bank, _) = Variable::bank(variable.selector)?;
        let narrow = Variable {
            selector: Variable::selector(bank, false)?,
            address: variable.address,
        };
        self.variable(&narrow, false)
    }

    /// Returns the name of a variable operand.
    ///
    /// `signed` marks a 16-bit use as signed. Returns `None` for selectors
    /// without a bank.
    pub fn variable(&mut self, variable: &Variable, signed: bool) -> Option<String> {
        let (bank, wide) = Variable::bank(variable.selector)?;
        if bank == 0 {
            let (name, kind) = match (wide, signed) {
                (true, true) => (format!("temp_{}w", variable.address), "i16"),
                (true, false) => (format!("temp_{}u", variable.address), "u16"),
                (false, _) => (format!("temp_{}", variable.address), "u8"),
            };
            self.temp
                .entry(name.clone())
                .or_insert(format!(".var {name}: {kind} at temp[{}]", variable.address));
            return Some(name);
        }
        let byte = SavedByte {
            bank,
            offset: variable.address,
        };
        Some(self.saved.variable(byte, wide, signed))
    }

    /// Returns the name of a wide variable of the parts, least significant first.
    ///
    /// Two parts form a `u32` of words, three parts a `u24` of bytes. Also
    /// records a use of each memory part, so that its memory has a
    /// declaration of its own. Returns `None` for a selector without a bank.
    pub fn wide(&mut self, parts: &[WidePart]) -> Option<String> {
        let mut words = Vec::new();
        let mut places = Vec::new();
        for part in parts {
            match part {
                WidePart::Memory(variable) => {
                    let (bank, _) = Variable::bank(variable.selector)?;
                    self.variable(variable, false)?;
                    let area = match bank {
                        0 => "temp".to_string(),
                        bank => format!("bank{bank}"),
                    };
                    words.push(format!("{area}_{}", variable.address));
                    places.push(format!("{area}[{}]", variable.address));
                }
                WidePart::Constant(value) => {
                    words.push(value.to_string());
                    places.push(value.to_string());
                }
            }
        }
        let kind = match parts.len() {
            2 => "u32",
            _ => "u24",
        };
        let name = format!("wide_{}", words.join("_"));
        self.temp
            .entry(name.clone())
            .or_insert(format!(".var {name}: {kind} at ({})", places.join(", ")));
        Some(name)
    }

    /// Returns the name of bit `bit` of the byte of an 8-bit operand.
    ///
    /// Returns `None` for selectors without a bank, 16-bit selectors, and bits above 7.
    pub fn flag(&mut self, variable: &Variable, bit: u8) -> Option<String> {
        let (bank, _) = Variable::bank(variable.selector)?;
        if bit > 7 {
            return None;
        }
        if bank == 0 {
            let name = format!("temp_{}_bit{bit}", variable.address);
            self.temp.insert(
                name.clone(),
                format!(".flag {name} at temp[{}] bit {bit}", variable.address),
            );
            return Some(name);
        }
        let byte = SavedByte {
            bank,
            offset: variable.address,
        };
        Some(self.saved.flag(byte, bit))
    }
}

/// Holds the names that the scripts of a field can use.
#[derive(Default)]
pub struct Names {
    /// Symbols by name, from `definitions.fasm`.
    symbols: HashMap<String, Symbol>,
    /// Saved memory that the field declares.
    pub saved: SavedNames,
}

impl Names {
    /// Returns the symbol of a name: a field declaration or a saved name of the catalog.
    pub fn resolve(&self, name: &str, catalog: &SavedNames) -> Option<Symbol> {
        if let Some(symbol) = self.symbols.get(name) {
            return Some(symbol.clone());
        }
        let declaration = self
            .saved
            .declarations
            .get(name)
            .or_else(|| catalog.declarations.get(name))?;
        Some(match &declaration.symbol {
            SavedSymbol::Variable { at, kind } => {
                let wide = *kind != SavedType::U8;
                Symbol::Variable {
                    variable: Variable {
                        selector: Variable::selector(at.bank, wide)?,
                        address: at.offset,
                    },
                    signed: *kind == SavedType::I16,
                }
            }
            SavedSymbol::Flag { at, bit } => Symbol::Flag {
                variable: Variable {
                    selector: Variable::selector(at.bank, false)?,
                    address: at.offset,
                },
                bit: *bit,
            },
        })
    }

    /// Adds a declaration of `definitions.fasm`.
    pub fn declare(
        &mut self,
        declaration: &Declaration,
        path: &Path,
        catalog: &SavedNames,
    ) -> Result<(), Diagnostic> {
        let error =
            |message: String| Diagnostic::error(Code::Memory, declaration.span.clone(), message);
        if self.symbols.contains_key(&declaration.name) {
            return Err(Diagnostic::error(
                Code::Name,
                declaration.span.clone(),
                format!("`{}` is already a name", declaration.name),
            ));
        }
        if self.saved.add(declaration, path, Some(catalog))? {
            return Ok(());
        }
        let temp_offset = |place: &Option<Place>| -> Result<u8, Diagnostic> {
            match place {
                Some(Place::Indexed { area, index }) if area == "temp" => u8::try_from(*index)
                    .map_err(|_| error(format!("`temp` has bytes 0 to 255, not {index}"))),
                Some(Place::Indexed { area, .. }) => Err(error(format!(
                    "field memory is `temp` or `bank1` to `bank5`, not `{area}`"
                ))),
                _ => Err(error("expected a location such as `temp[0]`".to_string())),
            }
        };
        let symbol = match declaration.keyword.as_str() {
            "const" => Symbol::Constant(declaration.value.unwrap_or(0)),
            "window" => Symbol::Window(
                declaration
                    .value
                    .and_then(|value| u8::try_from(value).ok())
                    .filter(|window| *window < 4)
                    .ok_or_else(|| error("a window is 0 to 3".to_string()))?,
            ),
            "var" if matches!(declaration.place, Some(Place::Parts(_))) => {
                let Some(Place::Parts(parts)) = &declaration.place else {
                    return Err(error("expected the parts of a wide variable".to_string()));
                };
                let (count, word) = match declaration.width.as_deref() {
                    Some("u32") => (2, true),
                    Some("u24") => (3, false),
                    _ => {
                        return Err(error(
                            "a variable of several parts is `u32` or `u24`".to_string(),
                        ))
                    }
                };
                if parts.len() != count {
                    return Err(error(format!(
                        "a `u32` has 2 parts and a `u24` 3, not {}",
                        parts.len()
                    )));
                }
                let limit = if word { 0xffff } else { 0xff };
                let mut wide = Vec::with_capacity(count);
                for part in parts {
                    wide.push(match part {
                        DeclaredPart::Constant(value) => WidePart::Constant(
                            u16::try_from(*value)
                                .ok()
                                .filter(|value| *value <= limit)
                                .ok_or_else(|| {
                                    error(format!("part {value} does not fit the part width"))
                                })?,
                        ),
                        DeclaredPart::Indexed { area, index } => {
                            let bank = match area.as_str() {
                                "temp" => Some(0),
                                other => SavedByte::bank(other),
                            }
                            .ok_or_else(|| {
                                error(format!(
                                    "field memory is `temp` or `bank1` to `bank5`, not `{area}`"
                                ))
                            })?;
                            let address = u8::try_from(*index).map_err(|_| {
                                error(format!("`{area}` has bytes 0 to 255, not {index}"))
                            })?;
                            let selector = Variable::selector(bank, word)
                                .ok_or_else(|| error(format!("`{area}` has no selector")))?;
                            WidePart::Memory(Variable { selector, address })
                        }
                    });
                }
                Symbol::Wide(wide)
            }
            "var" => {
                let address = temp_offset(&declaration.place)?;
                let (wide, signed) = match declaration.width.as_deref() {
                    Some("u8") => (false, false),
                    Some("u16") => (true, false),
                    Some("i16") => (true, true),
                    _ => {
                        return Err(error(
                            "field variables are `u8`, `u16`, or `i16`".to_string(),
                        ))
                    }
                };
                Symbol::Variable {
                    variable: Variable {
                        selector: if wide { 6 } else { 5 },
                        address,
                    },
                    signed,
                }
            }
            "flag" => {
                let bit = declaration
                    .bit
                    .and_then(|bit| u8::try_from(bit).ok())
                    .filter(|bit| *bit < 8)
                    .ok_or_else(|| error("a flag needs `bit` 0 to 7".to_string()))?;
                let variable = match &declaration.place {
                    Some(Place::Name(name)) => match self.symbols.get(name) {
                        Some(Symbol::Variable { variable, .. }) if variable.selector == 5 => {
                            *variable
                        }
                        _ => return Err(error(format!("`{name}` is not a `temp` `u8` variable"))),
                    },
                    place => Variable {
                        selector: 5,
                        address: temp_offset(place)?,
                    },
                };
                Symbol::Flag { variable, bit }
            }
            other => {
                return Err(Diagnostic::error(
                    Code::Syntax,
                    declaration.span.clone(),
                    format!("field scripts have no declaration `.{other}`"),
                ))
            }
        };
        self.symbols.insert(declaration.name.clone(), symbol);
        Ok(())
    }
}
