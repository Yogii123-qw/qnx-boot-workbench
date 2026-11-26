# QNX Boot Workbench: Architecture Specification

Entry for the QNX Global Hackathon 2026, category **Developer Tooling & Host Tools**.
Binary name `qnx-boot`. Language Rust, edition 2021. License MIT.

## 1. What the tool does

A Linux host tool for developers building QNX 8.0 boot images, with no
target hardware and no QNX license needed:

1. `inspect`: parse a QNX IFS boot image and show its structure
   (startup header, image filesystem header, entries, checksums).
2. `audit`: run about 20 boot-health rules over an image and report
   findings with severity, evidence, and a fix hint.
3. `lint`: parse and lint an `mkifs` buildfile against the QNX 8.0
   grammar and attribute set.
4. `generate`: emit a minimal, known-good QNX 8.0 buildfile for a
   QEMU target (`x86_64` or `aarch64`).
5. `extract`: extract files from an image into a directory, safely
   (no path traversal, no symlink following, size caps).
6. `report`: write a self-contained HTML audit report (light and dark).

Input is a file produced by `mkifs` (or a vendor image following the
same on-disk format). The tool never runs `mkifs`, never needs a QNX
license key, and never touches target hardware.

## 2. Format facts the implementation relies on

Sources: QNX 8.0 Utilities Reference (`mkifs`), QNX 7.1 Building
Embedded Systems (buildfile syntax), and the `qnx-ifs` 0.2.0 crate
source (MIT, github.com/binwalk-ng/qnx-ifs), whose test fixtures
document the byte layout.

### 2.1 Startup header

256 bytes on disk; 64-byte fixed prefix parsed by `qnx-ifs`.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | signature `EB 7E FF 00` (LE) or `00 FF 7E EB` (BE), value `0x00FF7EEB` |
| 4 | 2 | version, must be 1 |
| 6 | 1 | flags1: bit 0x01 VIRTUAL, 0x02 BIGENDIAN, bits 0x1c compression |
| 7 | 1 | flags2, must be 0 |
| 8 | 2 | header_size, normally 256, at least 64 |
| 10 | 2 | machine (signed) |
| 12 | 4 | startup_vaddr |
| 16 | 4 | paddr_bias |
| 20 | 4 | image_paddr |
| 24 | 4 | ram_paddr |
| 28 | 4 | ram_size |
| 32 | 4 | startup_size, at least header_size |
| 36 | 4 | stored_size, at least startup_size |
| 40 | 4 | imagefs_paddr |
| 44 | 4 | imagefs_size |
| 48 | 2 | preboot_size |
| 50 | 14 | zero0 (2) + zero[3] (12), must all be zero |
| 64 | 192 | info[48], zeroed in synthetic images |

Compression in flags1 bits 0x1c: 0x00 none, 0x04 zlib (gzip framing
also accepted), 0x08 LZO1X, 0x0c UCL NRV2B. Compressed payloads are
framed as `[u16 BE length][block]...` chunks ended by a zero length
(LZO and UCL) or a zlib stream. The standard startup program only
understands UCL compression.

### 2.2 Image filesystem header (`struct image_header`)

Fixed part 88 bytes, then a NUL-terminated mountpoint string, padded
to a multiple of 4.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 7 | signature `imagefs` |
| 7 | 1 | flags: 0x01 BIGENDIAN, 0x02 READONLY, 0x04 INO_BITS |
| 8 | 4 | image_size (header to end of trailer) |
| 12 | 4 | hdr_dir_size (header to last dirent) |
| 16 | 4 | dir_offset (header to first dirent) |
| 20 | 16 | boot_ino[4] (inodes of bootstrap programs) |
| 36 | 4 | script_ino (inode of startup script) |
| 40 | 4 | chain_paddr |
| 44 | 40 | spare[10], zero |
| 84 | 4 | mountflags |

A 4-byte trailer follows the last dirent and file data. The trailer
word is the negated wrapping sum of all 32-bit words in the covered
region (`stored == wrapping_neg(sum)`). The same rule applies to the
startup trailer.

### 2.3 Directory entries

Every entry starts with `struct image_attr`, 24 bytes: u16 size, u16
extattr_offset, u32 ino, u32 mode, u32 gid (stored before uid), u32
uid, u32 mtime. Then type-specific fields:

