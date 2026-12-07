//! Reads, mutates, and writes FF7 LGP archive files.
//!
//! LGP (Large Game Package) archives are the primary asset container format
//! used by the PC version of Final Fantasy 7. Each archive bundles hundreds
//! of files (models, textures, animations, scripts, etc.) into a single file
//! with an indexed table of contents for fast random access. [`LGP`] keeps
//! unchanged members backed by their source file and owns inserted or replaced
//! member bytes. Canonical output regenerates every archive table.
//!
//! # Member cache
//!
//! Source members up to [`CACHE_MEMBER_LIMIT`] bytes are read from disk in
//! a single read and kept in a first-in, first-out cache of [`CACHE_BUDGET`]
//! bytes. [`LGP::get`] and [`LGP::open`] serve them from memory, so parsers
//! that seek inside a member and repeated loads of the same member do not read
//! the archive again. Larger members stream from the archive file.
//!
//! # Member lengths
//!
//! [`LGP::from_path`] reads only the archive tables at the start and the
//! footer at the end of the file. The length of a member is stored in a
//! 24-byte header in front of its payload. [`LGP::get`], [`LGP::open`] and the
//! writer read and bound-check this header when they access the member, so a
//! damaged member header fails at access and not when the archive opens.
//! Indexing an archive therefore costs a few reads, also on network storage.
//!
//! # Archive layout
//!
//! ```text
//! ┌──────────────┐
//! │ Company (12B) │  Header identifying the archive creator
//! │ File count    │
//! ├──────────────┤
//! │ TOC entries   │  Per-file: name (20B) + offset + directory index
//! ├──────────────┤
//! │ Lookup table  │  900 entries for fast name-based search
//! ├──────────────┤
//! │ Directory list│  Virtual directory structure for sub-paths
//! ├──────────────┤
//! │ File data … │  Raw file payloads at their recorded offsets
//! ├──────────────┤
//! │ Product (14B) │  Footer identifying the product
//! └──────────────┘
//! ```
//!
use self::writer::write_archive;
use anyhow::{anyhow, bail, Context, Result};
use binrw::{binread, io::BufReader, BinRead, NullString};
use log::{debug, error, info, trace, warn};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

mod hash;
mod layout;
mod writer;

/// Largest source member in bytes that the member cache keeps.
const CACHE_MEMBER_LIMIT: u64 = 8 << 20;
/// Total bytes of source members that the member cache keeps.
const CACHE_BUDGET: usize = 64 << 20;
/// Length in bytes of the member header in front of each payload: a 20-byte name and a `u32` length.
const MEMBER_HEADER_LEN: u64 = 24;
/// Buffer size in bytes for reading the archive tables, which take about 27 bytes per member.
const TABLE_BUFFER: usize = 64 << 10;

/// Keeps recently read source members in memory, evicting the oldest first.
#[derive(Default)]
struct MemberCache {
    /// Member bytes by absolute member header offset in the source archive.
    members: HashMap<u64, Arc<Vec<u8>>>,
    /// Member header offsets in insertion order, oldest first.
    order: VecDeque<u64>,
    /// Sum of the cached member lengths in bytes; at most [`CACHE_BUDGET`].
    bytes: usize,
}

impl MemberCache {
    /// Stores member bytes and evicts the oldest members beyond the budget.
    fn insert(&mut self, offset: u64, data: Arc<Vec<u8>>) {
        while self.bytes + data.len() > CACHE_BUDGET {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.members.remove(&oldest) {
                self.bytes -= evicted.len();
            }
        }
        self.bytes += data.len();
        self.order.push_back(offset);
        self.members.insert(offset, data);
    }
}

/// LGP archive that supports indexed reads, mutation, and canonical authoring.
pub struct LGP {
    /// Open source archive used by members that have not been replaced.
    source: Option<Mutex<std::fs::File>>,
    /// Physical source path when the archive was opened from disk.
    source_path: Option<PathBuf>,
    /// Source archive length in bytes before any in-memory mutation.
    source_len: Option<u64>,
    /// Archive creator identifier read from the header.
    company: String,
    /// Product identifier read from the footer.
    product: String,
    /// Logical member paths in source or insertion order.
    filenames: Vec<String>,
    /// Member storage indexed by lowercase logical path.
    file_index: HashMap<String, EntryMeta>,
    /// Optional lookup prefix applied by the VFS integration.
    virtual_root: Option<String>,
    /// Recently read source members.
    cache: Mutex<MemberCache>,
}

