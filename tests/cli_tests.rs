//! CLI tests: JSON output shape and exit codes.

#[path = "fixture.rs"]
mod fixture;

use std::path::PathBuf;
use std::process::Command;

use fixture::{FixtureSpec, build_image, good_image};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_qnx-boot"))
}

fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("qnx-boot-cli-{name}"));
    std::fs::write(&path, bytes).expect("write temp image");
    path
}

#[test]
fn inspect_json_has_expected_keys() {
    let path = write_temp("inspect.ifs", &good_image());
    let out = Command::new(bin())
        .args(["inspect", path.to_str().unwrap(), "--json"])
        .output()
        .expect("run inspect");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("inspect JSON parses");
    assert_eq!(value["entries"], 10);
    assert_eq!(value["mountpoint"], "/fs");
    assert_eq!(value["endian"], "little-endian");
    assert_eq!(value["compression"], "none");
    assert_eq!(value["startup_present"], true);
    assert_eq!(value["image_checksum_valid"], true);
    assert_eq!(value["startup_checksum_valid"], true);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn audit_exit_code_zero_on_good_image() {
    let path = write_temp("audit-good.ifs", &good_image());
    let out = Command::new(bin())
        .args(["audit", path.to_str().unwrap()])
        .output()
        .expect("run audit");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("0 errors"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn audit_exit_code_one_on_bad_image() {
    let spec = FixtureSpec::default().without("procnto");
    let path = write_temp("audit-bad.ifs", &build_image(&spec));
    let out = Command::new(bin())
        .args(["audit", path.to_str().unwrap()])
        .output()
        .expect("run audit");
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("NO_PROCNTO"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn audit_json_reports_findings() {
    let spec = FixtureSpec::default().without("procnto");
    let path = write_temp("audit-json.ifs", &build_image(&spec));
    let out = Command::new(bin())
        .args(["audit", path.to_str().unwrap(), "--json"])
        .output()
        .expect("run audit");
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).expect("audit JSON parses");
    assert_eq!(value["error_count"], 1);
    assert_eq!(value["findings"][0]["id"], "NO_PROCNTO");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn generate_writes_a_buildfile() {
    let out_path = std::env::temp_dir().join("qnx-boot-cli-gen.build");
    let _ = std::fs::remove_file(&out_path);
    let out = Command::new(bin())
        .args([
            "generate",
            "--target",
            "aarch64",
            "--output",
            out_path.to_str().unwrap(),
        ])
        .output()
        .expect("run generate");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&out_path).expect("generated file");
    assert!(text.contains("startup-aarch64"));
    let _ = std::fs::remove_file(&out_path);
}