- file: u32 offset, u32 size, NUL-terminated path; data lives at
  `[header + offset, size)`.
- dir: NUL-terminated path only.
- symlink: u16 sym_offset, u16 sym_size, path, then the target string
  inline; sym_offset is relative to the path and equals
  `path.len() + 1`.
- device: u32 dev, u32 rdev, path.

Dirents are padded to a multiple of 4 bytes. A zero-size entry (4 zero
bytes) terminates the chain. Stored paths have no leading slash.
Mode type bits use the standard values: S_IFREG 0o100000, S_IFDIR
0o040000, S_IFLNK 0o120000, S_IFCHR 0o020000, S_IFBLK 0o060000,
S_IFIFO 0o010000, S_IFNAM 0o050000, S_IFSOCK 0o140000.

### 2.4 Buildfile grammar (mkifs 8.0)

Each line: `[attributes] file_specification`, both parts optional.
Rules that matter for the linter:

- `#` starts a comment; a space is required between a command and `#`.
- Attributes in one pair of square brackets; combining attributes in
  separate bracket pairs on one line is an error.
- Boolean attributes take a `+` or `-` prefix; value attributes use
  `name=value` with no spaces around `=`.
- A `?` before an attribute makes it conditional (set only if unset).
- An attribute on a line by itself applies to all following files.
- File specification forms: bare `path`, `target_path=host_path`,
  `target_path={inline contents}`. Inline contents cannot sit on the
  same line as the opening or closing brace; `}` and `\` inside an
  inline file must be escaped with a backslash.
- Outside inline files, `\` escapes only another backslash, a newline,
  `$`, `"`, or `]` inside attributes.
- Filenames with spaces or unusual characters may be double-quoted.
- The full 8.0 attribute set: autolink, autoso, big_pages, bigendian,
  cd, chain, cksum, compress, dperms, drop, dupignore, filter,
  followlink, gid, ifs_csa, image, include, keeplinked, keepsection,
  linker, module, mount, mtime, optional, page_align, pagesizes,
  perms, phys_align, physical, prefix, ram, raw, script, search,
  sha256, sha512, type, uid, virtual.
- `type=` values: link, fifo, file (default), dir.
- `virtual=[cpu,]bootfile [filter_args]`; known bootfiles: binary,
  bios, elf, kpi, multiboot, raw, srec, uefi; known CPUs: aarch64le,
  x86_64. If the value contains a space it must be quoted.
- A virtual bootstrap file lists one executable per line: the first
  must be a `startup-*` program, the last must be `procnto`. Its PATH
  and LD_LIBRARY_PATH initialize `_CS_PATH` and `_CS_LIBPATH`.
- A `[+script]` file is a sequence of commands run by procnto after
  startup. It does not support branches, loops, output redirection,
  piping, subshells, filename expansion, or wildcards. Internal
  commands: `display_msg`, `procmgr_symlink`, `reopen`, `waitfor`.
  Modifiers: `argv0=`, `cpu=`, `+|-critical`, `+|-external`,
  `pri=`, `+|-session`.

## 3. Module layout

```
src/
  main.rs       CLI wiring, exit codes, JSON output
  cli.rs        clap definitions (subcommands, flags)
  error.rs      thiserror error type
  image.rs      wrapper over qnx-ifs: parse, model, checksums
  audit.rs      rule engine: Rule, Finding, Severity, AuditReport
  rules.rs      the audit rules
  buildfile.rs  buildfile lexer, parser, AST, linter
  generate.rs   minimal buildfile generator (x86_64, aarch64)
  extract.rs    safe extraction
  report.rs     self-contained HTML report writer
tests/
  fixture.rs    synthetic IFS image builder (byte-accurate, valid checksums)
  audit_tests.rs
  buildfile_tests.rs
  extract_tests.rs
  cli_tests.rs
```

## 4. Dependencies

- `qnx-ifs` 0.2.0 (MIT): IFS parsing and decompression (zlib, LZO,
  UCL). Used as a library only; the parser is not reimplemented.
- `clap` 4 (derive): CLI.
- `serde` + `serde_json`: JSON output.
- `thiserror`: errors.
- `flate2` (dev-dependency): build zlib-compressed fixtures in tests.

