# QNX Boot Workbench: project state

Last updated: 2026-11-26, 21:30 WIB.

## Status

Build complete and pushed. All 56 tests pass, clippy clean (0 warnings),
`cargo fmt` clean, release build works. Public repo live at
https://github.com/Yogii123-qw/qnx-boot-workbench (commit e07629f).
Devpost submission NOT done (needs the maintainer).

## What is built

- Rust CLI `qnx-boot`, 6 subcommands: inspect, audit, lint, generate,
  extract, report.
- 22 audit rules, each with a passing and a failing test on synthetic
  fixtures (LE, BE, zlib).
- Buildfile parser and linter (mkifs 8.0 grammar, 13 diagnostics).
- Buildfile generator for QEMU x86_64 and aarch64 (output lints clean).
- Safe extraction (traversal rejection tested).
- Self-contained HTML report, verified by screenshot at 360x844,
  390x844, 1440x900, light and dark.
- Docs: README.md, SPEC.md, docs/CODELAB.md, docs/VIDEO-SCRIPT.md.
- Demo images in demo/ (good, good-be, good-zlib, bad) plus a generated
  buildfile and two HTML reports.

## Verification log

- `cargo test`: 56 passed (28 audit, 18 buildfile, 5 extract, 5 CLI).
- `cargo clippy --all-targets`: 0 warnings.
- `cargo fmt --check`: clean.
- Live run of the release binary: inspect, audit (good 0 findings,
  bad 2 warnings), lint, generate, extract (5 files, symlink and device
  skipped), report.
- Rules verified live against the official Devpost rules page
  (qnx.devpost.com/rules, crawled 2026-11-26): $50,000 total, Indonesia
  eligible, project window 2 Nov - 15 Dec 2026, repo public + video
  under 3 minutes required, Developer Tooling & Host Tools category.

## What still needs the maintainer

1. Devpost registration and submission (needs his account; agents do
   not create accounts). Deadline 16 Dec 2026 02:00 WIB.
2. Demo video recording (script and storyboard in docs/VIDEO-SCRIPT.md;
   recording is his step, he is on his phone).
3. Nothing else is blocked: the repo, tests, docs, and demo are done.

## Honest limits (stated in README and SPEC)

- No QEMU boot here: booting a real image needs the QNX SDP and a
  license key. The tool inspects and validates; it does not build with
  mkifs.
- Demo images are synthetic fixtures, not bootable QNX images.
- The generated buildfile needs real host files from an SDP install
  before mkifs can build it.
