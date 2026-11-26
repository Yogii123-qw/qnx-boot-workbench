//! Image model: a parsed QNX IFS image plus the raw startup header
//! fields the parser validates away (version, flags2, zero fields).
//!
//! The `qnx-ifs` crate does the actual parsing and decompression. This
//! module owns the result so the rest of the tool never deals with
//! lifetimes, and it reads the raw startup header bytes directly so the
//! audit rules can report header problems as findings instead of a bare
//! parse failure.

use qnx_ifs::{
    Checksums, Compress, Endian, EntryKind, Image, ImageHeader, ParseOptions, StartupHeader,
};

use crate::error::{QnxBootError, Result};

/// Raw startup header fields, read straight from the image bytes.
/// `compress` is None when the flags1 compression bits hold a value the
/// format does not define.
#[derive(Debug, Clone)]
pub struct RawStartupHeader {
    pub offset: usize,
    pub version: u16,
    pub flags1: u8,
    pub flags2: u8,
    pub header_size: usize,
    pub machine: i16,
    pub startup_vaddr: u32,
    pub paddr_bias: u32,
    pub image_paddr: u32,
    pub ram_paddr: u32,
    pub ram_size: u32,
    pub startup_size: usize,
    pub stored_size: usize,
    pub imagefs_paddr: u32,
    pub imagefs_size: u32,
    pub preboot_size: u16,
    pub zeros_ok: bool,
    pub endian: Endian,
    pub compress: Option<Compress>,
    pub compress_bits: u8,
}

/// One directory entry, fully owned, with file contents copied in.
#[derive(Debug, Clone)]
pub struct OwnedEntry {
    pub path: String,
    pub raw_path: Vec<u8>,
    pub kind: OwnedKind,
    pub ino: u32,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub mtime: u32,
}

#[derive(Debug, Clone)]
pub enum OwnedKind {
    Dir,
    File {
        offset: usize,
        size: usize,
        bytes: Vec<u8>,
    },
    Symlink {
        target: String,
    },
    Char {
        dev: u32,
        rdev: u32,
    },
    Block {
        dev: u32,
        rdev: u32,
    },
    Fifo {
        dev: u32,
        rdev: u32,
    },
    Named {
        dev: u32,
        rdev: u32,
    },
    Socket {
        dev: u32,
        rdev: u32,
    },
}

impl OwnedKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            OwnedKind::Dir => "dir",
            OwnedKind::File { .. } => "file",
            OwnedKind::Symlink { .. } => "symlink",
            OwnedKind::Char { .. } => "char",
            OwnedKind::Block { .. } => "block",
            OwnedKind::Fifo { .. } => "fifo",
            OwnedKind::Named { .. } => "named",
            OwnedKind::Socket { .. } => "socket",
        }
    }
}

/// The parsed image filesystem, owned.
#[derive(Debug)]
pub struct ParsedImage {
    pub startup: Option<StartupHeader>,
    pub startup_offset: usize,
    pub header_offset: usize,
    pub header: ImageHeader,
    pub endian: Endian,
    pub entries: Vec<OwnedEntry>,
    pub omitted_dirents: usize,
    pub total_size: usize,
    pub startup_bytes: Vec<u8>,
    pub image_checksum: Option<Checksums>,
    pub startup_checksum: Option<Checksums>,
}

/// Everything the audit and inspect commands need.
#[derive(Debug)]
pub struct ImageModel {
    pub raw: Vec<u8>,
    pub raw_header: Option<RawStartupHeader>,
    pub parsed: Option<ParsedImage>,
    pub parse_error: Option<String>,
}

fn read_u16(bytes: &[u8], endian: Endian) -> u16 {
    match endian {
        Endian::Little => u16::from_le_bytes([bytes[0], bytes[1]]),
        Endian::Big => u16::from_be_bytes([bytes[0], bytes[1]]),
    }
}

fn read_u32(bytes: &[u8], endian: Endian) -> u32 {
    match endian {
        Endian::Little => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        Endian::Big => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
    }
}