/// Identifies either source-backed or owned member bytes.
enum EntryMeta {
    /// References bytes in the archive opened by [`LGP::from_path`].
    Source {
        /// Absolute byte offset of the member header in the source archive.
        ///
        /// Loading checked that the header fits in the archive.
        header: u64,
    },
    /// Owns bytes inserted or replaced through the authoring API.
    Owned(
        /// Member payload bytes in archive units.
        Vec<u8>,
    ),
}

#[binread]
struct LGPReader {
    company: [u8; 12],
    file_count: u32,
    #[br(count = file_count)]
    toc: Vec<TOCEntry>,
    /// Lookup table of `(first TOC index, entry count)` pairs that the archive reader does not use.
    #[br(temp)]
    lut: [[u16; 2]; 900],
    directory_list_count: u16,
    #[br(count = usize::from(directory_list_count))]
    directory_list: Vec<DirectoryList>,
    #[br(seek_before = SeekFrom::End(-14))]
    product: [u8; 14],
}

#[binread]
/// Table-of-contents entry describing a file in the archive.
pub struct TOCEntry {
    #[br(pad_size_to = 20, map = |x: NullString| x.to_string().to_lowercase())]
    filename: String,
    /// Absolute byte offset of the member header.
    offset: u32,
    #[br(temp)]
    _unk: u8,
    directory_index: u16,
}

/// Member header in front of each payload.
#[derive(BinRead)]
struct MemberHeader {
    /// Payload length in bytes, after the 20-byte member name.
    #[br(pad_before = 20)]
    length: u32,
}

/// Location of a source member payload after its header was read.
enum SourceMember {
    /// Member bytes from the member cache.
    Cached(Arc<Vec<u8>>),
    /// Member larger than [`CACHE_MEMBER_LIMIT`] that streams from the archive.
    Stream {
        /// Absolute byte offset of the payload in the source archive.
        offset: u64,
        /// Payload length in bytes.
        length: u64,
    },
}

#[binread]
/// Directory list entry for virtual paths stored in the archive.
pub struct DirectoryList {
    #[br(temp)]
    directory_count: u16,
    #[br(count = usize::from(directory_count))]
    directories: Vec<Directory>,
}

#[derive(BinRead)]
/// Directory entry for a TOC file name.
pub struct Directory {
    #[br(pad_size_to = 128, map = |x: NullString| x.to_string())]
    directory: String,
    toc_index: u16,
}

impl LGP {
    /// Creates an empty archive with the standard company and product identifiers.
    pub fn new() -> Self {
        Self {
            source: None,
            source_path: None,
            source_len: None,
            company: "SQUARESOFT".to_owned(),
            product: "FINAL FANTASY7".to_owned(),
            filenames: Vec::new(),
            file_index: HashMap::new(),
            virtual_root: None,
            cache: Mutex::default(),
        }
    }

    /// Opens an archive from disk and indexes its table of contents.
    pub fn from_path<P: AsRef<std::path::Path>>(path: P) -> Result<Self> {
        let source_path = path.as_ref().to_path_buf();
        info!("parsing {:?}", source_path);
        let mut source = File::open(&source_path)
            .with_context(|| format!("failed to open LGP archive {:?}", source_path))?;
        let source_len = source
            .metadata()
            .with_context(|| format!("failed to get metadata for {:?}", source_path))?
            .len();
        let mut parser = BufReader::with_capacity(TABLE_BUFFER, &mut source);
        let mut reader = LGPReader::read_le(&mut parser)
            .with_context(|| format!("failed to parse LGP archive {:?}", source_path))?;
        drop(parser);

        for (i, entry) in reader.toc.iter_mut().enumerate() {
            if entry.directory_index == 0 {
                continue;
            }

            let dirlist = match reader
                .directory_list
                .get(entry.directory_index as usize - 1)
            {
                None => {
                    warn!(
                        "directory {:?} index out of bounds for file {:?}",
                        entry.directory_index as usize - 1,
                        entry.filename
                    );
                    continue;
                }
                Some(d) => d,
            };

            for dir in dirlist.directories.iter() {
                if dir.toc_index as usize == i {
                    entry.filename =
                        normalize_path(&format!("{0}/{1}", dir.directory, entry.filename));
                    debug!("assigned new name: {:?}", entry.filename)
                }
            }
        }

        for entry in reader.toc.iter_mut() {
            entry.filename = normalize_path(&entry.filename);
        }

        let company = decode_header_string(&reader.company)
            .context("invalid LGP company field in archive header")?;

        let product = decode_header_string(&reader.product)
            .context("invalid LGP product field in archive footer")?;

        let mut file_index = HashMap::with_capacity(reader.toc.len());
        for entry in reader.toc.iter() {
            let header = u64::from(entry.offset);
            validate_entry_bounds(source_len, header, MEMBER_HEADER_LEN).with_context(|| {
                format!(
                    "invalid LGP TOC entry for {:?} (header offset {})",
                    entry.filename, header
                )
            })?;

            if file_index
                .insert(entry.filename.clone(), EntryMeta::Source { header })
                .is_some()
            {
                warn!("duplicate LGP entry name encountered: {:?}", entry.filename);
            }
        }

        debug!("company: {:?}, product: {:?}", company, product);

        debug!(
            "number of files: {:?}, number of directory lists: {:?}",
            reader.file_count, reader.directory_list_count
        );

        let filenames = reader
            .toc
            .iter()
            .map(|entry| entry.filename.clone())
            .collect();
        let lgp = LGP {
            source: Some(Mutex::new(source)),
            source_path: Some(source_path),
            source_len: Some(source_len),
            company,
            product,
            filenames,
            file_index,
            virtual_root: None,
            cache: Mutex::default(),
        };

        trace!("file list: {:?}", lgp.file_list().collect::<Vec<_>>());

        Ok(lgp)
    }

