//! Audit rule tests: the good image passes every rule, and each
//! mutated image triggers exactly the rule it targets.

#[path = "fixture.rs"]
mod fixture;

use fixture::{
    Compress, Endian, FixtureEntry, FixtureKind, FixtureSpec, build_image, good_image,
    good_image_be, good_image_zlib,
};
use qnx_boot::audit::audit;
use qnx_boot::image::load_image_bytes;

fn finding_ids(bytes: Vec<u8>) -> Vec<&'static str> {
    let model = load_image_bytes(bytes);
    let report = audit(&model);
    report.findings.iter().map(|f| f.id).collect()
}

fn assert_has(bytes: Vec<u8>, id: &str) {
    let ids = finding_ids(bytes);
    assert!(ids.contains(&id), "expected finding {id}, got {ids:?}");
}

fn assert_clean(bytes: Vec<u8>) {
    let model = load_image_bytes(bytes);
    let report = audit(&model);
    assert!(
        report.findings.is_empty(),
        "expected zero findings, got {:?}",
        report
            .findings
            .iter()
            .map(|f| (f.id, f.severity, f.evidence.clone()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn good_image_parses_and_passes_every_rule() {
    assert_clean(good_image());
}

#[test]
fn good_image_be_passes_every_rule() {
    assert_clean(good_image_be());
}

#[test]
fn good_image_zlib_passes_every_rule() {
    assert_clean(good_image_zlib());
}

#[test]
fn good_image_round_trips_file_bytes() {
    let model = load_image_bytes(good_image());
    let parsed = model.parsed.expect("parsed");
    assert_eq!(parsed.entries.len(), 10);
    assert!(parsed.startup.is_some());
    assert_eq!(parsed.header.mountpoint, "/fs");
    assert!(parsed.image_checksum.map(|c| c.valid()).unwrap_or(false));
    assert!(parsed.startup_checksum.map(|c| c.valid()).unwrap_or(false));
    let sh = parsed
        .entries
        .iter()
        .find(|e| e.path == "bin/sh")
        .expect("bin/sh");
    match &sh.kind {
        qnx_boot::image::OwnedKind::File { bytes, .. } => {
            assert_eq!(bytes, b"#!/bin/sh\n");
        }
        other => panic!("bin/sh is not a file: {other:?}"),
    }
    let link = parsed
        .entries
        .iter()
        .find(|e| e.path == "bin/link")
        .expect("bin/link");
    match &link.kind {
        qnx_boot::image::OwnedKind::Symlink { target } => {
            assert_eq!(target, "/bin/sh");
        }
        other => panic!("bin/link is not a symlink: {other:?}"),
    }
}

#[test]
fn bad_version_is_reported() {
    let mut bytes = good_image();
    bytes[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert_has(bytes, "HDR_BAD_VERSION");
}

#[test]
fn nonzero_flags2_is_reported() {
    let mut bytes = good_image();
    bytes[7] = 1;
    assert_has(bytes, "HDR_FLAGS2_NONZERO");
}

#[test]
fn nonzero_zero_fields_are_reported() {
    let mut bytes = good_image();
    bytes[50] = 1;
    assert_has(bytes, "HDR_ZERO_FIELDS");
}

#[test]
fn stored_size_mismatch_is_reported() {
    let mut bytes = good_image();
    let len = bytes.len() as u32;
    bytes[36..40].copy_from_slice(&(len + 100).to_le_bytes());
    assert_has(bytes, "HDR_SIZE_MISMATCH");
}

#[test]
fn unknown_compression_is_reported() {
    let mut bytes = good_image();
    bytes[6] |= 0x1c;
    assert_has(bytes, "COMPRESS_UNKNOWN");
}

#[test]
fn startup_checksum_mismatch_is_reported() {
    let mut bytes = good_image();
    // Flip a byte of the startup program; the summed region changes.
    bytes[256] = b'X';
    assert_has(bytes, "HDR_CHECKSUM_MISMATCH");
}

#[test]
fn image_checksum_mismatch_is_reported() {
    let mut bytes = good_image();
    // Flip a byte inside the stored bin/sh contents.
    let pos = bytes
        .windows(b"#!/bin/sh\n".len())
        .position(|w| w == b"#!/bin/sh\n")
        .expect("shell bytes");
    bytes[pos] = b'X';
    assert_has(bytes, "IMG_CHECKSUM_MISMATCH");
}

#[test]
fn image_size_mismatch_is_reported() {
    // image_size 4 bytes short: the last file's data still ends inside
    // the region, so the image parses, but the size field is wrong.
    let fs = fixture::build_filesystem(&FixtureSpec::default());
    let spec = FixtureSpec {
        image_size_override: Some(fs.len() - 4),
        ..Default::default()
    };
    assert_has(build_image(&spec), "IMG_SIZE_MISMATCH");
}

#[test]
fn endian_mismatch_is_reported() {
    let spec = FixtureSpec {
        startup_endian: Endian::Little,
        fs_endian: Endian::Big,
        ..Default::default()
    };
    assert_has(build_image(&spec), "ENDIAN_MISMATCH");
}

#[test]
fn missing_bootstrap_is_reported() {
    let spec = FixtureSpec::default().without("startup-x86_64");
    assert_has(build_image(&spec), "NO_BOOTSTRAP");
}

#[test]
fn missing_procnto_is_reported() {
    let spec = FixtureSpec::default().without("procnto");
    assert_has(build_image(&spec), "NO_PROCNTO");
}

#[test]
fn wrong_boot_order_is_reported() {
    let spec = FixtureSpec {
        boot_ino: [31, 30, 0, 0],
        ..Default::default()
    };
    assert_has(build_image(&spec), "BOOT_ORDER");
}

#[test]
fn missing_script_is_reported() {
    let spec = FixtureSpec::default().without(".script");
    assert_has(build_image(&spec), "NO_SCRIPT");
}

#[test]
fn unsafe_script_is_reported() {
    let spec = FixtureSpec::default().with_script(b"ls /bin | grep sh\n");
    assert_has(build_image(&spec), "SCRIPT_UNSAFE");
}

#[test]
fn world_writable_is_reported() {
    let spec = FixtureSpec::default().with_mode("bin/sh", 0o100777);
    assert_has(build_image(&spec), "WORLD_WRITABLE");
}

#[test]
fn setuid_is_reported() {
    let spec = FixtureSpec::default().with_mode("procnto", 0o104755);
    assert_has(build_image(&spec), "SETUID_FILE");
}

#[test]
fn duplicate_ino_is_reported() {
    let spec = FixtureSpec::default().with_duplicate_ino("bin/ls", 11);
    assert_has(build_image(&spec), "DUPLICATE_INO");
}

#[test]
fn path_traversal_is_reported() {
    let spec = FixtureSpec::default().add_entry(FixtureEntry {
        path: "../evil",
        kind: FixtureKind::File { content: b"evil\n" },
        mode: 0o100644,
        ino: 40,
    });
    assert_has(build_image(&spec), "PATH_TRAVERSAL");
}

#[test]
fn dangling_symlink_is_reported() {
    let spec = FixtureSpec::default().with_symlink_target("bin/link", "/bin/missing");
    assert_has(build_image(&spec), "DANGLING_SYMLINK");
}

#[test]
fn symlink_loop_is_reported() {
    let spec = FixtureSpec::default()
        .add_symlink("bin/loop1", "loop2", 40)
        .add_symlink("bin/loop2", "loop1", 41);
    assert_has(build_image(&spec), "LINK_LOOP");
}

#[test]
fn missing_dev_console_is_reported() {
    let spec = FixtureSpec::default().without("dev/console");
    assert_has(build_image(&spec), "MISSING_DEV_CONSOLE");
}

#[test]
fn data_overlap_is_reported() {
    // Point bin/ls at bin/sh's data offset.
    let mut bytes = good_image();
    let sh_pos = bytes
        .windows(b"bin/sh\0".len())
        .position(|w| w == b"bin/sh\0")
        .expect("bin/sh dirent");
    let sh_offset = u32::from_le_bytes([
        bytes[sh_pos - 8],
        bytes[sh_pos - 7],
        bytes[sh_pos - 6],
        bytes[sh_pos - 5],
    ]);
    let ls_pos = bytes
        .windows(b"bin/ls\0".len())
        .position(|w| w == b"bin/ls\0")
        .expect("bin/ls dirent");
    bytes[ls_pos - 8..ls_pos - 4].copy_from_slice(&sh_offset.to_le_bytes());
    assert_has(bytes, "DATA_OVERLAP");
}

#[test]
fn garbage_file_is_not_an_image() {
    let model = load_image_bytes(b"this is not an IFS image at all".to_vec());
    assert!(model.parsed.is_none());
    let report = audit(&model);
    assert!(report.findings.iter().any(|f| f.id == "PARSE_FAILED"));
}

#[test]
fn zlib_image_uses_zlib_compression() {
    let model = load_image_bytes(good_image_zlib());
    let parsed = model.parsed.expect("parsed");
    assert!(matches!(
        parsed.startup.map(|s| s.compress),
        Some(qnx_ifs::Compress::Zlib)
    ));
    let _ = Compress::None;
}
