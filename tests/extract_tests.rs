//! Extraction safety tests: round-trip bytes and traversal rejection.

#[path = "fixture.rs"]
mod fixture;

use std::path::PathBuf;

use fixture::{FixtureEntry, FixtureKind, FixtureSpec, build_image, good_image};
use qnx_boot::extract::{ExtractOptions, extract, safe_join};
use qnx_boot::image::load_image_bytes;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qnx-boot-test-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn extract_round_trips_file_bytes() {
    let model = load_image_bytes(good_image());
    let out = temp_dir("roundtrip");
    let outcome = extract(&model, &out, &ExtractOptions::default()).expect("extract");
    assert_eq!(outcome.files_written, 5);
    assert_eq!(
        std::fs::read(out.join("bin/sh")).expect("bin/sh"),
        b"#!/bin/sh\n"
    );
    assert_eq!(
        std::fs::read(out.join(".script")).expect(".script"),
        fixture::SCRIPT
    );
    // Symlinks are skipped by default, devices are skipped.
    assert_eq!(outcome.symlinks_skipped, vec!["bin/link".to_string()]);
    assert_eq!(outcome.devices_skipped, vec!["dev/console".to_string()]);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn traversal_path_is_rejected() {
    let spec = FixtureSpec::default().add_entry(FixtureEntry {
        path: "../evil",
        kind: FixtureKind::File { content: b"evil\n" },
        mode: 0o100644,
        ino: 40,
    });
    let model = load_image_bytes(build_image(&spec));
    let out = temp_dir("traversal");
    let result = extract(&model, &out, &ExtractOptions::default());
    assert!(result.is_err(), "traversal path must be rejected");
    assert!(!out.join("evil").exists());
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn absolute_path_is_rejected() {
    let spec = FixtureSpec::default().add_entry(FixtureEntry {
        path: "/abs/evil",
        kind: FixtureKind::File { content: b"evil\n" },
        mode: 0o100644,
        ino: 40,
    });
    let model = load_image_bytes(build_image(&spec));
    let out = temp_dir("absolute");
    let result = extract(&model, &out, &ExtractOptions::default());
    assert!(result.is_err(), "absolute path must be rejected");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn allow_symlinks_recreates_relative_links_only() {
    let spec = FixtureSpec::default().add_symlink("bin/rel", "sh", 40);
    let model = load_image_bytes(build_image(&spec));
    let out = temp_dir("allow-symlinks");
    let options = ExtractOptions {
        allow_symlinks: true,
        ..Default::default()
    };
    let outcome = extract(&model, &out, &options).expect("extract");
    // The relative link is recreated; the absolute link is skipped.
    assert_eq!(outcome.symlinks_created, vec!["bin/rel".to_string()]);
    assert_eq!(outcome.symlinks_skipped, vec!["bin/link".to_string()]);
    let target = std::fs::read_link(out.join("bin/rel")).expect("read link");
    assert_eq!(target.to_str().unwrap(), "sh");
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn safe_join_rejects_parent_components() {
    let base = PathBuf::from("/tmp/out");
    assert!(safe_join(&base, "a/../b").is_err());
    assert!(safe_join(&base, "/etc/passwd").is_err());
    assert!(safe_join(&base, "a/b").is_ok());
    assert!(safe_join(&base, "./a").is_ok());
}
