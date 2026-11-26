# Video demo script: QNX Boot Workbench

Target length: under 3 minutes (aim 2:30). Format: screen recording
with voiceover, terminal only, no face camera. Record on a Linux
machine with the repo built (`cargo build --release`). Keep the
terminal font large (16pt or more) and the window at 1280x720.

## Scene 1: The problem (0:00-0:20)

On screen: terminal, empty prompt.

Narration: "You built a QNX boot image. Will it boot? Today the answer
is: build it, copy it to the target, watch it fail, and guess why.
QNX Boot Workbench answers the question on the host, before the image
ever leaves your machine."

Action: none, just the prompt. Keep it short.

## Scene 2: Inspect (0:20-0:55)

On screen: run the inspect command.

```sh
qnx-boot inspect demo/good.ifs
```

Narration: "First, inspect. The tool parses the IFS image: startup
header, filesystem header, entries, checksums. Ten entries, both
checksums valid, little-endian, uncompressed. This is a good image."

Action: let the output scroll, pause on the checksums lines.

## Scene 3: Audit the broken image (0:55-1:35)

On screen: run the audit on the bad image.

```sh
qnx-boot audit demo/bad.ifs
```

Narration: "Now audit a broken one. Two warnings, each with evidence
and a fix. A symlink points at a file that does not exist in the
image, and bin/sh is world-writable. Nothing here needs target
hardware to find."

Action: pause on each finding. Then run the audit on the good image
to show the contrast:

```sh
qnx-boot audit demo/good.ifs
```

Narration: "The good image passes every rule: zero findings."

## Scene 4: Lint and generate (1:35-2:10)

On screen: lint the generated buildfile, then generate the aarch64 one.

```sh
qnx-boot lint demo/qemu-x86_64.build
qnx-boot generate --target aarch64 --output qemu-aarch64.build
qnx-boot lint qemu-aarch64.build
```

Narration: "The linter checks mkifs buildfiles against the QNX 8.0
grammar: attributes, types, virtual bootfiles, bootstrap order. And
the generator writes a minimal buildfile that lints clean, for QEMU
x86_64 or aarch64."

Action: show the generated file briefly with `cat` (first 15 lines).

## Scene 5: Extract and report (2:10-2:30)

On screen: extract, then open the HTML report in a browser.

```sh
qnx-boot extract demo/good.ifs --out-dir extracted
qnx-boot report demo/bad.ifs --output report.html
```

Narration: "Extract pulls the files out safely, and report writes a
self-contained HTML audit you can send to a teammate. That is QNX Boot
Workbench: inspect, audit, lint, generate, extract, report. No target
hardware, no license key."

Action: show the report in the browser for a few seconds, end on the
findings section.

## Recording checklist

- [ ] Terminal at 1280x720, font 16pt or larger
- [ ] `cargo build --release` done before recording
- [ ] `demo/` images present (good, bad, good-be, good-zlib)
- [ ] No typos in commands; rehearse once
- [ ] Voiceover recorded clean, no background noise
- [ ] Final video under 3 minutes, uploaded to YouTube as public or unlisted
- [ ] Video shows the tool actually running (no slides in place of the demo)
