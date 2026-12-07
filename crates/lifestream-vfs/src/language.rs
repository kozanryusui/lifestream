//! Game languages that select the localized sources of a data root.
//!
//! [`Language`] names a language that an installation can hold. [`ByLanguage`]
//! stores a value for every language, so tables that list localized sources
//! cannot miss one.

use serde::{Deserialize, Serialize};

/// Language of the localized game files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    /// English files: `lang-en`, `_us` and `-us` archives, `flevel.lgp`.
    #[default]
    En,
    /// French files: `lang-fr`, `_fr` and `-fr` archives, `fflevel.lgp`.
    Fr,
    /// German files: `lang-de`, `_gm` and `-ge` archives, `gflevel.lgp`.
    De,
    /// Spanish files: `lang-es`, `_sp` and `-sp` archives, `sflevel.lgp`.
    Es,
    /// Japanese files: `lang-ja`, `_ja` archives, `jfleve.lgp`, `condorj.lgp` and English archives.
    Ja,
}

impl Language {
    /// Lists every language in selection order.
    pub const ALL: [Language; 5] = [
        Language::En,
        Language::Fr,
        Language::De,
        Language::Es,
        Language::Ja,
    ];
}

/// Value for each [`Language`].
#[derive(Clone, Debug, Default)]
pub struct ByLanguage<T> {
    /// English value.
    pub en: T,
    /// French value.
    pub fr: T,
    /// German value.
    pub de: T,
    /// Spanish value.
    pub es: T,
    /// Japanese value.
    pub ja: T,
}

impl<T> ByLanguage<T> {
    /// Returns the value of `language`.
    pub fn get(&self, language: &Language) -> &T {
        match language {
            Language::En => &self.en,
            Language::Fr => &self.fr,
            Language::De => &self.de,
            Language::Es => &self.es,
            Language::Ja => &self.ja,
        }
    }

    /// Returns the mutable value of `language`.
    pub fn get_mut(&mut self, language: &Language) -> &mut T {
        match language {
            Language::En => &mut self.en,
            Language::Fr => &mut self.fr,
            Language::De => &mut self.de,
            Language::Es => &mut self.es,
            Language::Ja => &mut self.ja,
        }
    }
}
