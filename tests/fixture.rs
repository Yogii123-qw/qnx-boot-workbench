//! Byte-accurate synthetic IFS image builder for tests.
//!
//! Follows the documented on-disk layout (see SPEC.md section 2) and
//! the recipe the `qnx-ifs` crate uses in its own test fixtures, with
//! one improvement: the trailer checksums are computed correctly, so a
//! good fixture passes every audit rule.
//!
//! Shared by several test files; each compiles this module separately,
//! so unused helpers warn per file. Silence that: every helper is used
//! by at least one suite.
#![allow(dead_code)]

use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, value: u16) -> [u8; 2] {
        match self {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        }
    }
    fn u32(self, value: u32) -> [u8; 4] {
        match self {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Compress {
    None,
    Zlib,
}

fn align4(value: usize) -> usize {
    value.div_ceil(4) * 4
}

/// Negated wrapping sum of the 32-bit words in a region, the trailer
/// checksum rule mkifs uses.
fn checksum_region(bytes: &[u8], endian: Endian) -> u32 {
    let mut sum: u32 = 0;
    for chunk in bytes.as_chunks::<4>().0 {
        let word = match endian {
            Endian::Little => u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            Endian::Big => u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
        };
        sum = sum.wrapping_add(word);
    }
    sum.wrapping_neg()
}

#[derive(Clone, Debug)]
pub struct FixtureEntry {
    pub path: &'static str,
    pub kind: FixtureKind,
    pub mode: u32,
    pub ino: u32,
}

#[derive(Clone, Debug)]
pub enum FixtureKind {
    Dir,
    File { content: &'static [u8] },
    Symlink { target: &'static str },
    Char { dev: u32, rdev: u32 },
}

pub struct FixtureSpec {
    pub startup_endian: Endian,
    pub fs_endian: Endian,
    pub compress: Compress,
    pub machine: i16,
    pub mountpoint: &'static str,
    pub entries: Vec<FixtureEntry>,
    pub boot_ino: [u32; 4],
    pub script_ino: u32,
    pub image_size_override: Option<usize>,
}

pub const SHELL: &[u8] = b"#!/bin/sh\n";
pub const SCRIPT: &[u8] = b"display_msg \"boot\"\nreopen /dev/console\nwaitfor /dev/console 10\n";
pub const STARTUP_PROG: &[u8] = b"\x7fELFfake-startup!";
pub const PROCNTO_PROG: &[u8] = b"\x7fELFfake-procnto!";

impl Default for FixtureSpec {
    fn default() -> Self {
        FixtureSpec {
            startup_endian: Endian::Little,
            fs_endian: Endian::Little,
            compress: Compress::None,
            machine: 1,
            mountpoint: "/fs",
            entries: vec![
                FixtureEntry {
                    path: "",
                    kind: FixtureKind::Dir,
                    mode: 0o040755,
                    ino: 1,
                },
                FixtureEntry {
                    path: "bin",
                    kind: FixtureKind::Dir,
                    mode: 0o040755,
                    ino: 10,
                },
                FixtureEntry {
                    path: "bin/sh",
                    kind: FixtureKind::File { content: SHELL },
                    mode: 0o100755,
                    ino: 11,
                },
                FixtureEntry {
                    path: "bin/link",
                    kind: FixtureKind::Symlink { target: "/bin/sh" },
                    mode: 0o120777,
                    ino: 12,
                },
                FixtureEntry {
                    path: "bin/ls",
                    kind: FixtureKind::File {
                        content: b"fake-ls\n",
                    },
                    mode: 0o100755,
                    ino: 33,
                },
                FixtureEntry {
                    path: "dev",
                    kind: FixtureKind::Dir,
                    mode: 0o040755,
                    ino: 13,
                },
                FixtureEntry {
                    path: "dev/console",
                    kind: FixtureKind::Char {
                        dev: 0x1234,
                        rdev: 0x5678,
                    },
                    mode: 0o020600,
                    ino: 20,
                },
                FixtureEntry {
                    path: "startup-x86_64",
                    kind: FixtureKind::File {
                        content: STARTUP_PROG,
                    },
                    mode: 0o100755,
                    ino: 30,
                },
                FixtureEntry {
                    path: "procnto",
                    kind: FixtureKind::File {
                        content: PROCNTO_PROG,
                    },
                    mode: 0o100755,
                    ino: 31,
                },
                FixtureEntry {
                    path: ".script",
                    kind: FixtureKind::File { content: SCRIPT },
                    mode: 0o100644,
                    ino: 32,
                },
            ],
            boot_ino: [30, 31, 0, 0],
            script_ino: 32,
            image_size_override: None,
        }
    }
}

impl FixtureSpec {
    pub fn without(mut self, path: &str) -> Self {
        self.entries.retain(|e| e.path != path);
        if path == ".script" {
            self.script_ino = 0;
        }
        self
    }

    pub fn with_script(mut self, script: &'static [u8]) -> Self {
        for e in self.entries.iter_mut() {
            if e.path == ".script" {
                e.kind = FixtureKind::File { content: script };
            }
        }
        self
    }

    pub fn with_mode(mut self, path: &str, mode: u32) -> Self {
        for e in self.entries.iter_mut() {
            if e.path == path {
                e.mode = mode;
            }
        }
        self
    }

    pub fn with_symlink_target(mut self, path: &str, target: &'static str) -> Self {
        for e in self.entries.iter_mut() {
            if e.path == path {
                e.kind = FixtureKind::Symlink { target };
            }
        }
        self
    }

    pub fn with_duplicate_ino(mut self, path: &str, ino: u32) -> Self {
        for e in self.entries.iter_mut() {
            if e.path == path {
                e.ino = ino;
            }
        }
        self
    }

    pub fn add_symlink(mut self, path: &'static str, target: &'static str, ino: u32) -> Self {
        self.entries.push(FixtureEntry {
            path,
            kind: FixtureKind::Symlink { target },
            mode: 0o120777,
            ino,
        });
        self
    }

    pub fn add_entry(mut self, entry: FixtureEntry) -> Self {
        self.entries.push(entry);
        self
    }
}

fn attr(endian: Endian, size: u16, ino: u32, mode: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(24);
    v.extend_from_slice(&endian.u16(size));
    v.extend_from_slice(&endian.u16(0));
    v.extend_from_slice(&endian.u32(ino));
    v.extend_from_slice(&endian.u32(mode));
    v.extend_from_slice(&endian.u32(0));
    v.extend_from_slice(&endian.u32(0));
    v.extend_from_slice(&endian.u32(1));
    v
}

fn dirent_size(kind_fixed: usize, path: &str, target: Option<&str>) -> usize {
    let mut raw = kind_fixed + path.len() + 1;
    if let Some(target) = target {
        raw += target.len() + 1;
    }
    align4(raw)
}

fn dirent(
    endian: Endian,
    kind_fixed: usize,
    extra: &[u8],
    path: &str,
    target: Option<&str>,
    ino: u32,
    mode: u32,
) -> Vec<u8> {
    let size = dirent_size(kind_fixed, path, target);
    let mut v = Vec::with_capacity(size);
    v.extend_from_slice(&attr(endian, size as u16, ino, mode));
    v.extend_from_slice(extra);
    v.extend_from_slice(path.as_bytes());
    v.push(0);
    if let Some(target) = target {
        v.extend_from_slice(target.as_bytes());
        v.push(0);
    }
    v.resize(size, 0);
    v
}

fn file_extra(endian: Endian, offset: usize, size: usize) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&endian.u32(offset as u32));
    v.extend_from_slice(&endian.u32(size as u32));
    v
}

fn device_extra(endian: Endian, dev: u32, rdev: u32) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&endian.u32(dev));
    v.extend_from_slice(&endian.u32(rdev));
    v
}

