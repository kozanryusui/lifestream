//! Parser for FF7 skeleton definition files (`.hrc`).
//!
//! HRC files are plain-text files that define a model's skeletal hierarchy.
//! Each file contains a named skeleton with a list of joints. Joints form a
//! tree rooted at an implicit "root" joint (not stored in the file). Each
//! joint specifies:
//!
//! - Its parent joint name (`"root"` for top-level joints)
//! - A size (length) value — child joints are offset along the Z axis by
//!   their parent's size
//! - A list of RSD file names that attach mesh and texture data to the joint
//!
//! # File format
//!
//! ```text
//! :SKELETON ModelName
//! :BONES 1
//! # comment lines are ignored
//! JointName
//! ParentName
//! 12.5          <- joint size (float)
//! 2 mesh1 mesh2 <- RSD count followed by RSD base names
//! ```
//!
//! [`SkeletonFile`] is the lossless layer: it keeps the comments, the decimal
//! spelling of the lengths, and the line endings and writes the file back
//! byte for byte.
/// Lossless text layer.
#[path = "file.rs"]
mod file;
/// Text grammar and hierarchy validation.
#[path = "parse.rs"]
mod parse;

pub use file::{JointRecord, SkeletonFile};

use crate::Parsable;
use anyhow::Result;
use std::io::{Read, Seek};

/// Representation of an FF7 skeleton definition file (`.hrc`).
#[derive(Debug)]
pub struct HRC {
    /// The name of the model. Informative only and not used for anything else.
    pub name: String,
    /// The joints making up the model.
    ///
    /// The model's root joint is not listed explicitly in the HRC file and must
    /// be created by the user. It is a joint at (0, 0, 0) with no parent.
    pub joints: Vec<Joint>,
}

/// A joint entry in an `.hrc` skeleton file.
#[derive(Debug)]
pub struct Joint {
    /// The name of the joint. Used for referencing by other joints.
    pub name: String,
    /// The name of the parent joint of this joint.
    ///
    /// If `"root"` is specified, the joint's parent is the implicit root joint.
    pub parent_name: String,
    /// Finite joint length in model units; children are offset along the parent's Z axis.
    pub size: f32,
    /// Link to the parent joint.
    pub parent_joint: ParentJoint,
    /// List of file names of RSD files associated with this joint, without the `.rsd` extension.
    /// The RSDs contain further information regarding the model's mesh and textures.
    pub rsds: Vec<String>,
}

/// Relationship between a joint and its parent in the skeleton hierarchy.
#[derive(Debug)]
pub enum ParentJoint {
    /// The parent joint of this joint is the implicit root joint.
    Root,
    /// The parent joint of this joint is the joint at the given index in the vector HRC::joints.
    Joint(
        /// Validated index into [`HRC::joints`].
        usize,
    ),
}

impl Parsable for SkeletonFile {
    /// Recognizes skeleton definition files.
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("hrc")
    }

    /// Reads a skeleton file with its exact text layout.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut source = String::new();
        reader.read_to_string(&mut source)?;
        Self::parse(&source)
    }
}

impl Parsable for HRC {
    /// Recognizes skeleton definition files.
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("hrc")
    }

    /// Reads and validates skeleton records and their parent graph.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut source = String::new();
        reader.read_to_string(&mut source)?;
        parse::parse_skeleton(&source)
    }
}
