//! Minimal buildfile generator: a known-good starting point for a QNX
//! 8.0 QEMU target. The output must pass this project's own linter
//! with zero diagnostics (enforced by a test).

/// Generate a minimal QNX 8.0 buildfile for a QEMU target.
///
/// `target` is `x86_64` or `aarch64`. Host file paths are placeholders
/// the developer replaces with real files from their QNX SDP install.
pub fn generate_buildfile(target: &str) -> Result<String, String> {
    let (cpu, startup) = match target {
        "x86_64" => ("x86_64", "startup-x86_64"),
        "aarch64" => ("aarch64le", "startup-aarch64"),
        other => return Err(format!("unknown target {other}; use x86_64 or aarch64")),
    };
    Ok(format!(
        r#"# QNX Boot Workbench generated buildfile
# Target: QNX 8.0 on QEMU ({cpu})
# Build with: mkifs -v {target}.build {target}.ifs
# Replace the placeholder host paths below with real files from your
# QNX SDP install before building.

[virtual={cpu},raw] .bootstrap = {{
    {startup}
    PATH=/proc/boot:/bin:/usr/bin:/sbin:/usr/sbin LD_LIBRARY_PATH=/proc/boot:/lib:/usr/lib:/lib/dll procnto
}}

[+script] .script = {{
    display_msg "QNX Boot Workbench image starting"
    reopen /dev/console
    waitfor /dev/console 10
    display_msg "Console ready"
}}

[type=link] /tmp=/dev/shmem
[type=link] /dev/console=/dev/ser1

# Placeholder: point these at real host files before building.
# /bin/sh=${{QNX_TARGET}}/{cpu}/bin/sh
# /bin/ls=${{QNX_TARGET}}/{cpu}/bin/ls
"#,
        cpu = cpu,
        target = target,
        startup = startup
    ))
}