No other runtime dependencies. No network access at runtime.

## 5. Audit rules

Severity: error (image will not boot or is corrupt), warning (boots
but risky), note (informational).

| ID | Severity | Check |
| --- | --- | --- |
| HDR_BAD_VERSION | error | startup header version is not 1 |
| HDR_FLAGS2_NONZERO | error | flags2 must be zero |
| HDR_ZERO_FIELDS | error | zero0 / zero[3] must be zero |
| HDR_SIZE_MISMATCH | error | stored_size differs from the actual file length, or startup_size < header_size |
| HDR_CHECKSUM_MISMATCH | warning | startup trailer word is not the negated word sum |
| IMG_CHECKSUM_MISMATCH | warning | imagefs trailer word is not the negated word sum |
| IMG_SIZE_MISMATCH | error | image_size differs from the actual filesystem region length |
| ENDIAN_MISMATCH | error | startup header byte order differs from imagefs byte order |
| COMPRESS_UNKNOWN | error | flags1 compression bits are not none, zlib, LZO, or UCL |
| NO_BOOTSTRAP | error | no `startup-*` entry in the image |
| NO_PROCNTO | error | no `procnto` entry in the image |
| BOOT_ORDER | warning | boot_ino order is wrong: first bootstrap is not a `startup-*` program, or the last is not `procnto` |
| NO_SCRIPT | warning | no startup script (script_ino is zero and no `[+script]` file) |
| SCRIPT_UNSAFE | error | a `[+script]` file contains constructs procnto cannot run: pipe, redirection, subshell, wildcard, branch, or loop keywords |
| WORLD_WRITABLE | warning | any entry is world-writable (mode 0o002) |
| SETUID_FILE | warning | any entry has the setuid or setgid bit set |
| DUPLICATE_INO | error | two entries share one inode |
| PATH_TRAVERSAL | error | a stored path is absolute or contains a `..` component |
| DANGLING_SYMLINK | warning | a symlink target is not present in the image and is not an absolute system path |
| LINK_LOOP | warning | following a symlink chain revisits an entry |
| MISSING_DEV_CONSOLE | warning | no `dev/console` device entry |
| DATA_OVERLAP | error | two file data ranges overlap, or a data range overlaps the dirent area |

Every rule is a pure function over the parsed image model. Each rule
has at least one unit test: a fixture that passes it, and a mutated
fixture that triggers it with the expected severity.

## 6. Buildfile linter diagnostics

| Code | Check |
| --- | --- |
| BF_SPLIT_ATTRS | attributes split across two bracket pairs on one line |
| BF_UNKNOWN_ATTR | attribute name not in the 8.0 set |
| BF_SPACE_AROUND_EQ | spaces around `=` in a value attribute |
| BF_BAD_TYPE | `type=` value not in {link, fifo, file, dir} |
| BF_BAD_VIRTUAL | `virtual=` value with an unknown CPU or bootfile |
| BF_NO_VIRTUAL | no `[virtual=...]` bootstrap entry at all |
| BF_BOOTSTRAP_ORDER | bootstrap file does not start with `startup-*` or does not end with `procnto` |
| BF_INLINE_BRACE_LINE | inline file content on the same line as `{` or `}` |
| BF_COMMENT_NOSPACE | `#` comment with no space before it |
| BF_DUP_TARGET | two entries write the same target path |
| BF_UNQUOTED_SPACE | unquoted filename containing a space |
| BF_SCRIPT_CONSTRUCT | `[+script]` content uses an unsupported shell construct |
| BF_UNKNOWN_BOOL | `+`/`-` attribute name not in the known boolean set |

The parser is a hand-written recursive-descent parser over lines.
It keeps line numbers on every diagnostic. It does not shell out to
`mkifs` and does not need host files to exist (existence checks are
warnings only, off by default).

## 7. Generator

`qnx-boot generate --target x86_64|aarch64 --output FILE` writes a
minimal buildfile:

- `[virtual=<cpu>,raw]` bootstrap inline file with the matching
  `startup-<cpu>` line, a PATH line, and `procnto` last.
- `[+script]` inline file with `display_msg`, `reopen /dev/console`,
  and a `waitfor` for the console device.
- A `/bin/sh` placeholder note and a `/tmp` link entry, each marked
  clearly as a placeholder the developer replaces with real host
  paths.

