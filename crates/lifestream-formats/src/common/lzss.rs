//! Encodes the LZSS stream used by compressed field files, KERNEL2.BIN, and world terrain meshes.
//!
//! [`compress_lzss`] is the binary-tree encoder of Haruhiko Okumura's 1989
//! `lzss.c` with a zero-filled dictionary. It emits the same match choices
//! as the original tools: it reproduces all 1,360 stock world terrain
//! streams, `kernel2.bin`, and 696 of the 702 stock field files byte for
//! byte. [`compress_lzss_hash`] is the LZRW1-style hash encoder of the six
//! other field files. The output decodes with
//! [`super::compression::decompress_lzss`].

use anyhow::{Context, Result};

/// Selects the LZSS encoder of a compressed resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LzssEncoder {
    /// Okumura's binary-tree encoder, [`compress_lzss`].
    Reference,
    /// The LZRW1-style hash encoder, [`compress_lzss_hash`].
    Hash,
}

/// Compresses bytes with the selected encoder.
pub fn compress_lzss_with(input: &[u8], encoder: &LzssEncoder) -> Result<Vec<u8>> {
    match encoder {
        LzssEncoder::Reference => compress_lzss(input),
        LzssEncoder::Hash => compress_lzss_hash(input),
    }
}

/// Ring-buffer size; positions are 12-bit values.
const N: usize = 4096;
/// Maximum byte count of a back-reference.
const F: usize = 18;
/// Longest match that a literal still encodes better: matches need 3 bytes.
const THRESHOLD: usize = 2;
/// Tree index that marks a missing node.
const NIL: usize = N;

/// Holds the dictionary and the binary search trees of the encoder.
///
/// `text` has `N + F - 1` bytes: the first `F - 1` bytes repeat after `N`,
/// so comparisons may read `F - 1` bytes past a ring position. Node indexes
/// are below `N`; `NIL` and the 256 tree roots `N + 1 + byte` index the
/// extra slots of `dad` and `right`.
struct Encoder {
    /// Ring buffer with the mirrored head.
    text: Vec<u8>,
    /// Left child of each node.
    left: Vec<usize>,
    /// Right child of each node and of the 256 tree roots.
    right: Vec<usize>,
    /// Parent of each node.
    dad: Vec<usize>,
    /// Ring position of the longest match of the last insertion.
    match_position: usize,
    /// Length of the longest match of the last insertion.
    match_length: usize,
}

impl Encoder {
    /// Returns an encoder with a zero-filled dictionary and empty trees.
    fn new() -> Self {
        Self {
            text: vec![0; N + F - 1],
            left: vec![NIL; N + 1],
            right: vec![NIL; N + 257],
            dad: vec![NIL; N + 1],
            match_position: 0,
            match_length: 0,
        }
    }

    /// Inserts the string at ring position `r` and records its longest match.
    ///
    /// A string with a full-length match replaces the matched node in the tree.
    fn insert(&mut self, r: usize) {
        let mut ordering = 1i32;
        let mut p = N + 1 + usize::from(self.text[r]);
        self.left[r] = NIL;
        self.right[r] = NIL;
        self.match_length = 0;
        loop {
            if ordering >= 0 {
                if self.right[p] == NIL {
                    self.right[p] = r;
                    self.dad[r] = p;
                    return;
                }
                p = self.right[p];
            } else {
                if self.left[p] == NIL {
                    self.left[p] = r;
                    self.dad[r] = p;
                    return;
                }
                p = self.left[p];
            }
            let mut length = 1;
            while length < F {
                ordering = i32::from(self.text[r + length]) - i32::from(self.text[p + length]);
                if ordering != 0 {
                    break;
                }
                length += 1;
            }
            if length > self.match_length {
                self.match_position = p;
                self.match_length = length;
                if length >= F {
                    break;
                }
            }
        }
        // `p` matches all F bytes: `r` takes its place in the tree.
        self.dad[r] = self.dad[p];
        self.left[r] = self.left[p];
        self.right[r] = self.right[p];
        let (left, right) = (self.left[p], self.right[p]);
        self.dad[left] = r;
        self.dad[right] = r;
        let parent = self.dad[p];
        if self.right[parent] == p {
            self.right[parent] = r;
        } else {
            self.left[parent] = r;
        }
        self.dad[p] = NIL;
    }

    /// Removes node `p` from its tree.
    fn delete(&mut self, p: usize) {
        if self.dad[p] == NIL {
            return;
        }
        let q = if self.right[p] == NIL {
            self.left[p]
        } else if self.left[p] == NIL {
            self.right[p]
        } else {
            let mut q = self.left[p];
            if self.right[q] != NIL {
                while self.right[q] != NIL {
                    q = self.right[q];
                }
                let (parent, left) = (self.dad[q], self.left[q]);
                self.right[parent] = left;
                self.dad[left] = parent;
                self.left[q] = self.left[p];
                let left = self.left[p];
                self.dad[left] = q;
            }
            self.right[q] = self.right[p];
            let right = self.right[p];
            self.dad[right] = q;
            q
        };
        self.dad[q] = self.dad[p];
        let parent = self.dad[p];
        if self.right[parent] == p {
            self.right[parent] = q;
        } else {
            self.left[parent] = q;
        }
        self.dad[p] = NIL;
    }
}