/// Read the raw startup header at `offset`, if the magic matches.
/// Returns None when there is no startup header at that offset.
pub fn read_raw_startup_header(data: &[u8], offset: usize) -> Option<RawStartupHeader> {
    let bytes = data.get(offset..)?;
    if bytes.len() < 64 {
        return None;
    }
    let le_magic: [u8; 4] = [0xEB, 0x7E, 0xFF, 0x00];
    let be_magic: [u8; 4] = [0x00, 0xFF, 0x7E, 0xEB];
    if bytes[..4] != le_magic && bytes[..4] != be_magic {
        return None;
    }
    let flags1 = bytes[6];
    let endian = if flags1 & 0x02 != 0 {
        Endian::Big
    } else {
        Endian::Little
    };
    let compress_bits = (flags1 & 0x1c) >> 2;
    let compress = match compress_bits {
        0 => Some(Compress::None),
        1 => Some(Compress::Zlib),
        2 => Some(Compress::Lzo),
        3 => Some(Compress::Ucl),
        _ => None,
    };
    let zeros_ok = bytes[50..64].iter().all(|&b| b == 0);
    Some(RawStartupHeader {
        offset,
        version: read_u16(&bytes[4..6], endian),
        flags1,
        flags2: bytes[7],
        header_size: read_u16(&bytes[8..10], endian) as usize,
        machine: read_u16(&bytes[10..12], endian) as i16,
        startup_vaddr: read_u32(&bytes[12..16], endian),
        paddr_bias: read_u32(&bytes[16..20], endian),
        image_paddr: read_u32(&bytes[20..24], endian),
        ram_paddr: read_u32(&bytes[24..28], endian),
        ram_size: read_u32(&bytes[28..32], endian),
        startup_size: read_u32(&bytes[32..36], endian) as usize,
        stored_size: read_u32(&bytes[36..40], endian) as usize,
        imagefs_paddr: read_u32(&bytes[40..44], endian),
        imagefs_size: read_u32(&bytes[44..48], endian),
        preboot_size: read_u16(&bytes[48..50], endian),
        zeros_ok,
        endian,
        compress,
        compress_bits: flags1 & 0x1c,
    })
}

/// Load an image file from disk into the model.
///
/// The `qnx-ifs` parse runs in lenient mode for the startup header so
/// that reserve-field problems surface as audit findings instead of a
/// hard failure. When parsing fails entirely, the raw header (if any)
/// is still kept so the header rules can run.
pub fn load_image(path: &str) -> Result<ImageModel> {
    let raw = std::fs::read(path).map_err(|e| QnxBootError::Io(path.to_string(), e))?;
    Ok(load_image_bytes(raw))
}

pub fn load_image_bytes(raw: Vec<u8>) -> ImageModel {
    let raw_header = read_raw_startup_header(&raw, 0);
    let options = ParseOptions {
        limits: Default::default(),
        lenient_startup_header: true,
    };
    match Image::parse_with_options(&raw, &options) {
        Ok(image) => {
            let parsed = own_image(&image);
            ImageModel {
                raw,
                raw_header,
                parsed: Some(parsed),
                parse_error: None,
            }
        }
        Err(e) => ImageModel {
            raw,
            raw_header,
            parsed: None,
            parse_error: Some(e.to_string()),
        },
    }
}

fn own_image(image: &Image) -> ParsedImage {
    let entries = image
        .entries
        .iter()
        .map(|entry| {
            let kind = match &entry.kind {
                EntryKind::Dir => OwnedKind::Dir,
                EntryKind::File { offset, size } => OwnedKind::File {
                    offset: *offset,
                    size: *size,
                    bytes: image.file_bytes(entry).unwrap_or(&[]).to_vec(),
                },
                EntryKind::Symlink { target, .. } => OwnedKind::Symlink {
                    target: target.clone(),
                },
                EntryKind::Char { dev, rdev } => OwnedKind::Char {
                    dev: *dev,
                    rdev: *rdev,
                },
                EntryKind::Block { dev, rdev } => OwnedKind::Block {
                    dev: *dev,
                    rdev: *rdev,
                },
                EntryKind::Fifo { dev, rdev } => OwnedKind::Fifo {
                    dev: *dev,
                    rdev: *rdev,
                },
                EntryKind::Named { dev, rdev } => OwnedKind::Named {
                    dev: *dev,
                    rdev: *rdev,
                },
                EntryKind::Socket { dev, rdev } => OwnedKind::Socket {
                    dev: *dev,
                    rdev: *rdev,
                },
            };
            OwnedEntry {
                path: entry.path.clone(),
                raw_path: entry.raw_path.clone(),
                kind,
                ino: entry.ino,
                mode: entry.mode,
                uid: entry.uid,
                gid: entry.gid,
                mtime: entry.mtime,
            }
        })
        .collect();
    ParsedImage {
        startup: image.startup,
        startup_offset: image.startup_offset,
        header_offset: image.header_offset,
        header: image.image_header.clone(),
        endian: image.endian,
        entries,
        omitted_dirents: image.omitted_dirents.len(),
        total_size: image.total_size(),
        startup_bytes: image.startup_bytes().unwrap_or(&[]).to_vec(),
        image_checksum: image.image_checksum(),
        startup_checksum: image.startup_checksum(),
    }
}

/// Human-readable name for a compression value.
pub fn compress_name(compress: Compress) -> &'static str {
    match compress {
        Compress::None => "none",
        Compress::Zlib => "zlib",
        Compress::Lzo => "lzo1x",
        Compress::Ucl => "ucl",
    }
}

/// Human-readable name for a byte order.
pub fn endian_name(endian: Endian) -> &'static str {
    match endian {
        Endian::Little => "little-endian",
        Endian::Big => "big-endian",
    }
}
