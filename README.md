# QNX Boot Workbench

A Linux host tool for QNX 8.0 developers: inspect, audit, lint, generate,
extract, and report on boot images, with no target hardware and no QNX
license needed.

Built for the [QNX Global Hackathon 2026](https://qnx.devpost.com/)
(Devpost, BlackBerry), category **Developer Tooling & Host Tools**.

## What it does

| Command | What it does |
| --- | --- |
| `qnx-boot inspect IMAGE` | Parse an IFS boot image and show its structure: startup header, filesystem header, entries, checksums. |
| `qnx-boot audit IMAGE` | Run 22 boot-health rules over an image and report findings with severity, evidence, and a fix hint. Exits 1 when an error-severity finding exists. |
| `qnx-boot lint BUILDFILE` | Parse and lint an `mkifs` buildfile against the QNX 8.0 grammar and attribute set. |
| `qnx-boot generate --target x86_64\|aarch64` | Emit a minimal, known-good QNX 8.0 buildfile for a QEMU target. |
| `qnx-boot extract IMAGE --out-dir DIR` | Extract files from an image safely: no path traversal, no symlink following by default, byte caps. |
| `qnx-boot report IMAGE --output report.html` | Write a self-contained HTML audit report (light and dark themes, no external requests). |

Every command also accepts `--json` where it makes sense (inspect, audit,
lint) for scripting and CI.

## Install

Requires Rust 1.74 or newer (stable).

```sh
git clone https://github.com/Yogii123-qw/qnx-boot-workbench.git
cd qnx-boot-workbench
cargo install --path .
```

Or build and run from the checkout:

```sh
cargo build --release
./target/release/qnx-boot --help
```

## Quick start

```sh
# Look inside a boot image
qnx-boot inspect demo/good.ifs

# Audit it: 0 findings on a good image
qnx-boot audit demo/good.ifs

# Audit a broken one: 2 warnings, each with evidence and a fix
qnx-boot audit demo/bad.ifs

# Lint a buildfile
qnx-boot lint demo/qemu-x86_64.build

# Generate a starting buildfile for QEMU x86_64
qnx-boot generate --target x86_64 --output qemu-x86_64.build

# Extract the files, safely
qnx-boot extract demo/good.ifs --out-dir extracted

# HTML report
qnx-boot report demo/bad.ifs --output report.html
```

## Audit rules

22 rules, each a pure function over the parsed image:

| ID | Severity | Check |
| --- | --- | --- |
| HDR_BAD_VERSION | error | Startup header version is not 1 |
| HDR_FLAGS2_NONZERO | error | flags2 must be zero |
| HDR_ZERO_FIELDS | error | Reserve fields must be zero |
| HDR_SIZE_MISMATCH | error | stored_size differs from the file length |
| HDR_CHECKSUM_MISMATCH | warning | Startup trailer is not the negated word sum |
| IMG_CHECKSUM_MISMATCH | warning | Filesystem trailer is not the negated word sum |
| IMG_SIZE_MISMATCH | error | image_size differs from the region length |
| ENDIAN_MISMATCH | error | Startup header and filesystem disagree on byte order |
| COMPRESS_UNKNOWN | error | Compression bits are not none, zlib, LZO1X, or UCL |
| NO_BOOTSTRAP | error | No `startup-*` program in the image |
| NO_PROCNTO | error | No `procnto` in the image |
| BOOT_ORDER | warning | boot_ino order is wrong (startup first, procnto last) |
| NO_SCRIPT | warning | No startup script |
| SCRIPT_UNSAFE | error | Script uses pipes, redirection, branches, loops, or globs |
| WORLD_WRITABLE | warning | A regular file is world-writable |
| SETUID_FILE | warning | A regular file has setuid/setgid set |
| DUPLICATE_INO | error | Two entries share one inode |
| PATH_TRAVERSAL | error | A stored path is absolute or contains `..` |
| DANGLING_SYMLINK | warning | A symlink target is missing from the image |
| LINK_LOOP | warning | A symlink chain loops |
| MISSING_DEV_CONSOLE | warning | No `dev/console` device |
| DATA_OVERLAP | error | File data overlaps the dirent area, another file, or the image end |

## Buildfile linting

The linter checks the `mkifs` 8.0 grammar: attribute spelling (the full
8.0 set), single bracket pairs, no spaces around `=`, valid `type=`
values, valid `virtual=` CPU and bootfile, bootstrap order (startup
first, procnto last), inline brace placement, duplicate target paths,
and script constructs procnto cannot run. See `SPEC.md` for the full
diagnostic list.

## How it works

The IFS parser is the [`qnx-ifs`](https://github.com/binwalk-ng/qnx-ifs)
0.2.0 crate (MIT): a pure-Rust parser and decompressor for QNX IFS
images that handles uncompressed, zlib, LZO1X, and UCL payloads in both
byte orders. The original work in this repo is the audit rule set, the
buildfile parser and linter, the buildfile generator, safe extraction,
and the HTML report. Format details come from the QNX 8.0 Utilities
Reference (`mkifs`), the QNX 7.1 Building Embedded Systems guide, and
the `qnx-ifs` crate source. See `SPEC.md` for the byte-level format
reference and the architecture.

Test fixtures are synthetic IFS images built byte by byte in
`tests/fixture.rs`, following the documented layout, with correct
trailer checksums so a good fixture passes every rule. Each rule has a
passing test and a failing test on a mutated fixture.

## Honest limits

- This tool inspects and validates images. It does not build them:
  `mkifs` refuses to run without a valid QNX license key, so the
  generated buildfile needs a QNX SDP install (the free QNX Everywhere
  SDP at qnx.software) and real host files before it can be built.
- Booting a real image needs QEMU plus the QNX SDP. The demo images in
  `demo/` are synthetic fixtures built for testing, not bootable QNX
  images: their startup and procnto entries are placeholder bytes.
- The audit rules cover structure, checksums, boot order, permissions,
  and script safety. They do not execute code and cannot prove a
  kernel will boot.

## Development

```sh
cargo test          # 55 tests: audit, buildfile, extract, CLI
cargo clippy --all-targets
cargo fmt --check
```

## License

MIT. See `LICENSE`.
