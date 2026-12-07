//! Describes where an installation keeps the files of each language.
//!
//! A [`Layout`] lists the localized sources of an installation. Each
//! [`LocalizedSource`] names the variant of every [`Language`] and the
//! language-neutral directory where the variant of the active language mounts.
//! Sources that no layout entry names are language-neutral.

use crate::language::{ByLanguage, Language};

/// Localized sources of an installation layout.
pub struct Layout {
    /// Sources that exist once per language.
    pub sources: &'static [LocalizedSource],
    /// Lowercase file paths relative to the data root that the VFS does not index.
    pub ignored: &'static [&'static str],
}

/// Source that exists once per language.
pub struct LocalizedSource {
    /// Directory below `ff7/data/` where the variant of the active language mounts.
    ///
    /// Directory variants mount their contents below it. Archive variants
    /// mount their members in it.
    pub mount: &'static str,
    /// Lowercase path of each variant relative to the data root.
    ///
    /// A path that ends with `/` names a directory. Other paths name a file.
    /// Languages can share a path: Japanese uses several English archives.
    pub variants: ByLanguage<&'static str>,
}

/// Variant of a [`LocalizedSource`] that contains a scanned file.
pub(crate) struct Variant<'a> {
    /// Index of the source in [`Layout::sources`].
    pub(crate) source: usize,
    /// Language of the variant.
    pub(crate) language: Language,
    /// Path of the scanned file below the variant, empty for file variants.
    pub(crate) member: &'a str,
}

impl Layout {
    /// Returns the variants that contain `path`, a lowercase file path relative to the data root.
    ///
    /// Every returned variant belongs to the same source. Languages that share
    /// the path each get a variant.
    pub(crate) fn variants<'a>(&self, path: &'a str) -> Vec<Variant<'a>> {
        self.sources
            .iter()
            .enumerate()
            .find_map(|(source, entry)| {
                let variants: Vec<Variant<'a>> = Language::ALL
                    .into_iter()
                    .filter_map(|language| {
                        let variant = *entry.variants.get(&language);
                        let member = match variant.ends_with('/') {
                            true => path.strip_prefix(variant)?,
                            false if path == variant => "",
                            false => return None,
                        };
                        Some(Variant {
                            source,
                            language,
                            member,
                        })
                    })
                    .collect();
                (!variants.is_empty()).then_some(variants)
            })
            .unwrap_or_default()
    }
}

/// Layout of the 2013 Steam release and the Steam release with Japanese.
///
/// The 2013 release installs the files of one language depot at a time:
/// `field/?flevel.lgp` and `lang-xx/`. The archives of every language come from
/// the shared depot. The newer release installs every language.
/// Minigame archives keep language-specific member names, such as `fmes00.tex`
/// in `fcondor.lgp`, so minigame loaders select members by language.
///
/// Only the newer release holds the Japanese sources. Japanese uses the English
/// credits, disc, bike, snowboard, chocobo and submarine archives. The Japanese
/// executable names `cd/cr_us.lgp`, and no executable names `cd/cr_as.lgp`, so the
/// VFS ignores that archive.
pub const STEAM: Layout = Layout {
    ignored: &["cd/cr_as.lgp"],
    sources: &[
        LocalizedSource {
            mount: "lang",
            variants: ByLanguage {
                en: "lang-en/",
                fr: "lang-fr/",
                de: "lang-de/",
                es: "lang-es/",
                ja: "lang-ja/",
            },
        },
        LocalizedSource {
            mount: "field",
            variants: ByLanguage {
                en: "field/flevel.lgp",
                fr: "field/fflevel.lgp",
                de: "field/gflevel.lgp",
                es: "field/sflevel.lgp",
                ja: "field/jfleve.lgp",
            },
        },
        LocalizedSource {
            mount: "cd",
            variants: ByLanguage {
                en: "cd/cr_us.lgp",
                fr: "cd/cr_fr.lgp",
                de: "cd/cr_gm.lgp",
                es: "cd/cr_sp.lgp",
                ja: "cd/cr_us.lgp",
            },
        },
        LocalizedSource {
            mount: "cd",
            variants: ByLanguage {
                en: "cd/disc_us.lgp",
                fr: "cd/disc_fr.lgp",
                de: "cd/disc_gm.lgp",
                es: "cd/disc_sp.lgp",
                ja: "cd/disc_us.lgp",
            },
        },
        LocalizedSource {
            mount: "menu",
            variants: ByLanguage {
                en: "menu/menu_us.lgp",
                fr: "menu/menu_fr.lgp",
                de: "menu/menu_gm.lgp",
                es: "menu/menu_sp.lgp",
                ja: "menu/menu_ja.lgp",
            },
        },
        LocalizedSource {
            mount: "wm",
            variants: ByLanguage {
                en: "wm/world_us.lgp",
                fr: "wm/world_fr.lgp",
                de: "wm/world_gm.lgp",
                es: "wm/world_sp.lgp",
                ja: "wm/world_ja.lgp",
            },
        },
        LocalizedSource {
            mount: "minigame/high",
            variants: ByLanguage {
                en: "minigame/high-us.lgp",
                fr: "minigame/high-fr.lgp",
                de: "minigame/high-ge.lgp",
                es: "minigame/high-sp.lgp",
                ja: "minigame/high-us.lgp",
            },
        },
        LocalizedSource {
            mount: "minigame/snowboard",
            variants: ByLanguage {
                en: "minigame/snowboard-us.lgp",
                fr: "minigame/snowboard-fr.lgp",
                de: "minigame/snowboard-ge.lgp",
                es: "minigame/snowboard-sp.lgp",
                ja: "minigame/snowboard-us.lgp",
            },
        },
        LocalizedSource {
            mount: "minigame/chocobo",
            variants: ByLanguage {
                en: "minigame/chocobo.lgp",
                fr: "minigame/fchocobo.lgp",
                de: "minigame/gchocobo.lgp",
                es: "minigame/schocobo.lgp",
                ja: "minigame/chocobo.lgp",
            },
        },
        LocalizedSource {
            mount: "minigame/condor",
            variants: ByLanguage {
                en: "minigame/condor.lgp",
                fr: "minigame/fcondor.lgp",
                de: "minigame/gcondor.lgp",
                es: "minigame/scondor.lgp",
                ja: "minigame/condorj.lgp",
            },
        },
        LocalizedSource {
            mount: "minigame/sub",
            variants: ByLanguage {
                en: "minigame/sub.lgp",
                fr: "minigame/fsub.lgp",
                de: "minigame/gsub.lgp",
                es: "minigame/ssub.lgp",
                ja: "minigame/sub.lgp",
            },
        },
    ],
};