    /// Sets a virtual root used for resolving lookups and listing files.
    ///
    /// Members already beginning with this root retain their path. Exact member
    /// names take precedence over root-relative lookup names.
    pub fn set_virtual_root<S: AsRef<str>>(&mut self, root: S) {
        let root = normalize_path(root.as_ref());
        debug!("setting LGP virtual root to {:?}", root);
        self.virtual_root = if root.is_empty() { None } else { Some(root) };
    }

    /// Loads a full file entry into memory.
    pub fn get(&self, filename: &str) -> Result<Vec<u8>> {
        let lookup = self.resolve_lookup_name(filename);
        match self.find_entry(filename, &lookup)? {
            EntryMeta::Owned(data) => Ok(data.clone()),
            EntryMeta::Source { header } => {
                debug!("loading file {:?}, header offset {:?}", filename, header);
                match self.source_member(&lookup, *header)? {
                    SourceMember::Cached(data) => Ok(data.to_vec()),
                    SourceMember::Stream { offset, length } => {
                        self.read_member(&lookup, offset, length)
                    }
                }
            }
        }
    }

    /// Resolves a source member from its header offset.
    ///
    /// Serves cached members without archive reads. On a cache miss, reads the
    /// member length and loads members up to [`CACHE_MEMBER_LIMIT`] bytes into
    /// the cache.
    fn source_member(&self, lookup: &str, header: u64) -> Result<SourceMember> {
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| anyhow!("LGP member cache lock poisoned"))?;
        if let Some(data) = cache.members.get(&header) {
            return Ok(SourceMember::Cached(data.clone()));
        }
        let length = self.member_length(lookup, header)?;
        let offset = header + MEMBER_HEADER_LEN;
        if length > CACHE_MEMBER_LIMIT {
            return Ok(SourceMember::Stream { offset, length });
        }
        let data = Arc::new(self.read_member(lookup, offset, length)?);
        cache.insert(header, data.clone());
        Ok(SourceMember::Cached(data))
    }

    /// Reads the payload length from a member header and checks that the payload fits in the archive.
    ///
    /// Loading validated that the header fits in the archive.
    fn member_length(&self, lookup: &str, header: u64) -> Result<u64> {
        let mut bytes = [0; MEMBER_HEADER_LEN as usize];
        let mut source = self.lock_source()?;
        source.seek(SeekFrom::Start(header))?;
        source
            .read_exact(&mut bytes)
            .with_context(|| format!("failed to read member header of {lookup:?}"))?;
        drop(source);
        let length = u64::from(MemberHeader::read_le(&mut io::Cursor::new(bytes))?.length);
        let offset = header + MEMBER_HEADER_LEN;
        let archive_size = self
            .source_len
            .context("source-backed LGP entry has no archive length")?;
        validate_entry_bounds(archive_size, offset, length).with_context(|| {
            format!("invalid LGP member {lookup:?} (offset {offset}, length {length})")
        })?;
        Ok(length)
    }

    /// Locks the source archive handle.
    fn lock_source(&self) -> Result<MutexGuard<'_, File>> {
        self.source
            .as_ref()
            .context("source-backed LGP entry has no source archive")?
            .lock()
            .map_err(|_| anyhow!("LGP source handle lock poisoned"))
    }

    /// Reads source member bytes from the archive file in a single read.
    ///
    /// [`LGP::member_length`] validated the member bounds against the archive length.
    fn read_member(&self, lookup: &str, offset: u64, length: u64) -> Result<Vec<u8>> {
        let mut source = self.lock_source()?;
        source.seek(SeekFrom::Start(offset))?;
        let mut buffer = vec![0; usize::try_from(length)?];
        source.read_exact(&mut buffer).with_context(|| {
            format!("entry {lookup:?} is truncated (offset {offset}, length {length})")
        })?;
        Ok(buffer)
    }

    /// Opens a streaming reader for a file entry.
    pub fn open(&self, filename: &str) -> Result<LGPEntryReader<'_>> {
        let lookup = self.resolve_lookup_name(filename);
        match self.find_entry(filename, &lookup)? {
            EntryMeta::Owned(data) => Ok(LGPEntryReader {
                source: LGPEntrySource::Owned(data),
                length: u64::try_from(data.len())?,
                position: 0,
            }),
            EntryMeta::Source { header } => match self.source_member(&lookup, *header)? {
                SourceMember::Cached(data) => Ok(LGPEntryReader {
                    length: u64::try_from(data.len())?,
                    source: LGPEntrySource::Cached(data),
                    position: 0,
                }),
                SourceMember::Stream { offset, length } => {
                    let source = self
                        .source
                        .as_ref()
                        .context("source-backed LGP entry has no source archive")?;
                    Ok(LGPEntryReader {
                        source: LGPEntrySource::Archive { source, offset },
                        length,
                        position: 0,
                    })
                }
            },
        }
    }

    /// Inserts a new member and rejects an existing logical path.
    pub fn insert<S: AsRef<str>>(&mut self, filename: S, data: Vec<u8>) -> Result<()> {
        let filename = normalize_path(filename.as_ref());
        if filename.is_empty() {
            bail!("LGP member path cannot be empty");
        }
        if self.file_index.contains_key(&filename) {
            bail!("LGP member {filename:?} already exists");
        }
        self.filenames.push(filename.clone());
        self.file_index.insert(filename, EntryMeta::Owned(data));
        Ok(())
    }

    /// Replaces an existing member and rejects a missing logical path.
    pub fn replace<S: AsRef<str>>(&mut self, filename: S, data: Vec<u8>) -> Result<()> {
        let filename = normalize_path(filename.as_ref());
        let entry = self
            .file_index
            .get_mut(&filename)
            .with_context(|| format!("LGP member {filename:?} does not exist"))?;
        *entry = EntryMeta::Owned(data);
        Ok(())
    }

    /// Writes all members as a canonical LGP archive to an empty writer.
    pub fn write<W: Write + Seek>(&self, writer: &mut W) -> Result<()> {
        write_archive(self, writer)
    }

    /// Returns an iterator over stored file names.
    pub fn file_list(&self) -> impl Iterator<Item = &str> {
        self.filenames.iter().map(String::as_str)
    }

    /// Returns file names with the virtual root applied once.
    pub fn virtual_file_list(&self) -> impl Iterator<Item = String> + '_ {
        self.file_list().map(|name| self.apply_virtual_root(name))
    }

    /// Returns the company string from the archive header.
    pub fn company(&self) -> &str {
        self.company.as_str()
    }

    /// Returns the product string from the archive footer.
    pub fn product(&self) -> &str {
        self.product.as_str()
    }

    /// Returns the source path, or [`None`] for an archive created by [`LGP::new`].
    pub fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    /// Returns the source byte length, or [`None`] for an archive created by [`LGP::new`].
    pub fn source_len(&self) -> Option<u64> {
        self.source_len
    }

    /// Returns a member payload length for internal archive layout generation.
    ///
    /// Reads the member header of source members.
    pub(crate) fn entry_len(&self, filename: &str) -> Result<u64> {
        match self
            .file_index
            .get(filename)
            .with_context(|| format!("LGP member {filename:?} does not exist"))?
        {
            EntryMeta::Source { header } => self.member_length(filename, *header),
            EntryMeta::Owned(data) => Ok(u64::try_from(data.len())?),
        }
    }

    /// Resolves a required member without applying the virtual root twice.
    fn find_entry(&self, requested: &str, lookup: &str) -> Result<&EntryMeta> {
        self.file_index.get(lookup).ok_or_else(|| {
            error!("\"{}\" not found in LGP", requested);
            anyhow!(
                "\"{}\" not found in LGP {:?} ({} indexed files)",
                requested,
                self.source_path,
                self.file_index.len()
            )
        })
    }

    fn resolve_lookup_name(&self, filename: &str) -> String {
        let normalized = normalize_path(filename);
        if self.file_index.contains_key(&normalized) {
            return normalized;
        }
        if let Some(root) = self.virtual_root.as_deref() {
            if normalized == root {
                return normalized;
            }
            if let Some(stripped) = normalized.strip_prefix(root) {
                if let Some(stripped) = stripped.strip_prefix('/') {
                    return stripped.to_owned();
                }
            }
        }

        normalized
    }

    fn apply_virtual_root(&self, name: &str) -> String {
        match self.virtual_root.as_deref() {
            Some(root)
                if name == root
                    || name
                        .strip_prefix(root)
                        .is_some_and(|suffix| suffix.starts_with('/')) =>
            {
                name.to_owned()
            }
            Some(root) => format!("{root}/{name}"),
            None => name.to_owned(),
        }
    }
}