/// Build the filesystem blob (uncompressed) for a spec.
pub fn build_filesystem(spec: &FixtureSpec) -> Vec<u8> {
    let endian = spec.fs_endian;
    let header_len = align4(88 + 1 + spec.mountpoint.len());

    // First pass: dirent sizes, so file data offsets are known.
    let mut sizes: Vec<usize> = Vec::new();
    for e in &spec.entries {
        let (kind_fixed, target) = match &e.kind {
            FixtureKind::Dir => (24, None),
            FixtureKind::File { .. } => (32, None),
            FixtureKind::Symlink { target } => (28, Some(*target)),
            FixtureKind::Char { .. } => (32, None),
        };
        sizes.push(dirent_size(kind_fixed, e.path, target));
    }
    let dir_area: usize = sizes.iter().sum();
    let data_offset = header_len + dir_area + 4;

    // File data layout, in entry order.
    let mut data_cursor = data_offset;
    let mut file_offsets: Vec<Option<(usize, usize)>> = Vec::new();
    for e in &spec.entries {
        match &e.kind {
            FixtureKind::File { content } => {
                file_offsets.push(Some((data_cursor, content.len())));
                data_cursor += align4(content.len());
            }
            _ => file_offsets.push(None),
        }
    }
    let image_size = data_cursor + 4;

    let mut fs = Vec::with_capacity(image_size);
    // Image header.
    fs.extend_from_slice(b"imagefs");
    fs.push(match endian {
        Endian::Little => 0x00,
        Endian::Big => 0x01,
    });
    let written_image_size = spec.image_size_override.unwrap_or(image_size);
    fs.extend_from_slice(&endian.u32(written_image_size as u32));
    fs.extend_from_slice(&endian.u32((header_len + dir_area + 4) as u32));
    fs.extend_from_slice(&endian.u32(header_len as u32));
    for ino in spec.boot_ino {
        fs.extend_from_slice(&endian.u32(ino));
    }
    fs.extend_from_slice(&endian.u32(spec.script_ino));
    fs.extend_from_slice(&endian.u32(0));
    for _ in 0..10 {
        fs.extend_from_slice(&endian.u32(0));
    }
    fs.extend_from_slice(&endian.u32(0));
    fs.extend_from_slice(spec.mountpoint.as_bytes());
    fs.push(0);
    fs.resize(header_len, 0);
    debug_assert_eq!(fs.len(), header_len);

    for (e, off) in spec.entries.iter().zip(file_offsets.iter()) {
        match &e.kind {
            FixtureKind::Dir => {
                fs.extend_from_slice(&dirent(endian, 24, &[], e.path, None, e.ino, e.mode));
            }
            FixtureKind::File { content } => {
                let (offset, _) = off.expect("file offset");
                fs.extend_from_slice(&dirent(
                    endian,
                    32,
                    &file_extra(endian, offset, content.len()),
                    e.path,
                    None,
                    e.ino,
                    e.mode,
                ));
            }
            FixtureKind::Symlink { target } => {
                let sym_offset = (e.path.len() + 1) as u16;
                let mut extra = Vec::new();
                extra.extend_from_slice(&endian.u16(sym_offset));
                extra.extend_from_slice(&endian.u16((target.len() + 1) as u16));
                fs.extend_from_slice(&dirent(
                    endian,
                    28,
                    &extra,
                    e.path,
                    Some(target),
                    e.ino,
                    e.mode,
                ));
            }
            FixtureKind::Char { dev, rdev } => {
                fs.extend_from_slice(&dirent(
                    endian,
                    32,
                    &device_extra(endian, *dev, *rdev),
                    e.path,
                    None,
                    e.ino,
                    e.mode,
                ));
            }
        }
    }
    fs.extend_from_slice(&[0u8; 4]); // dirent chain terminator
    debug_assert_eq!(fs.len(), data_offset);
    for (e, off) in spec.entries.iter().zip(file_offsets.iter()) {
        if let (FixtureKind::File { content }, Some((offset, _))) = (&e.kind, off) {
            debug_assert_eq!(fs.len(), *offset);
            fs.extend_from_slice(content);
            fs.resize(fs.len() + align4(content.len()) - content.len(), 0);
        }
    }
    debug_assert_eq!(fs.len(), image_size - 4);
    // Correct trailer checksum over [0, image_size - 4).
    let sum = checksum_region(&fs, endian);
    fs.extend_from_slice(&endian.u32(sum));
    debug_assert_eq!(fs.len(), image_size);
    fs
}

