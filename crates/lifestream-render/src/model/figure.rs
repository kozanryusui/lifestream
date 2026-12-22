//! Playable characters as figures: a skeleton with its stand, walk and run clips.
//!
//! A game with a selectable leader shows a character where the game data has
//! another one. [`Figure::clip`] gives the new figure a clip for each clip of
//! the replaced one:
//!
//! | Clip of the replaced figure | Clip that plays |
//! | --- | --- |
//! | stand, walk or run of a character | the same action of the new figure |
//! | other, both figures have human skeletons | the clip, converted by joint name |
//! | other, for Red XIII or Cait Sith | the own stand clip in the original length |
//!
//! Callers wait for clips and play parts of them, so every replacement of a
//! special clip has as many frames as the original. Skeletons and clips are
//! field model files. World models of characters have the same joints, so
//! their clips convert too.

use anyhow::{ensure, Context, Result};
use lifestream_formats::{common::geometry::VectorF32, AnimationFrame, CharacterId, A, HRC};
use lifestream_vfs::VFS;

/// Clips that a figure has of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Standing loop.
    Stand,
    /// Walking loop.
    Walk,
    /// Running loop.
    Run,
}

/// A character in one of its outfits.
#[derive(Debug)]
pub struct Figure {
    /// Character that the skeleton shows.
    pub character: CharacterId,
    /// Upper-case skeleton file stem.
    pub skeleton: &'static str,
    /// Clip file stems of stand, walk and run.
    clips: [&'static str; 3],
    /// Whether the skeleton has the human joints, so that clips convert.
    human: bool,
}

/// Playable characters in their usual outfit.
pub const FIGURES: [Figure; 10] = [
    figure(CharacterId::Cloud, "AAAA", ["ACFE", "AAFF", "AAGA"], true),
    figure(CharacterId::Barret, "ACGD", ["ADCB", "ADCC", "ADCD"], true),
    figure(CharacterId::Tifa, "AAGB", ["ABCD", "ABCE", "ABCF"], true),
    figure(CharacterId::Aeris, "AUFF", ["AVBF", "AVCA", "AVCB"], true),
    figure(
        CharacterId::RedXIII,
        "ADDA",
        ["AEAE", "AEAF", "AEBA"],
        false,
    ),
    figure(CharacterId::Yuffie, "ABJB", ["ACFB", "ACFC", "ACFD"], true),
    figure(
        CharacterId::CaitSith,
        "AEBC",
        ["AEHA", "AEHB", "AEHC"],
        false,
    ),
    figure(CharacterId::Vincent, "AEHD", ["AFDF", "AFEA", "AFEB"], true),
    figure(CharacterId::Cid, "ABDA", ["ABIE", "ABIF", "ABJA"], true),
    figure(
        CharacterId::Sephiroth,
        "BKHD",
        ["BLDD", "BBGC", "BBGD"],
        true,
    ),
];

/// Characters in a dress, in the order in which they wear it.
pub const DRESSES: [Figure; 3] = [
    figure(CharacterId::Cloud, "DLFB", ["DMBB", "DMBC", "DMBD"], true),
    figure(CharacterId::Tifa, "AXJA", ["ABCD", "ABCE", "ABCF"], true),
    figure(CharacterId::Aeris, "AZBB", ["AVBF", "AVCA", "AVCB"], true),
];

/// Second stand and walk clips of Cloud and Sephiroth.
const OTHER_CLIPS: [(&str, Action); 2] = [("AAFE", Action::Stand), ("EHJC", Action::Walk)];

const fn figure(
    character: CharacterId,
    skeleton: &'static str,
    clips: [&'static str; 3],
    human: bool,
) -> Figure {
    Figure {
        character,
        skeleton,
        clips,
        human,
    }
}

/// Returns the usual figure of a character.
pub fn usual(character: CharacterId) -> Option<&'static Figure> {
    FIGURES.iter().find(|figure| figure.character == character)
}

/// Returns the usual or dressed figure of a skeleton file.
pub fn of_skeleton(name: &str) -> Option<&'static Figure> {
    let name = stem(name);
    FIGURES
        .iter()
        .chain(&DRESSES)
        .find(|figure| figure.skeleton == name)
}

impl Figure {
    /// Loads the replacement of a field clip that `original` plays.
    pub fn clip(&self, vfs: &VFS, original: &Figure, name: &str) -> Result<A> {
        let name = stem(name);
        match action(&name) {
            Some(action) => self.action(vfs, action),
            None => self.convert(vfs, original, load(vfs, &name)?),
        }
    }

    /// Loads the clip of an action.
    pub fn action(&self, vfs: &VFS, action: Action) -> Result<A> {
        load(vfs, self.clip_stem(action))
    }