/// Reader for a single entry within an LGP archive.
pub struct LGPEntryReader<'a> {
    /// Storage backing the current member payload.
    source: LGPEntrySource<'a>,
    /// Member payload length in bytes.
    length: u64,
    /// Current byte position relative to the member payload start.
    position: u64,
}

/// Selects the backing storage used by an entry reader.
enum LGPEntrySource<'a> {
    /// Reads a bounded range from an archive file handle.
    Archive {
        /// Shared archive file handle owned by [`LGP`].
        source: &'a Mutex<File>,
        /// Absolute byte offset of the member payload.
        offset: u64,
    },
    /// Reads member bytes owned by [`LGP`].
    Owned(&'a [u8]),
    /// Reads source member bytes from the member cache.
    Cached(Arc<Vec<u8>>),
}

impl Read for LGPEntryReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.length.saturating_sub(self.position);
        if remaining == 0 || buf.is_empty() {
            return Ok(0);
        }

        let max = remaining.min(buf.len() as u64) as usize;
        let bytes_read = match &self.source {
            LGPEntrySource::Archive { source, offset } => {
                let mut source = source
                    .lock()
                    .map_err(|_| io::Error::other("LGP source handle lock poisoned"))?;
                let read_offset = offset.checked_add(self.position).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "LGP read offset overflow")
                })?;
                source.seek(SeekFrom::Start(read_offset))?;
                source.read(&mut buf[..max])?
            }
            LGPEntrySource::Owned(data) => read_memory(data, self.position, &mut buf[..max])?,
            LGPEntrySource::Cached(data) => read_memory(data, self.position, &mut buf[..max])?,
        };
        self.position += bytes_read as u64;
        Ok(bytes_read)
    }
}

