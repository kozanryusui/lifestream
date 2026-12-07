//! Lists the resources of the game data with their family and test2 status.
//!
//! The inventory assigns every virtual path of the [`VFS`] to a format
//! family through [`RULES`]. The first rule that matches wins; paths that no
//! family rule matches fall back to their top-level folder and count as
//! unclassified. The status of a family states how far test2 supports it at
//! each rebuild level of `doc/BUILD_AND_VALIDATION.md`.
//!
//! The inventory reads only the path list. It does not parse resources and
//! does not compare data.

use lifestream_vfs::VFS;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Prefix of every virtual path of the game data.
const DATA_PREFIX: &str = "ff7/data/";

/// Support of a family at a rebuild level.
#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    /// test2 supports every resource of the family at this level.
    Done,
    /// test2 supports some content of the resources at this level.
    Partial,
    /// An approved plan adds support at this level.
    Planned,
    /// No support and no approved plan.
    Missing,
    /// The level does not apply to the family.
    NotApplicable,
}

impl Status {
    /// Returns the label of the status in reports.
    fn label(&self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Partial => "partial",
            Self::Planned => "planned",
            Self::Missing => "missing",
            Self::NotApplicable => "n/a",
        }
    }
}

/// Selects resource names inside a folder.
enum Name {
    /// Every name.
    Any,
    /// The name equals the text.
    Exact(&'static str),
    /// The name starts with the text.
    Prefix(&'static str),
    /// The name ends with the text.
    Suffix(&'static str),
    /// The name has no extension.
    Bare,
    /// A `battle.lgp` member: four lowercase letters, package then section.
    Package,
    /// The record member (`ab`) of a stage package, 370 to 459.
    StageRecord,
    /// A texture, part, or weapon member of a `magic.lgp` model package: extension `t`, `p`, or `w` and two digits.
    NamedSection,
    /// Every name in the folder and its subfolders.
    Tree,
}

/// Format family with its test2 owner and status per level.
pub struct Family {
    /// Family name in reports.
    pub name: &'static str,
    /// test2 module that owns the family, or `-` when no module does.
    pub owner: &'static str,
    /// Status of `decompile`: native data to source.
    pub decompile: Status,
    /// Status of the unit rebuild of the program units in the resources.
    pub unit: Status,
    /// Status of the container rebuild of the whole resource.
    pub container: Status,
    /// Status of `compile`: source to native data.
    pub compile: Status,
    /// Document with the decisions, schema, or evidence of the family, relative to the repository root.
    pub evidence: &'static str,
}

/// Assigns the resources of a folder to a family.
struct Rule {
    /// Folder below `ff7/data/` with a trailing slash; only [`Name::Tree`] matches subfolders.
    folder: &'static str,
    /// Names that the rule matches.
    name: Name,
    /// Family of the matched resources.
    family: Family,
}

impl Rule {
    /// Returns whether the rule matches a path below `ff7/data/`.
    fn matches(&self, path: &str) -> bool {
        let Some(name) = path.strip_prefix(self.folder) else {
            return false;
        };
        if name.contains('/') && !matches!(self.name, Name::Tree) {
            return false;
        }
        match self.name {
            Name::Tree => true,
            Name::Any => true,
            Name::Exact(text) => name == text,
            Name::Prefix(text) => name.starts_with(text),
            Name::Suffix(text) => name.ends_with(text),
            Name::Bare => !name.contains('.'),
            Name::Package => name.len() == 4 && name.bytes().all(|byte| byte.is_ascii_lowercase()),
            Name::NamedSection => {
                name.rsplit_once('.')
                    .is_some_and(|(_, extension)| match extension.as_bytes() {
                        [b't' | b'p' | b'w', a, b] => a.is_ascii_digit() && b.is_ascii_digit(),
                        _ => false,
                    })
            }
            Name::StageRecord => match name.as_bytes() {
                [a @ b'a'..=b'z', b @ b'a'..=b'z', b'a', b'b'] => {
                    // The two first letters give the package number in base 26.
                    let number = u16::from(a - b'a') * 26 + u16::from(b - b'a');
                    (370..460).contains(&number)
                }
                _ => false,
            },
        }
    }
}

/// Builds a family that test2 does not support at any level.
const fn missing(name: &'static str, evidence: &'static str) -> Family {
    Family {
        name,
        owner: "-",
        decompile: Status::Missing,
        unit: Status::NotApplicable,
        container: Status::Missing,
        compile: Status::Missing,
        evidence,
    }
}

/// Builds a family whose script language test2 decompiles, rebuilds, and compiles.
const fn language(name: &'static str, owner: &'static str, evidence: &'static str) -> Family {
    Family {
        name,
        owner,
        decompile: Status::Done,
        unit: Status::Done,
        container: Status::NotApplicable,
        compile: Status::Done,
        evidence,
    }
}

/// Builds a family without program units that test2 decompiles, rebuilds, and compiles.
const fn asset(name: &'static str, owner: &'static str, evidence: &'static str) -> Family {
    Family {
        name,
        owner,
        decompile: Status::Done,
        unit: Status::NotApplicable,
        container: Status::Done,
        compile: Status::Done,
        evidence,
    }
}

/// Document of the field family.
const FIELD_FAMILY: &str = "test2/doc/FIELD_FAMILY.md";

/// Document of the battle data family.
const BATTLE_DATA_FAMILY: &str = "test2/doc/BATTLE_DATA_FAMILY.md";

/// Document of the battle effect family.
const BATTLE_EFFECTS_FAMILY: &str = "test2/doc/BATTLE_EFFECTS_FAMILY.md";

/// Document of the music and movie family.
const MEDIA_FAMILY: &str = "test2/doc/MEDIA_FAMILY.md";

/// Document of the sound effect family.
const SOUND_FAMILY: &str = "test2/doc/SOUND_FAMILY.md";

/// Document of the menu resource family.
const MENU_FAMILY: &str = "test2/doc/MENU_FAMILY.md";

/// Document of the credits family.
const CREDITS_FAMILY: &str = "test2/doc/CREDITS_FAMILY.md";

/// Document of the remaining resources.
const REMAINING_FAMILY: &str = "test2/doc/REMAINING_FAMILY.md";

/// Document of the world map family.
const WORLD_MAP_FAMILY: &str = "test2/doc/WORLD_MAP_FAMILY.md";

/// Document of the battle model family.
const BATTLE_MODELS_FAMILY: &str = "test2/doc/BATTLE_MODELS_FAMILY.md";

/// Document of the field model family.
const FIELD_MODELS_FAMILY: &str = "test2/doc/FIELD_MODELS_FAMILY.md";

/// Document of the families without a family document.
const COVERAGE: &str = "test2/doc/FORMAT_COVERAGE.md";

/// Lists the family rules in match order.
const RULES: &[Rule] = &[
    Rule {
        folder: "field/",
        name: Name::Exact("maplist"),
        family: asset("Field registration", "lang::field", FIELD_FAMILY),
    },
    Rule {
        folder: "field/",
        name: Name::Exact("flevel.siz"),
        family: asset("Field registration", "lang::field", FIELD_FAMILY),
    },
    Rule {
        folder: "field/",
        name: Name::Suffix(".tut"),
        family: language(
            "Tutorials",
            "lang::tutorial",
            "test2/doc/languages/TUTORIAL.md",
        ),
    },
    Rule {
        folder: "field/",
        name: Name::Bare,
        family: Family {
            name: "Field files",
            owner: "lang::field",
            decompile: Status::Done,
            unit: Status::Done,
            container: Status::Done,
            compile: Status::Done,
            evidence: FIELD_FAMILY,
        },
    },
    Rule {
        folder: "field/",
        name: Name::Any,
        family: asset("Field models", "asset::model", FIELD_MODELS_FAMILY),
    },
    Rule {
        folder: "lang-en/battle/",
        name: Name::Prefix("camdat"),
        family: language(
            "Battle camera banks",
            "lang::camera",
            "test2/doc/languages/CAMERA.md",
        ),
    },
    Rule {
        folder: "lang-en/battle/",
        name: Name::Exact("co.bin"),
        family: asset(
            "Battle Square handicaps",
            "asset::battle_square",
            REMAINING_FAMILY,
        ),
    },
    Rule {
        folder: "lang-en/battle/",
        name: Name::Exact("scene.bin"),
        family: Family {
            name: "Scene archive",
            owner: "lang::battle_ai",
            decompile: Status::Done,
            unit: Status::Done,
            container: Status::Done,
            compile: Status::Done,
            evidence: BATTLE_DATA_FAMILY,
        },
    },
    Rule {
        folder: "lang-en/kernel/",
        name: Name::Exact("kernel.bin"),
        family: Family {
            name: "Kernel gameplay",
            owner: "lang::battle_ai",
            decompile: Status::Done,
            unit: Status::Done,
            container: Status::Done,
            compile: Status::Done,
            evidence: BATTLE_DATA_FAMILY,
        },
    },
    Rule {
        folder: "lang-en/kernel/",
        name: Name::Exact("kernel2.bin"),
        family: asset("Kernel text", "asset::kernel", BATTLE_DATA_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::StageRecord,
        family: asset("Battle models", "asset::battle_model", BATTLE_MODELS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Suffix("ab"),
        family: Family {
            name: "Battle actor members",
            owner: "lang::actor",
            decompile: Status::Done,
            unit: Status::Done,
            container: Status::Done,
            compile: Status::Done,
            evidence: "test2/doc/languages/ACTOR.md",
        },
    },
    Rule {
        folder: "battle/",
        name: Name::Suffix(".b"),
        family: Family {
            name: "Battle actor members",
            owner: "lang::actor",
            decompile: Status::Done,
            unit: Status::Done,
            container: Status::Done,
            compile: Status::Done,
            evidence: "test2/doc/languages/ACTOR.md",
        },
    },
    Rule {
        folder: "battle/",
        name: Name::Package,
        family: asset("Battle models", "asset::battle_model", BATTLE_MODELS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Exact("bomb_a.shp"),
        family: missing("Development leftovers", BATTLE_EFFECTS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Exact("honou.anm"),
        family: missing("Development leftovers", BATTLE_EFFECTS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Suffix(".d"),
        family: asset("Battle models", "asset::battle_model", BATTLE_MODELS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Suffix(".a00"),
        family: asset("Battle models", "asset::battle_model", BATTLE_MODELS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::NamedSection,
        family: asset("Battle models", "asset::battle_model", BATTLE_MODELS_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Any,
        family: asset(
            "Battle effects",
            "asset::battle_effect",
            BATTLE_EFFECTS_FAMILY,
        ),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".ev"),
        family: language(
            "World events",
            "lang::world",
            "test2/doc/languages/WORLD.md",
        ),
    },
    Rule {
        folder: "wm/",
        name: Name::Exact("mes"),
        family: language(
            "World messages",
            "lang::world",
            "test2/doc/languages/WORLD.md",
        ),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".hrc"),
        family: asset("World models", "asset::model", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".rsd"),
        family: asset("World models", "asset::model", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".p"),
        family: asset("World models", "asset::model", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".a"),
        family: asset("World models", "asset::model", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "wm/",
        name: Name::Suffix(".tex"),
        family: asset("World models", "asset::model", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "wm/",
        name: Name::Any,
        family: asset("World map", "asset::world_map", WORLD_MAP_FAMILY),
    },
    Rule {
        folder: "battle/",
        name: Name::Tree,
        family: asset(
            "Battle effects",
            "asset::battle_effect",
            BATTLE_EFFECTS_FAMILY,
        ),
    },
    Rule {
        folder: "lang-en/kernel/",
        name: Name::Exact("window.bin"),
        family: asset("Menu resources", "asset::menu", MENU_FAMILY),
    },
    Rule {
        folder: "menu/",
        name: Name::Tree,
        family: asset("Menu resources", "asset::menu", MENU_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Suffix(".cam"),
        family: asset("Movies", "asset::movie", MEDIA_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Exact("list.txt"),
        family: missing("Development leftovers", MEDIA_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Exact("people.bin"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Prefix("font"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Prefix("after_1"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Prefix("ff7logo"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Prefix("name"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Prefix("opback"),
        family: asset("Credits", "asset::credits", CREDITS_FAMILY),
    },
    Rule {
        folder: "cd/",
        name: Name::Tree,
        family: asset(
            "Disc change and game over screens",
            "asset::disc",
            REMAINING_FAMILY,
        ),
    },
    Rule {
        folder: "movies/",
        name: Name::Exact("list.txt"),
        family: missing("Development leftovers", MEDIA_FAMILY),
    },
    Rule {
        folder: "movies/",
        name: Name::Tree,
        family: asset("Movies", "asset::movie", MEDIA_FAMILY),
    },
    Rule {
        folder: "lang-en/movies/",
        name: Name::Tree,
        family: asset("Movies", "asset::movie", MEDIA_FAMILY),
    },
    Rule {
        folder: "minigame/",
        name: Name::Tree,
        family: missing("Minigames", COVERAGE),
    },
    Rule {
        folder: "midi/",
        name: Name::Tree,
        family: missing("MIDI music (unused)", MEDIA_FAMILY),
    },
    Rule {
        folder: "music/",
        name: Name::Tree,
        family: asset("Music", "asset::music", MEDIA_FAMILY),
    },
    Rule {
        folder: "music_ogg/",
        name: Name::Tree,
        family: asset("Music", "asset::music", MEDIA_FAMILY),
    },
    Rule {
        folder: "sound/",
        name: Name::Tree,
        family: asset("Sound effects", "asset::sound", SOUND_FAMILY),
    },
    Rule {
        folder: "fonts/",
        name: Name::Tree,
        family: missing("Launcher font (not read by the game)", COVERAGE),
    },
    Rule {
        folder: "xarch/",
        name: Name::Tree,
        family: missing("Steam achievement icons (not read by the game)", COVERAGE),
    },
];

/// Family of a path that no rule matches.
const UNCLASSIFIED: Family = missing("Unclassified", COVERAGE);

/// Resource of the game data with its family.
pub struct Resource {
    /// Path below `ff7/data/`.
    pub path: String,
    /// Family of the resource.
    pub family: &'static Family,
    /// Top-level folder for unclassified resources; empty for classified ones.
    pub folder: String,
}

/// Returns every resource of the game data, sorted by path.
pub fn resources(vfs: &VFS) -> Vec<Resource> {
    let mut resources: Vec<Resource> = vfs
        .file_list()
        .map(|path| {
            let path = path.as_str();
            let path = path.strip_prefix(DATA_PREFIX).unwrap_or(path).to_string();
            match RULES.iter().find(|rule| rule.matches(&path)) {
                Some(rule) => Resource {
                    path,
                    family: &rule.family,
                    folder: String::new(),
                },
                None => Resource {
                    folder: path.split('/').next().unwrap_or("").to_string(),
                    path,
                    family: &UNCLASSIFIED,
                },
            }
        })
        .collect();
    resources.sort_by(|a, b| a.path.cmp(&b.path));
    resources
}

/// Returns the family label of a resource, with the folder for unclassified resources.
fn label(resource: &Resource) -> String {
    match resource.folder.is_empty() {
        true => resource.family.name.to_string(),
        false => format!("{} ({})", resource.family.name, resource.folder),
    }
}

/// Renders the table row cells of a family after its name.
fn cells(family: &Family) -> String {
    format!(
        "{} | {} | {} | {} | {} | {}",
        family.owner,
        family.decompile.label(),
        family.unit.label(),
        family.container.label(),
        family.compile.label(),
        family.evidence,
    )
}

/// Renders the summary table: a row per family with its resource count.
pub fn summary(resources: &[Resource]) -> String {
    let mut families: BTreeMap<String, (usize, &Family)> = BTreeMap::new();
    for resource in resources {
        families
            .entry(label(resource))
            .or_insert((0, resource.family))
            .0 += 1;
    }
    let mut text = String::from(
        "| Family | Resources | Owner | Decompile | Unit rebuild | Container rebuild | Compile | Evidence |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for (name, (count, family)) in &families {
        // Writing to a `String` does not fail.
        let _ = writeln!(text, "| {name} | {count} | {} |", cells(family));
    }
    text
}

/// Renders the inventory document: the summary and a row per resource.
pub fn markdown(resources: &[Resource]) -> String {
    let mut text = format!(
        "# Resource inventory\n\n{} resources below `{DATA_PREFIX}`.\n\n## Families\n\n{}\n## Resources\n\n\
         | Path | Family | Owner | Decompile | Unit rebuild | Container rebuild | Compile | Evidence |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        resources.len(),
        summary(resources),
    );
    for resource in resources {
        // Writing to a `String` does not fail.
        let _ = writeln!(
            text,
            "| {} | {} | {} |",
            resource.path,
            label(resource),
            cells(resource.family)
        );
    }
    text
}