    /// Returns the clip file stem of an action.
    fn clip_stem(&self, action: Action) -> &'static str {
        let [stand, walk, run] = self.clips;
        match action {
            Action::Stand => stand,
            Action::Walk => walk,
            Action::Run => run,
        }
    }

    /// Converts a special clip that `original` plays.
    pub fn convert(&self, vfs: &VFS, original: &Figure, source: A) -> Result<A> {
        let stand = self.action(vfs, Action::Stand)?;
        let original_stand = original.action(vfs, Action::Stand)?;
        if !original.human || !self.human {
            return hold(source, &original_stand, &stand);
        }
        let from = hrc(vfs, original.skeleton)?;
        let to = hrc(vfs, self.skeleton)?;
        convert(source, &from, &to, &original_stand, &stand)
    }
}

/// Returns the action of a clip that a character has of its own.
fn action(name: &str) -> Option<Action> {
    if let Some((_, action)) = OTHER_CLIPS.iter().find(|(other, _)| *other == name) {
        return Some(*action);
    }
    FIGURES.iter().chain(&DRESSES).find_map(|figure| {
        [Action::Stand, Action::Walk, Action::Run]
            .into_iter()
            .find(|action| figure.clip_stem(*action) == name)
    })
}

/// Returns the upper-case file name without its extension.
fn stem(name: &str) -> String {
    name.split('.').next().unwrap_or(name).to_ascii_uppercase()
}

/// Loads a clip by file stem.
fn load(vfs: &VFS, name: &str) -> Result<A> {
    vfs.get_parsed::<A>(&format!("ff7/data/field/{name}.a"))
}

/// Loads a skeleton by file stem.
fn hrc(vfs: &VFS, name: &str) -> Result<HRC> {
    vfs.get_parsed::<HRC>(&format!("ff7/data/field/{name}.hrc"))
}

/// Returns the first frame of a stand clip.
fn first(stand: &A) -> Result<&AnimationFrame> {
    stand.frames.first().context("stand clip has no frames")
}

/// Repeats a stand clip for the length of a special clip.
///
/// The root follows the special clip where it differs from the replaced
/// stand clip, for example in a jump or on a chocobo. It never goes below the
/// own standing height, because a figure that does not lie down would sink
/// into the ground.
fn hold(source: A, original_stand: &A, stand: &A) -> Result<A> {
    let origin = first(original_stand)?.root_joint_translation;
    first(stand)?;
    let frames = source
        .frames
        .iter()
        .zip(stand.frames.iter().cycle())
        .map(|(frame, own)| {
            let (moved, base) = (frame.root_joint_translation, own.root_joint_translation);
            AnimationFrame {
                root_joint_rotation: own.root_joint_rotation,
                root_joint_translation: VectorF32 {
                    x: base.x + moved.x - origin.x,
                    y: base.y + (moved.y - origin.y).max(0.0),
                    z: base.z + moved.z - origin.z,
                },
                joint_rotations: own.joint_rotations.clone(),
            }
        })
        .collect();
    Ok(A {
        rotation_order: stand.rotation_order,
        joint_count: stand.joint_count,
        frames,
    })
}

/// Converts a clip to another human skeleton.
///
/// Joints take the rotation of the joint with the same name. Joints that the
/// source lacks, such as hair and capes, move as in the stand clip. The root
/// translation scales with the ratio of the standing root heights, which keeps
/// the feet on the ground.
fn convert(source: A, from: &HRC, to: &HRC, original_stand: &A, stand: &A) -> Result<A> {
    let from_height = first(original_stand)?.root_joint_translation.y;
    let to_height = first(stand)?.root_joint_translation.y;
    ensure!(from_height != 0.0, "stand clip has no root height");
    ensure!(
        source.rotation_order == stand.rotation_order,
        "clips have different rotation orders"
    );
    let scale = to_height / from_height;
    let joints: Vec<Option<usize>> = to
        .joints
        .iter()
        .map(|joint| {
            from.joints
                .iter()
                .position(|other| other.name.eq_ignore_ascii_case(&joint.name))
        })
        .collect();
    let mut frames = Vec::with_capacity(source.frames.len());
    for (frame, own) in source.frames.iter().zip(stand.frames.iter().cycle()) {
        let joint_rotations = joints
            .iter()
            .enumerate()
            .map(|(joint, source)| {
                source
                    .and_then(|source| frame.joint_rotations.get(source))
                    .or_else(|| own.joint_rotations.get(joint))
                    .copied()
                    .context("clip lacks a joint")
            })
            .collect::<Result<_>>()?;
        let translation = &frame.root_joint_translation;
        frames.push(AnimationFrame {
            root_joint_rotation: frame.root_joint_rotation,
            root_joint_translation: VectorF32 {
                x: translation.x * scale,
                y: translation.y * scale,
                z: translation.z * scale,
            },
            joint_rotations,
        });
    }
    Ok(A {
        rotation_order: source.rotation_order,
        joint_count: u32::try_from(joints.len())?,
        frames,
    })
}
