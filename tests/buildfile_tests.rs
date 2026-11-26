//! Buildfile parser and linter tests, plus the generator contract:
//! generated buildfiles must lint clean.

use qnx_boot::buildfile::{FileSpec, parse_buildfile};
use qnx_boot::generate::generate_buildfile;

const CANONICAL: &str = r#"# Minimal QEMU buildfile
[virtual=x86_64,raw] .bootstrap = {
    startup-x86_64
    PATH=/proc/boot:/bin:/usr/bin procnto
}

[+script] .script = {
    display_msg "boot"
    reopen /dev/console
    waitfor /dev/console 10
}

[type=link] /tmp=/dev/shmem
[type=link] /dev/console=/dev/ser1
"#;

fn codes(text: &str) -> Vec<&'static str> {
    parse_buildfile(text)
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn canonical_buildfile_parses_clean() {
    let parsed = parse_buildfile(CANONICAL);
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        parsed.diagnostics
    );
    assert_eq!(parsed.entries.len(), 4);
}

#[test]
fn doc_example_attributes_parse() {
    let parsed = parse_buildfile("[uid=5 gid=5] filename\n");
    // The only diagnostic is the missing virtual bootstrap entry; the
    // attribute pair itself parses clean.
    assert_eq!(
        parsed
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect::<Vec<_>>(),
        vec!["BF_NO_VIRTUAL"]
    );
    let entry = &parsed.entries[0];
    assert_eq!(entry.attrs.len(), 2);
    assert!(matches!(entry.spec, FileSpec::Path { .. }));
}

#[test]
fn split_bracket_pairs_are_flagged() {
    assert!(codes("[uid=5] [gid=5] filename\n").contains(&"BF_SPLIT_ATTRS"));
}

#[test]
fn unknown_attribute_is_flagged() {
    assert!(codes("[frobnicate=1] filename\n").contains(&"BF_UNKNOWN_ATTR"));
    assert!(codes("[+frobnicate] filename\n").contains(&"BF_UNKNOWN_BOOL"));
}

#[test]
fn spaces_around_equals_are_flagged() {
    assert!(codes("[uid = 5] filename\n").contains(&"BF_SPACE_AROUND_EQ"));
}

#[test]
fn bad_type_is_flagged() {
    assert!(codes("[type=banana] filename\n").contains(&"BF_BAD_TYPE"));
}

#[test]
fn bad_virtual_is_flagged() {
    assert!(
        codes("[virtual=x99,raw] .bootstrap = {\n    startup-x\n    procnto\n}\n")
            .contains(&"BF_BAD_VIRTUAL")
    );
    assert!(
        codes("[virtual=x86_64,zip] .bootstrap = {\n    startup-x\n    procnto\n}\n")
            .contains(&"BF_BAD_VIRTUAL")
    );
}

#[test]
fn quoted_virtual_with_args_parses() {
    let parsed = parse_buildfile(
        "[virtual=\"aarch64le,srec -b\"] .bootstrap = {\n    startup-aarch64\n    procnto\n}\n",
    );
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        parsed.diagnostics
    );
}

#[test]
fn missing_virtual_is_flagged() {
    assert!(codes("/bin/sh=/host/sh\n").contains(&"BF_NO_VIRTUAL"));
}

#[test]
fn bootstrap_order_is_checked() {
    let bad = "[virtual=x86_64,raw] .bootstrap = {\n    procnto\n    startup-x86_64\n}\n";
    assert!(codes(bad).contains(&"BF_BOOTSTRAP_ORDER"));
    let good =
        "[virtual=x86_64,raw] .bootstrap = {\n    startup-x86_64\n    PATH=/proc/boot procnto\n}\n";
    assert!(!codes(good).contains(&"BF_BOOTSTRAP_ORDER"));
}

#[test]
fn inline_brace_on_content_line_is_flagged() {
    let bad = "[virtual=x86_64,raw] .bootstrap = { startup-x86_64\n    procnto\n}\n";
    assert!(codes(bad).contains(&"BF_INLINE_BRACE_LINE"));
}

#[test]
fn duplicate_target_is_flagged() {
    let text = "[virtual=x86_64,raw] .bootstrap = {\n    startup-x86_64\n    procnto\n}\n/tmp=/host/a\n/tmp=/host/b\n";
    assert!(codes(text).contains(&"BF_DUP_TARGET"));
}

#[test]
fn comment_without_space_is_flagged() {
    assert!(codes("/bin/sh=/host/sh# comment\n").contains(&"BF_COMMENT_NOSPACE"));
}

#[test]
fn script_construct_is_flagged() {
    let text = "[virtual=x86_64,raw] .bootstrap = {\n    startup-x86_64\n    procnto\n}\n[+script] .script = {\n    ls /bin | grep sh\n}\n";
    assert!(codes(text).contains(&"BF_SCRIPT_CONSTRUCT"));
}

#[test]
fn sticky_attributes_apply_to_following_files() {
    let text = "[virtual=x86_64,raw] .bootstrap = {\n    startup-x86_64\n    procnto\n}\n[uid=5 gid=5]\n/bin/sh=/host/sh\n/bin/ls=/host/ls\n";
    let parsed = parse_buildfile(text);
    assert!(parsed.diagnostics.is_empty());
    let sh = parsed
        .entries
        .iter()
        .find(|e| matches!(&e.spec, FileSpec::Target { target, .. } if target == "/bin/sh"))
        .expect("sh entry");
    assert_eq!(sh.attrs.len(), 2);
}

#[test]
fn generated_x86_64_buildfile_lints_clean() {
    let text = generate_buildfile("x86_64").expect("generate");
    let parsed = parse_buildfile(&text);
    assert!(
        parsed.diagnostics.is_empty(),
        "generated buildfile has diagnostics: {:?}",
        parsed.diagnostics
    );
    assert!(text.contains("startup-x86_64"));
    assert!(text.contains("procnto"));
}

#[test]
fn generated_aarch64_buildfile_lints_clean() {
    let text = generate_buildfile("aarch64").expect("generate");
    let parsed = parse_buildfile(&text);
    assert!(
        parsed.diagnostics.is_empty(),
        "generated buildfile has diagnostics: {:?}",
        parsed.diagnostics
    );
    assert!(text.contains("startup-aarch64"));
}

#[test]
fn generate_rejects_unknown_target() {
    assert!(generate_buildfile("riscv").is_err());
}