impl Seek for LGPEntryReader<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let length = i128::from(self.length);
        let current = i128::from(self.position);
        let next = match pos {
            SeekFrom::Start(offset) => i128::from(offset),
            SeekFrom::Current(offset) => current + i128::from(offset),
            SeekFrom::End(offset) => length + i128::from(offset),
        };

        if next < 0 || next > length {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "seek target {} outside LGP entry bounds [0, {}]",
                    next, self.length
                ),
            ));
        }

        self.position = next as u64;
        Ok(self.position)
    }
}

impl LGPEntryReader<'_> {
    /// Returns the number of bytes remaining in this entry.
    pub fn remaining(&self) -> u64 {
        self.length.saturating_sub(self.position)
    }
}

/// Copies member bytes from memory at `position` into `buf` and returns the copied length.
///
/// The caller limits `buf` to the bytes remaining in the member.
fn read_memory(data: &[u8], position: u64, buf: &mut [u8]) -> io::Result<usize> {
    let start = usize::try_from(position).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "LGP memory offset exceeds usize",
        )
    })?;
    let end = start
        .checked_add(buf.len())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "LGP memory range overflow"))?;
    let source = data.get(start..end).ok_or_else(|| {
        io::Error::new(io::ErrorKind::UnexpectedEof, "LGP memory range is invalid")
    })?;
    buf.copy_from_slice(source);
    Ok(buf.len())
}

/// Decodes a fixed archive identifier after removing NUL and space padding.
fn decode_header_string(raw: &[u8]) -> Result<String> {
    let decoded = std::str::from_utf8(raw).context("header field contains non-utf8 bytes")?;
    Ok(decoded.trim_matches(char::from(0)).trim().to_owned())
}

/// Normalizes an archive path to lowercase slash-separated components.
fn normalize_path(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<&str>>()
        .join("/")
        .to_lowercase()
}

/// Verifies that a member payload range fits within its source archive.
fn validate_entry_bounds(archive_size: u64, offset: u64, length: u64) -> Result<()> {
    let end = offset
        .checked_add(length)
        .context("entry offset/length overflow")?;
    if end > archive_size {
        bail!(
            "entry extends beyond archive bounds (offset {}, length {}, archive size {})",
            offset,
            length,
            archive_size
        );
    }

    Ok(())
}