/// Wrap a filesystem blob in a startup header.
pub fn build_image(spec: &FixtureSpec) -> Vec<u8> {
    let fs = build_filesystem(spec);
    let endian = spec.startup_endian;
    let compress_flag: u8 = match spec.compress {
        Compress::None => 0x00,
        Compress::Zlib => 0x04,
    };
    let flags1: u8 = match endian {
        Endian::Little => 0x00,
        Endian::Big => 0x02,
    } | compress_flag;

    let (startup_size, payload): (usize, Vec<u8>) = match spec.compress {
        Compress::None => {
            // Startup program: 4 magic bytes plus the 4-byte trailer.
            let startup_size = 264usize;
            let mut program = Vec::with_capacity(8);
            program.extend_from_slice(b"\x7fELF");
            program.resize(8, 0);
            let mut payload = program;
            payload.extend_from_slice(&fs);
            (startup_size, payload)
        }
        Compress::Zlib => {
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&fs).expect("zlib write");
            let compressed = encoder.finish().expect("zlib finish");
            (260, compressed)
        }
    };
    let stored_size = 256
        + payload.len()
        + if spec.compress == Compress::None {
            0
        } else {
            4
        };

    // Startup header, 256 bytes.
    let mut header = Vec::with_capacity(256);
    match endian {
        Endian::Little => header.extend_from_slice(&[0xEB, 0x7E, 0xFF, 0x00]),
        Endian::Big => header.extend_from_slice(&[0x00, 0xFF, 0x7E, 0xEB]),
    }
    header.extend_from_slice(&endian.u16(1));
    header.push(flags1);
    header.push(0);
    header.extend_from_slice(&endian.u16(256));
    header.extend_from_slice(&endian.u16(spec.machine as u16));
    header.extend_from_slice(&endian.u32(0x0010_0000));
    header.extend_from_slice(&endian.u32(0));
    header.extend_from_slice(&endian.u32(0x0010_0000));
    header.extend_from_slice(&endian.u32(0x0010_0000));
    header.extend_from_slice(&endian.u32(0x1000));
    header.extend_from_slice(&endian.u32(startup_size as u32));
    header.extend_from_slice(&endian.u32(stored_size as u32));
    header.extend_from_slice(&endian.u32(0));
    header.extend_from_slice(&endian.u32(fs.len() as u32));
    header.extend_from_slice(&endian.u16(0));
    header.extend_from_slice(&[0u8; 14]);
    debug_assert_eq!(header.len(), 64);
    header.extend(std::iter::repeat_n(0u8, 192));
    debug_assert_eq!(header.len(), 256);

    let mut image = header;
    match spec.compress {
        Compress::None => {
            // Startup trailer: last 4 bytes of the program area.
            // Region [0, 260) covers the header plus "\x7fELF".
            let mut region = image.clone();
            region.extend_from_slice(b"\x7fELF");
            let sum = checksum_region(&region, endian);
            let mut payload = payload;
            payload[4..8].copy_from_slice(&endian.u32(sum));
            image.extend_from_slice(&payload);
        }
        Compress::Zlib => {
            let sum = checksum_region(&image, endian);
            image.extend_from_slice(&endian.u32(sum));
            image.extend_from_slice(&payload);
        }
    }
    debug_assert_eq!(image.len(), stored_size);
    image
}

/// The good little-endian image: every rule passes.
pub fn good_image() -> Vec<u8> {
    build_image(&FixtureSpec::default())
}

/// The good big-endian image.
pub fn good_image_be() -> Vec<u8> {
    build_image(&FixtureSpec {
        startup_endian: Endian::Big,
        fs_endian: Endian::Big,
        ..Default::default()
    })
}

/// The good zlib-compressed image.
pub fn good_image_zlib() -> Vec<u8> {
    build_image(&FixtureSpec {
        compress: Compress::Zlib,
        ..Default::default()
    })
}
