//! The audit rules. Each rule is a pure function over the image model.
//! Rules that only need the raw startup header still run when the full
//! parse failed, so a damaged image gets specific findings instead of
//! one opaque error.

use std::collections::HashMap;

use crate::audit::{Finding, Severity};
use crate::image::{ImageModel, OwnedKind};

fn err(id: &'static str, title: &str, evidence: String, fix: &str) -> Finding {
    Finding::new(id, Severity::Error, title, evidence, fix)
}

fn warn(id: &'static str, title: &str, evidence: String, fix: &str) -> Finding {
    Finding::new(id, Severity::Warning, title, evidence, fix)
}

fn note(id: &'static str, title: &str, evidence: String, fix: &str) -> Finding {
    Finding::new(id, Severity::Note, title, evidence, fix)
}

/// Run every rule that applies to this model.
pub fn run_all(model: &ImageModel, out: &mut Vec<Finding>) {
    raw_header_rules(model, out);
    if model.parsed.is_none() {
        if let Some(e) = &model.parse_error {
            out.push(note(
                "PARSE_FAILED",
                "Image could not be fully parsed",
                format!("parser error: {e}"),
                "Fix the header problems above, then re-run the audit.",
            ));
        }
        return;
    }
    full_rules(model, out);
}

fn raw_header_rules(model: &ImageModel, out: &mut Vec<Finding>) {
    let Some(h) = &model.raw_header else {
        return;
    };
    if h.version != 1 {
        out.push(err(
            "HDR_BAD_VERSION",
            "Startup header version is not 1",
            format!("version field is {}, expected 1", h.version),
            "Rebuild the image with mkifs 8.0; the header version must be 1.",
        ));
    }
    if h.flags2 != 0 {
        out.push(err(
            "HDR_FLAGS2_NONZERO",
            "Startup header flags2 must be zero",
            format!("flags2 is 0x{:02x}", h.flags2),
            "Rebuild the image; flags2 is reserved and must be zero.",
        ));
    }
    if !h.zeros_ok {
        out.push(err(
            "HDR_ZERO_FIELDS",
            "Startup header reserve fields must be zero",
            "zero0 or zero[3] contains non-zero bytes".to_string(),
            "Rebuild the image; the reserve fields must be zero.",
        ));
    }
    if h.compress.is_none() {
        out.push(err(
            "COMPRESS_UNKNOWN",
            "Unknown compression type in startup header",
            format!(
                "flags1 compression bits are 0x{:02x}; known values are none, zlib, LZO1X, UCL",
                h.compress_bits
            ),
            "Rebuild the image with a supported compression type.",
        ));
    }
    if h.startup_size < h.header_size {
        out.push(err(
            "HDR_SIZE_MISMATCH",
            "Startup size is smaller than the header size",
            format!(
                "startup_size is {} but header_size is {}",
                h.startup_size, h.header_size
            ),
            "Rebuild the image; startup_size must cover the header.",
        ));
    } else if h.stored_size < h.startup_size {
        out.push(err(
            "HDR_SIZE_MISMATCH",
            "Stored size is smaller than the startup size",
            format!(
                "stored_size is {} but startup_size is {}",
                h.stored_size, h.startup_size
            ),
            "Rebuild the image; stored_size must cover the startup program.",
        ));
    } else if h.stored_size != model.raw.len() {
        out.push(err(
            "HDR_SIZE_MISMATCH",
            "Stored size does not match the file length",
            format!(
                "stored_size is {} but the file is {} bytes",
                h.stored_size,
                model.raw.len()
            ),
            "The image file is truncated or has trailing bytes; rebuild it.",
        ));
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn full_rules(model: &ImageModel, out: &mut Vec<Finding>) {
    let Some(parsed) = &model.parsed else {
        return;
    };
    let entries = &parsed.entries;

    if let Some(c) = parsed.startup_checksum
        && !c.valid()
    {
        out.push(warn(
            "HDR_CHECKSUM_MISMATCH",
            "Startup trailer checksum does not match",
            format!(
                "stored 0x{:08x}, computed 0x{:08x}",
                c.stored, c.computed
            ),
            "Rebuild the image; a bad checksum means the startup area was edited after mkifs wrote it.",
        ));
    }
    if let Some(c) = parsed.image_checksum
        && !c.valid()
    {
        out.push(warn(
            "IMG_CHECKSUM_MISMATCH",
            "Image filesystem trailer checksum does not match",
            format!(
                "stored 0x{:08x}, computed 0x{:08x}",
                c.stored, c.computed
            ),
            "Rebuild the image; a bad checksum means the filesystem was edited after mkifs wrote it.",
        ));
    }

    // Filesystem region length: uncompressed images store it right after
    // the startup program; compressed images record the decompressed
    // length in the startup header.
    let fs_len = match (&parsed.startup, &model.raw_header) {
        (Some(s), Some(h)) => match h.compress {
            Some(qnx_ifs::Compress::None) => model
                .raw
                .len()
                .saturating_sub(parsed.startup_offset + s.startup_size),
            _ => s.imagefs_size as usize,
        },
        (None, _) => model.raw.len().saturating_sub(parsed.header_offset),
        _ => parsed.total_size,
    };
    if parsed.header.image_size != fs_len {
        out.push(err(
            "IMG_SIZE_MISMATCH",
            "Image filesystem size does not match the region length",
            format!(
                "image_size is {} but the filesystem region is {} bytes",
                parsed.header.image_size, fs_len
            ),
            "Rebuild the image; the header size fields must describe the real region.",
        ));
    }

    if let Some(startup) = parsed.startup
        && startup.endian != parsed.endian
    {
        out.push(err(
            "ENDIAN_MISMATCH",
            "Startup header and filesystem disagree on byte order",
            format!(
                "startup header is {}, filesystem is {}",
                crate::image::endian_name(startup.endian),
                crate::image::endian_name(parsed.endian)
            ),
            "Rebuild the image for one target byte order.",
        ));
    }

    let has_startup = entries
        .iter()
        .any(|e| file_name(&e.path).starts_with("startup-"));
    if parsed.startup.is_some() && !has_startup {
        out.push(err(
            "NO_BOOTSTRAP",
            "No startup program in the image",
            "no entry named startup-* was found".to_string(),
            "Add the matching startup-* program as the first bootstrap file in the buildfile.",
        ));
    }
    let has_procnto = entries
        .iter()
        .any(|e| file_name(&e.path) == "procnto" || file_name(&e.path).starts_with("procnto."));
    if parsed.startup.is_some() && !has_procnto {
        out.push(err(
            "NO_PROCNTO",
            "No procnto in the image",
            "no entry named procnto was found".to_string(),
            "Add procnto as the last bootstrap file in the buildfile.",
        ));
    }

    // Bootstrap order from boot_ino: first must be startup-*, last procnto.
    let boot_inos: Vec<u32> = parsed
        .header
        .boot_ino
        .iter()
        .copied()
        .filter(|ino| *ino != 0)
        .collect();
    if !boot_inos.is_empty() {
        let by_ino: HashMap<u32, &crate::image::OwnedEntry> =
            entries.iter().map(|e| (e.ino, e)).collect();
        let first = boot_inos.first().copied().and_then(|i| by_ino.get(&i));
        let last = boot_inos.last().copied().and_then(|i| by_ino.get(&i));
        let first_ok = first
            .map(|e| file_name(&e.path).starts_with("startup-"))
            .unwrap_or(false);
        let last_ok = last
            .map(|e| {
                let n = file_name(&e.path);
                n == "procnto" || n.starts_with("procnto.")
            })
            .unwrap_or(false);
        if !first_ok || !last_ok {
            out.push(warn(
                "BOOT_ORDER",
                "Bootstrap order is wrong",
                format!(
                    "first bootstrap is {}, last is {}",
                    first.map(|e| e.path.as_str()).unwrap_or("(missing)"),
                    last.map(|e| e.path.as_str()).unwrap_or("(missing)")
                ),
                "List the startup-* program first and procnto last in the virtual bootstrap file.",
            ));
        }
    }

    // Startup script.
    let script_entry = if parsed.header.script_ino != 0 {
        entries
            .iter()
            .find(|e| e.ino == parsed.header.script_ino)
            .or_else(|| {
                entries.iter().find(|e| {
                    matches!(e.kind, OwnedKind::File { .. }) && file_name(&e.path) == ".script"
                })
            })
    } else {
        entries
            .iter()
            .find(|e| matches!(e.kind, OwnedKind::File { .. }) && file_name(&e.path) == ".script")
    };
    match script_entry {
        None => {
            if parsed.startup.is_some() {
                out.push(warn(
                    "NO_SCRIPT",
                    "No startup script in the image",
                    "script_ino is zero and no .script file was found".to_string(),
                    "Add a [+script] .script file so procnto runs the boot commands.",
                ));
            }
        }
        Some(entry) => {
            if let OwnedKind::File { bytes, .. } = &entry.kind {
                let text = String::from_utf8_lossy(bytes);
                check_script(&text, &entry.path, out);
            }
        }
    }

    // Permission hygiene: only regular files carry meaningful
    // permission bits. Symlink modes are always 0777 and directory
    // modes include the sticky bit by design, so they are excluded.
    let world_writable: Vec<&str> = entries
        .iter()
        .filter(|e| matches!(e.kind, OwnedKind::File { .. }) && e.mode & 0o002 != 0)
        .map(|e| e.path.as_str())
        .collect();
    if !world_writable.is_empty() {
        let shown: Vec<&str> = world_writable.iter().take(5).copied().collect();
        out.push(warn(
            "WORLD_WRITABLE",
            "World-writable entries in the image",
            format!(
                "{} entr{} world-writable: {}",
                world_writable.len(),
                if world_writable.len() == 1 { "y is" } else { "ies are" },
                shown.join(", ")
            ),
            "Drop the world-write bit with perms= in the buildfile unless the file must be writable by everyone.",
        ));
    }
    let setuid: Vec<&str> = entries
        .iter()
        .filter(|e| matches!(e.kind, OwnedKind::File { .. }) && e.mode & 0o6000 != 0)
        .map(|e| e.path.as_str())
        .collect();
    if !setuid.is_empty() {
        let shown: Vec<&str> = setuid.iter().take(5).copied().collect();
        out.push(warn(
            "SETUID_FILE",
            "Setuid or setgid entries in the image",
            format!(
                "{} entr{} with setuid/setgid: {}",
                setuid.len(),
                if setuid.len() == 1 { "y" } else { "ies" },
                shown.join(", ")
            ),
            "Remove the setuid/setgid bit unless the program genuinely needs it; a boot image rarely does.",
        ));
    }

    // Duplicate inodes.
    let mut by_ino: HashMap<u32, Vec<&str>> = HashMap::new();
    for e in entries {
        by_ino.entry(e.ino).or_default().push(e.path.as_str());
    }
    let mut dupes: Vec<(&u32, &Vec<&str>)> =
        by_ino.iter().filter(|(_, paths)| paths.len() > 1).collect();
    dupes.sort_by_key(|(ino, _)| **ino);
    for (ino, paths) in dupes {
        out.push(err(
            "DUPLICATE_INO",
            "Two entries share one inode",
            format!("inode {} is used by {}", ino, paths.join(", ")),
            "Give each file its own inode; mkifs never assigns one inode to two entries.",
        ));
    }

    // Path safety.
    for e in entries {
        let bad = e.path.starts_with('/') || e.path.split('/').any(|part| part == "..");
        if bad {
            out.push(err(
                "PATH_TRAVERSAL",
                "Unsafe stored path in the image",
                format!("entry path is {:?}", e.path),
                "Stored paths must be relative and must not contain .. components.",
            ));
        }
    }

    // Symlinks: dangling targets and loops.
    let by_path: HashMap<&str, &crate::image::OwnedEntry> =
        entries.iter().map(|e| (e.path.as_str(), e)).collect();
    for e in entries {
        if let OwnedKind::Symlink { target } = &e.kind {
            if target.starts_with("/proc/") {
                continue;
            }
            match resolve_link(&by_path, e, 0) {
                LinkResolve::Missing => {
                    out.push(warn(
                        "DANGLING_SYMLINK",
                        "Symlink target is missing from the image",
                        format!("{} points at {}", e.path, target),
                        "Point the link at a file that exists in the image, or remove the link.",
                    ));
                }
                LinkResolve::Loop => {
                    out.push(warn(
                        "LINK_LOOP",
                        "Symlink chain loops back on itself",
                        format!("following {} revisits an entry", e.path),
                        "Break the cycle; a link chain must end at a real file.",
                    ));
                }
                LinkResolve::Ok => {}
            }
        }
    }

    // Console device.
    if parsed.startup.is_some() && !by_path.contains_key("dev/console") {
        out.push(warn(
            "MISSING_DEV_CONSOLE",
            "No dev/console device in the image",
            "no entry named dev/console was found".to_string(),
            "Add a dev/console character device so the boot script has somewhere to reopen stdio.",
        ));
    }

    // File data ranges must not overlap each other or the dirent area.
    let dir_start = parsed.header.dir_offset;
    let dir_end = parsed.header.hdr_dir_size;
    let mut ranges: Vec<(&str, usize, usize)> = Vec::new();
    for e in entries {
        if let OwnedKind::File { offset, size, .. } = &e.kind {
            let start = parsed.header_offset + offset;
            let end = start + size;
            if start < dir_end && end > dir_start {
                out.push(err(
                    "DATA_OVERLAP",
                    "File data overlaps the directory area",
                    format!(
                        "{} data [{}, {}) overlaps the dirent area [{}, {})",
                        e.path, start, end, dir_start, dir_end
                    ),
                    "Rebuild the image; file data must start after the last directory entry.",
                ));
            }
            if end > parsed.header_offset + parsed.header.image_size {
                out.push(err(
                    "DATA_OVERLAP",
                    "File data runs past the end of the image",
                    format!(
                        "{} data ends at {} but the image ends at {}",
                        e.path,
                        end,
                        parsed.header_offset + parsed.header.image_size
                    ),
                    "Rebuild the image; the file contents are truncated.",
                ));
            }
            ranges.push((e.path.as_str(), start, end));
        }
    }
    ranges.sort_by_key(|r| r.1);
    for w in ranges.windows(2) {
        let (p1, _s1, e1) = w[0];
        let (p2, s2, _e2) = w[1];
        if s2 < e1 {
            out.push(err(
                "DATA_OVERLAP",
                "Two files share the same data bytes",
                format!("{p1} and {p2} overlap at byte {s2}"),
                "Rebuild the image; each file needs its own data range.",
            ));
        }
    }
}

enum LinkResolve {
    Ok,
    Missing,
    Loop,
}

/// Follow a symlink chain, resolving relative targets against the link's
/// directory. Depth is capped so a loop terminates.
fn resolve_link(
    by_path: &HashMap<&str, &crate::image::OwnedEntry>,
    start: &crate::image::OwnedEntry,
    depth: usize,
) -> LinkResolve {
    if depth > 10 {
        return LinkResolve::Loop;
    }
    let OwnedKind::Symlink { target } = &start.kind else {
        return LinkResolve::Ok;
    };
    let resolved = if let Some(stripped) = target.strip_prefix('/') {
        stripped.to_string()
    } else {
        let dir = match start.path.rfind('/') {
            Some(i) => &start.path[..i],
            None => "",
        };
        if dir.is_empty() {
            target.clone()
        } else {
            format!("{dir}/{target}")
        }
    };
    // Normalize out "." and ".." components without touching the disk.
    let mut parts: Vec<&str> = Vec::new();
    for part in resolved.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let normalized = parts.join("/");
    match by_path.get(normalized.as_str()) {
        None => LinkResolve::Missing,
        Some(next) => match &next.kind {
            OwnedKind::Symlink { .. } => resolve_link(by_path, next, depth + 1),
            _ => LinkResolve::Ok,
        },
    }
}

/// Scan a startup script for constructs procnto cannot run.
fn check_script(text: &str, path: &str, out: &mut Vec<Finding>) {
    for v in crate::buildfile::script_violations(text) {
        out.push(err(
            "SCRIPT_UNSAFE",
            "Startup script uses a construct procnto cannot run",
            format!("{}:{}: {} ({})", path, v.line, v.text, v.what),
            "Rewrite the line with plain commands only; script files support no branches, loops, pipes, redirection, or globs.",
        ));
    }
}
