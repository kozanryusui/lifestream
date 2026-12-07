//! Normalizes virtual paths and exposes borrowed path components.
//!
//! Paths use lowercase forward-slash separators without empty components.
//! Component access preserves empty paths and includes the parent's trailing slash.

use std::fmt::{Display, Formatter, Result as FmtResult};

/// Normalized path in the virtual game file namespace.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VFSPath(
    /// Lowercase path owned by this value, with forward-slash separators.
    String,
);

impl VFSPath {
    /// Normalizes case and separators and discards empty components.
    fn parse(path: &str) -> Self {
        Self(
            path.replace('\\', "/")
                .split('/')
                .filter(|s| !s.is_empty())
                .collect::<Vec<&str>>()
                .join("/")
                .to_lowercase(),
        )
    }

    /// Borrows the normalized path.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Borrows the last component, or an empty string for an empty path.
    pub fn filename(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or("")
    }

    /// Borrows the suffix after the filename's last dot, or an empty string.
    pub fn extension(&self) -> &str {
        self.filename()
            .rsplit_once('.')
            .map_or("", |(_, suffix)| suffix)
    }

    /// Borrows the parent including its trailing slash, or an empty string.
    pub fn parent(&self) -> &str {
        self.0.strip_suffix(self.filename()).unwrap_or("")
    }
}

impl Display for VFSPath {
    /// Formats the normalized path.
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

impl From<&String> for VFSPath {
    fn from(s: &String) -> VFSPath {
        VFSPath::parse(s)
    }
}

impl From<String> for VFSPath {
    fn from(s: String) -> VFSPath {
        VFSPath::from(&s)
    }
}

impl From<&str> for VFSPath {
    fn from(s: &str) -> VFSPath {
        VFSPath::parse(s)
    }
}

impl From<&VFSPath> for VFSPath {
    /// Clones a normalized virtual path.
    fn from(path: &VFSPath) -> VFSPath {
        path.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::VFSPath;

    #[test]
    fn test_parse_normalization() {
        let path = "FF7/DaTA/Test";
        let expected = "ff7/data/test";
        assert_eq!(VFSPath::parse(path).as_str(), expected);
    }

    #[test]
    fn test_parse_multiple_backslashes() {
        let path = "FF7/DaTA\\\\Test";
        let expected = "ff7/data/test";
        assert_eq!(VFSPath::parse(path).as_str(), expected);
    }

    #[test]
    fn test_parse_multiple_slashes() {
        let path = "FF7/DaTA////Test";
        let expected = "ff7/data/test";
        assert_eq!(VFSPath::parse(path).as_str(), expected);
    }

    #[test]
    fn test_parse_leading_slashes() {
        let path = "///FF7/DaTA/Test";
        let expected = "ff7/data/test";
        assert_eq!(VFSPath::parse(path).as_str(), expected);
    }

    #[test]
    fn test_parse_trailing_slashes() {
        let path = "FF7/DaTA/Test///";
        let expected = "ff7/data/test";
        assert_eq!(VFSPath::parse(path).as_str(), expected);
    }

    #[test]
    fn test_filename_from_path() {
        let path = VFSPath::parse("ff7/data/file.ext");
        assert_eq!(path.filename(), "file.ext");
    }

    #[test]
    fn test_filename_from_nested_path() {
        let path = VFSPath::parse("ff7/data/directory/nested/file.ext");
        assert_eq!(path.filename(), "file.ext");
    }

    #[test]
    fn test_filename_from_empty_path() {
        let path = VFSPath::parse("");
        assert_eq!(path.filename(), "");
    }

    #[test]
    fn test_extension() {
        let vfs_path = VFSPath::parse("ff7/data/file.ext");
        assert_eq!(vfs_path.extension(), "ext");
    }

    #[test]
    fn test_extension_with_no_extension() {
        let vfs_path = VFSPath::parse("ff7/data/file");
        assert_eq!(vfs_path.extension(), "");
    }

    #[test]
    fn test_extension_with_empty_path() {
        let vfs_path = VFSPath::parse("ff7/data/");
        assert_eq!(vfs_path.extension(), "");
    }

    #[test]
    fn test_parent() {
        assert_eq!(VFSPath::from("ff7/data/test").parent(), "ff7/data/");
        assert_eq!(VFSPath::from("ff7").parent(), "");
    }
}
