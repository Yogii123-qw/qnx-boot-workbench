# Codelab: Inspect and validate a QNX 8.0 boot image without target hardware

A hands-on tutorial for QNX 8.0 developers. You will inspect a boot
image, break it on purpose, catch the break with the audit rules, fix a
buildfile with the linter, and generate a starting buildfile for QEMU.
No target hardware, no QNX license, no SDP install needed. About 20
minutes.

## What you need

- A Linux machine (or WSL) with Rust 1.74 or newer.
- This repo, cloned.

```sh
git clone https://github.com/Yogii123-qw/qnx-boot-workbench.git
cd qnx-boot-workbench
cargo build --release
```

Use `./target/release/qnx-boot` for every command below, or run
`cargo install --path .` once and use `qnx-boot`.

## 1. Look inside a boot image

The `demo/` directory holds synthetic IFS images built for this
tutorial. They follow the real on-disk format: a 256-byte startup
header, then an `imagefs` filesystem with a directory chain, file
data, and trailer checksums.

```sh
./target/release/qnx-boot inspect demo/good.ifs
```

You should see 10 entries: a root directory, `bin/sh`, a symlink,
`dev/console`, a `startup-x86_64` bootstrap program, `procnto`, and a
`.script` startup script. Both checksums read `valid`.

```text
Image: demo/good.ifs
Size: 872 bytes
Byte order: little-endian
Compression: none
Mountpoint: /fs
Filesystem size: 608 bytes
Entries: 10
Target machine: 1
Startup virtual address: 0x00100000
Startup RAM size: 4096 bytes
Startup header: present
Filesystem checksum: valid
Startup checksum: valid
```

Try the other two variants: `demo/good-be.ifs` is the same image in
big-endian, and `demo/good-zlib.ifs` is the same image with the
filesystem zlib-compressed. The inspect output shows the difference in
the byte order and compression lines; the entries are identical.

## 2. Audit a good image, then a broken one

```sh
./target/release/qnx-boot audit demo/good.ifs
```

Result: `0 errors, 0 warnings, 0 notes`. Every rule passed.

```sh
./target/release/qnx-boot audit demo/bad.ifs
```

Result: `0 errors, 2 warnings, 0 notes`. Two findings, each with
evidence and a fix:

```text
[warning] Symlink target is missing from the image (DANGLING_SYMLINK)
  Evidence: bin/link points at /bin/missing
  Fix: Point the link at a file that exists in the image, or remove the link.

[warning] World-writable entries in the image (WORLD_WRITABLE)
  Evidence: 1 entry is world-writable: bin/sh
  Fix: Drop the world-write bit with perms= in the buildfile unless the file must be writable by everyone.
```

The exit code is 0 for warnings and 1 when an error-severity finding
exists, so you can gate a build on it.

## 3. Break an image yourself

Pick any byte inside the stored `bin/sh` contents and flip it. The
parser still reads the image, but the filesystem trailer checksum no
longer matches, and the audit tells you exactly that:

```sh
cp demo/good.ifs /tmp/broken.ifs
python3 -c "
data = bytearray(open('/tmp/broken.ifs','rb').read())
pos = data.find(b'#!/bin/sh')
data[pos] = ord('X')
open('/tmp/broken.ifs','wb').write(data)
"
./target/release/qnx-boot audit /tmp/broken.ifs
```

Look for `IMG_CHECKSUM_MISMATCH`. The stored trailer word and the
recomputed word are both printed, so you can see the image was edited
after `mkifs` wrote it.

Try the same trick on the first byte of the startup program (offset
256) and watch `HDR_CHECKSUM_MISMATCH` appear instead.

## 4. Lint a buildfile

```sh
./target/release/qnx-boot lint demo/qemu-x86_64.build
```

`No diagnostics. The buildfile parses clean.` Now break it. Open the
file and change `[type=link]` to `[type=banana]`, then lint again:

```text
line 14 [BF_BAD_TYPE] type=banana is not a known file type
  Hint: Use link, fifo, file, or dir.
```

Other things to try, one at a time:

- Split the attributes into two bracket pairs: `[uid=5] [gid=5]` gives
  `BF_SPLIT_ATTRS`.
- Put spaces around `=`: `[uid = 5]` gives `BF_SPACE_AROUND_EQ`.
- Swap the bootstrap order so `procnto` comes before `startup-x86_64`:
  `BF_BOOTSTRAP_ORDER`.
- Add a pipe to the script file: `ls /bin | grep sh` gives
  `BF_SCRIPT_CONSTRUCT`, because procnto scripts support no pipes.

## 5. Generate a starting buildfile

```sh
./target/release/qnx-boot generate --target aarch64 --output qemu-aarch64.build
./target/release/qnx-boot lint qemu-aarch64.build
```

The generated file is minimal on purpose: a `[virtual=aarch64le,raw]`
bootstrap with `startup-aarch64` first and `procnto` last, a `[+script]`
file that prints a message and reopens the console, and two link
entries. It lints clean. The host file paths at the bottom are
placeholders: point them at real files from your QNX SDP install, then
build with `mkifs -v qemu-aarch64.build qemu-aarch64.ifs`.

## 6. Extract files safely

```sh
./target/release/qnx-boot extract demo/good.ifs --out-dir extracted
find extracted -type f | sort
```

Five files come out. The symlink is skipped by default (it is
reported, not followed) and the device entry is skipped. Pass
`--allow-symlinks` to recreate links whose targets stay inside the
output directory. A crafted image with a `../` path is rejected
outright; try it by extracting an image whose entries include one
(the test suite in `tests/extract_tests.rs` shows how).

## 7. Write the HTML report

```sh
./target/release/qnx-boot report demo/bad.ifs --output report.html
```

Open `report.html` in a browser. It is one self-contained file: no
network requests, light and dark themes. It lists the image facts, the
findings with fix hints, and the full entry table.

## What you learned

- The IFS format: startup header, `imagefs` header, dirent chain,
  trailer checksums (negated word sums).
- The checks that matter before a boot: checksums, boot order,
  procnto present, a console device, a runnable script, safe
  permissions, no dangling links.
- The `mkifs` buildfile grammar: attributes in one bracket pair,
  `type=` values, `virtual=` CPU and bootfile, bootstrap order.

## Going further

- Run `cargo test` and read `tests/fixture.rs` to see how the synthetic
  images are built byte by byte. Every audit rule has a passing test
  and a failing test on a mutated fixture.
- Read `SPEC.md` for the full byte-level format reference and the 22
  rules.
- To build a real image, get the free QNX SDP 8.0 from qnx.software,
  replace the placeholder host paths in the generated buildfile, and
  run `mkifs`. To boot it, use QEMU with the matching target.