The generated buildfile must pass the project's own linter with zero
diagnostics; a test asserts that.

## 8. Extraction safety

- Every stored path is checked: reject absolute paths and any `..`
  component before joining with the output directory.
- Symlinks are never created by default; they are reported and
  skipped. `--allow-symlinks` recreates them only if the target stays
  inside the output directory.
- Total extracted bytes are capped (default 256 MiB) and each file is
  capped (default 64 MiB); exceeding a cap aborts with an error.
- File modes are applied best-effort; uid/gid are not applied unless
  the process runs as root.

## 9. Report

`qnx-boot report --image FILE --output report.html` runs the audit
and writes one self-contained HTML file: no external requests, no
external fonts (system font stack), inline CSS, light and dark themes
via `prefers-color-scheme`. Sections: summary counts, image facts
(endian, compression, sizes, checksums), findings table grouped by
severity with evidence and fix hints, entry listing. The report must
render without horizontal overflow at 360 px width.

## 10. Fixtures

`tests/fixture.rs` builds synthetic IFS images byte by byte, following
the documented layout in section 2, and verifies them by round-tripping
through `qnx-ifs` (parse, then extract each file and compare bytes).
Unlike the `qnx-ifs` crate's own test fixtures, ours store correct
trailer checksums (negated word sums) so the checksum rules pass on a
good image. Fixture variants: good LE uncompressed x86_64 image,
good BE image, zlib-compressed image, and a mutation helper that flips
one field at a time for rule tests.

The good image contains: root dir, `bin`, `bin/sh` (small script),
`bin/link` symlink to `/bin/sh`, `dev`, `dev/console` char device,
`startup-x86_64` bootstrap file, `procnto`, and a `.script` startup
script. Boot inodes are set so the first is the startup program and
the last is procnto, and script_ino points at the script.

## 11. Test plan

Target: 40 or more tests, all passing with `cargo test`.

- Fixture round-trip: good image parses, entries match, file bytes
  match, checksums valid; BE and zlib variants parse.
- One passing and one failing test per audit rule.
- Buildfile parser: the canonical examples from the QNX docs parse
  clean; each linter diagnostic fires on a crafted input.
- Generator: generated buildfiles for both targets parse clean and
  contain a startup line and procnto.
- Extraction: round-trip bytes equal; a crafted traversal image is
  rejected; a symlink is skipped by default.
- CLI: `inspect --json` output parses as JSON and contains the
  expected keys; `audit` exit code is 0 on a good image and 1 when an
  error-severity finding exists.

## 12. Decisions

- Use `qnx-ifs` 0.2.0 as a dependency instead of writing a parser.
  It is MIT licensed, has no unsafe code, handles all three
  compression formats, and is validated against a real QNX Neutrino
  6.5 image. Reimplementing it would add risk and no new value.
- Hand-write the buildfile parser (recursive descent) instead of
  using a PEG grammar crate. The grammar is line-oriented and small;
  a hand-written parser keeps diagnostics precise and the dependency
  list short.
- Hand-write the HTML report template instead of a template engine.
  The report is one file with a fixed shape; a template crate would
  add a dependency for no benefit.
- The original work is the audit rule set, the buildfile linter, the
  generator, safe extraction, and the report. The parser and the
  format knowledge are attributed dependencies and public
  documentation, cited in the README.
- No QEMU boot is part of the tool. Booting a real image needs the
  QNX SDP and a license key, which this entry deliberately does not
  require. The README states this honestly and points at the QNX
  Everywhere free SDP download for developers who want to boot.
- No Devpost registration, no submission, and no video recording are
  part of this build. Those need a human maintainer.

## 13. Risks

- The IFS format details come from public documentation and the
  `qnx-ifs` crate, not from a licensed SDP install. If a real
  QNX 8.0 image uses a field the docs do not describe, the parser
  dependency is the authority, and the audit rules degrade to
  warnings rather than hard failures where the format is ambiguous.
- `mkifs` refuses to run without a license key, so the generated
  buildfile cannot be verified end to end by building a real image
  here. Mitigation: the generator output is checked by the project's
  own linter, and the README marks the build step as requiring the
  free QNX SDP.
- The demo video needs a screen recording of the tool running; that
  is a human step.