/// Compresses bytes into an LZSS stream with a `u32` payload-size header.
///
/// Fails only when the payload exceeds `u32::MAX` bytes.
pub fn compress_lzss(input: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = Encoder::new();
    let mut payload = Vec::with_capacity(input.len() + input.len() / 8 + 1);
    let mut bytes = input.iter().copied();
    let mut group = vec![0u8];
    let mut mask = 1u8;
    let mut s = 0usize;
    let mut r = N - F;
    let mut length = 0usize;
    while length < F {
        let Some(byte) = bytes.next() else { break };
        encoder.text[r + length] = byte;
        length += 1;
    }
    if length > 0 {
        for back in 1..=F {
            encoder.insert(r - back);
        }
        encoder.insert(r);
    }
    while length > 0 {
        encoder.match_length = encoder.match_length.min(length);
        if encoder.match_length <= THRESHOLD {
            encoder.match_length = 1;
            group[0] |= mask;
            group.push(encoder.text[r]);
        } else {
            // The 12-bit position splits into a low byte and the high nibble of the second byte.
            let position = encoder.match_position;
            group.push((position & 0xff) as u8);
            group.push((((position >> 4) & 0xf0) | (encoder.match_length - (THRESHOLD + 1))) as u8);
        }
        mask = mask.wrapping_shl(1);
        if mask == 0 {
            payload.extend_from_slice(&group);
            group.clear();
            group.push(0);
            mask = 1;
        }
        let consumed = encoder.match_length;
        let mut step = 0;
        while step < consumed {
            let Some(byte) = bytes.next() else { break };
            encoder.delete(s);
            encoder.text[s] = byte;
            if s < F - 1 {
                encoder.text[s + N] = byte;
            }
            s = (s + 1) & (N - 1);
            r = (r + 1) & (N - 1);
            encoder.insert(r);
            step += 1;
        }
        while step < consumed {
            encoder.delete(s);
            s = (s + 1) & (N - 1);
            r = (r + 1) & (N - 1);
            length -= 1;
            if length > 0 {
                encoder.insert(r);
            }
            step += 1;
        }
    }
    if group.len() > 1 {
        payload.extend_from_slice(&group);
    }
    let payload_length = u32::try_from(payload.len()).context("LZSS payload exceeds u32")?;
    let mut output = Vec::with_capacity(payload.len() + 4);
    output.extend_from_slice(&payload_length.to_le_bytes());
    output.extend_from_slice(&payload);
    Ok(output)
}

/// Longest match of the hash encoder.
const HASH_MAX_MATCH: usize = 16;

/// Compresses bytes with the LZRW1-style hash encoder, with a `u32` payload-size header.
///
/// Each token start hashes its next three bytes into one of 4096 buckets
/// that holds the latest token start with that hash. A candidate at a
/// distance from 1 to 4095 gives a reference when at least 3 of up to 16
/// bytes match. The last 15 bytes are literals. Control bytes start at
/// `0xff`, and references clear their bit. Fails only when the payload
/// exceeds `u32::MAX` bytes.
pub fn compress_lzss_hash(input: &[u8]) -> Result<Vec<u8>> {
    let mut buckets: Vec<Option<usize>> = vec![None; 0x1000];
    let mut payload = Vec::with_capacity(input.len() + input.len() / 8 + 1);
    let mut position = 0usize;
    while position < input.len() {
        let control_position = payload.len();
        let mut control = 0xffu8;
        payload.push(control);
        for bit in 0..8 {
            if position >= input.len() {
                break;
            }
            let mut length = 0;
            let mut source = 0;
            if let Some(window) = input.get(position..position + HASH_MAX_MATCH) {
                let key = (u32::from(window[0]) << 8)
                    ^ (u32::from(window[1]) << 4)
                    ^ u32::from(window[2]);
                // The product wraps in 32 bits as in the original; only bits 4 to 15 are kept.
                let hash = ((key.wrapping_mul(40543) >> 4) & 0xfff) as usize;
                let candidate = buckets[hash].replace(position);
                if let Some(candidate) =
                    candidate.filter(|candidate| (1..=0xfff).contains(&(position - candidate)))
                {
                    length = (0..HASH_MAX_MATCH)
                        .take_while(|offset| input[candidate + offset] == window[*offset])
                        .count();
                    source = candidate;
                }
            }
            if length >= 3 {
                // The 12-bit ring position splits into a low byte and the high nibble of the second byte.
                let ring = (source + 0xfee) & 0xfff;
                payload.push((ring & 0xff) as u8);
                payload.push((((ring >> 4) & 0xf0) | (length - 3)) as u8);
                control &= !(1 << bit);
                position += length;
            } else {
                payload.push(input[position]);
                position += 1;
            }
        }
        payload[control_position] = control;
    }
    let payload_length = u32::try_from(payload.len()).context("LZSS payload exceeds u32")?;
    let mut output = Vec::with_capacity(payload.len() + 4);
    output.extend_from_slice(&payload_length.to_le_bytes());
    output.extend_from_slice(&payload);
    Ok(output)
}
