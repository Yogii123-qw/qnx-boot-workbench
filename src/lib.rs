pub mod audit;
pub mod buildfile;
pub mod cli;
pub mod error;
pub mod extract;
pub mod generate;
pub mod image;
pub mod report;
pub mod rules;

use std::io::Write;

use clap::Parser;
use serde::Serialize;

use cli::{Cli, Command};
use error::{QnxBootError, Result};

/// Parse CLI arguments and run the requested subcommand.
/// Returns the process exit code.
pub fn run_cli() -> i32 {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("qnx-boot: {e}");
            1
        }
    }
}

fn run(cli: &Cli) -> Result<i32> {
    match &cli.command {
        Command::Inspect { image, json } => cmd_inspect(image, *json),
        Command::Audit { image, json } => cmd_audit(image, *json),
        Command::Lint { buildfile, json } => cmd_lint(buildfile, *json),
        Command::Generate { target, output } => cmd_generate(target, output.as_deref()),
        Command::Extract {
            image,
            out_dir,
            allow_symlinks,
        } => cmd_extract(image, out_dir, *allow_symlinks),
        Command::Report { image, output } => cmd_report(image, output),
    }
}

#[derive(Serialize)]
struct InspectOutput {
    file: String,
    size_bytes: usize,
    endian: String,
    compression: String,
    mountpoint: String,
    image_size: usize,
    entries: usize,
    omitted_dirents: usize,
    startup_present: bool,
    machine: Option<i16>,
    startup_vaddr: Option<u32>,
    ram_size: Option<u32>,
    image_checksum_valid: Option<bool>,
    startup_checksum_valid: Option<bool>,
}

fn cmd_inspect(image_path: &str, json: bool) -> Result<i32> {
    let model = image::load_image(image_path)?;
    let Some(parsed) = &model.parsed else {
        return Err(QnxBootError::Parse(
            model
                .parse_error
                .unwrap_or_else(|| "image did not parse".to_string()),
        ));
    };
    let output = InspectOutput {
        file: image_path.to_string(),
        size_bytes: model.raw.len(),
        endian: image::endian_name(parsed.endian).to_string(),
        compression: parsed
            .startup
            .map(|s| image::compress_name(s.compress).to_string())
            .unwrap_or_else(|| "none".to_string()),
        mountpoint: parsed.header.mountpoint.clone(),
        image_size: parsed.header.image_size,
        entries: parsed.entries.len(),
        omitted_dirents: parsed.omitted_dirents,
        startup_present: parsed.startup.is_some(),
        machine: parsed.startup.map(|s| s.machine),
        startup_vaddr: parsed.startup.map(|s| s.startup_vaddr),
        ram_size: parsed.startup.map(|s| s.ram_size),
        image_checksum_valid: parsed.image_checksum.map(|c| c.valid()),
        startup_checksum_valid: parsed.startup_checksum.map(|c| c.valid()),
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&output).unwrap());
        return Ok(0);
    }
    println!("Image: {}", output.file);
    println!("Size: {} bytes", output.size_bytes);
    println!("Byte order: {}", output.endian);
    println!("Compression: {}", output.compression);
    println!("Mountpoint: {}", output.mountpoint);
    println!("Filesystem size: {} bytes", output.image_size);
    println!("Entries: {}", output.entries);
    if output.omitted_dirents > 0 {
        println!("Skipped zero-inode dirents: {}", output.omitted_dirents);
    }
    if let Some(machine) = output.machine {
        println!("Target machine: {machine}");
    }
    if let Some(vaddr) = output.startup_vaddr {
        println!("Startup virtual address: 0x{vaddr:08x}");
    }
    if let Some(ram) = output.ram_size {
        println!("Startup RAM size: {ram} bytes");
    }
    println!(
        "Startup header: {}",
        if output.startup_present {
            "present"
        } else {
            "absent (bare imagefs)"
        }
    );
    println!(
        "Filesystem checksum: {}",
        match output.image_checksum_valid {
            Some(true) => "valid",
            Some(false) => "MISMATCH",
            None => "not present",
        }
    );
    println!(
        "Startup checksum: {}",
        match output.startup_checksum_valid {
            Some(true) => "valid",
            Some(false) => "MISMATCH",
            None => "not present",
        }
    );
    println!();
    println!("{:>8}  {:<6} {:>8}  path", "ino", "type", "mode");
    for entry in &parsed.entries {
        let size = match &entry.kind {
            image::OwnedKind::File { size, .. } => size.to_string(),
            image::OwnedKind::Symlink { target } => format!("-> {target}"),
            image::OwnedKind::Char { dev, rdev }
            | image::OwnedKind::Block { dev, rdev }
            | image::OwnedKind::Fifo { dev, rdev }
            | image::OwnedKind::Named { dev, rdev }
            | image::OwnedKind::Socket { dev, rdev } => {
                format!("dev=0x{dev:x} rdev=0x{rdev:x}")
            }
            _ => "-".to_string(),
        };
        println!(
            "{:>8}  {:<6} {:>8o}  {} {}",
            entry.ino,
            entry.kind.type_name(),
            entry.mode,
            if entry.path.is_empty() {
                "/"
            } else {
                &entry.path
            },
            size
        );
    }
    Ok(0)
}

fn cmd_audit(image_path: &str, json: bool) -> Result<i32> {
    let model = image::load_image(image_path)?;
    let report = audit::audit(&model);
    if json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        return Ok(if report.has_errors() { 1 } else { 0 });
    }
    println!("Audit: {image_path}");
    println!(
        "Result: {} errors, {} warnings, {} notes",
        report.error_count, report.warning_count, report.note_count
    );
    if !report.fully_parsed {
        println!("Note: the image could not be fully parsed; only header rules ran.");
        if let Some(e) = &report.parse_error {
            println!("Parser error: {e}");
        }
    }
    for finding in &report.findings {
        println!();
        println!(
            "[{}] {} ({})",
            finding.severity.as_str(),
            finding.title,
            finding.id
        );
        println!("  Evidence: {}", finding.evidence);
        println!("  Fix: {}", finding.fix);
    }
    if report.findings.is_empty() {
        println!("No findings. Every audit rule passed.");
    }
    Ok(if report.has_errors() { 1 } else { 0 })
}

#[derive(Serialize)]
struct LintOutput {
    file: String,
    entries: usize,
    diagnostics: Vec<LintDiagnostic>,
}

#[derive(Serialize)]
struct LintDiagnostic {
    code: String,
    line: usize,
    message: String,
    hint: String,
}

fn cmd_lint(buildfile_path: &str, json: bool) -> Result<i32> {
    let text = std::fs::read_to_string(buildfile_path)
        .map_err(|e| QnxBootError::Io(buildfile_path.to_string(), e))?;
    let parsed = buildfile::parse_buildfile(&text);
    if json {
        let output = LintOutput {
            file: buildfile_path.to_string(),
            entries: parsed.entries.len(),
            diagnostics: parsed
                .diagnostics
                .iter()
                .map(|d| LintDiagnostic {
                    code: d.code.to_string(),
                    line: d.line,
                    message: d.message.clone(),
                    hint: d.hint.clone(),
                })
                .collect(),
        };
        println!("{}", serde_json::to_string_pretty(&output).unwrap());
        return Ok(if parsed.diagnostics.is_empty() { 0 } else { 1 });
    }
    println!("Lint: {buildfile_path}");
    println!("Entries: {}", parsed.entries.len());
    if parsed.diagnostics.is_empty() {
        println!("No diagnostics. The buildfile parses clean.");
    } else {
        for d in &parsed.diagnostics {
            println!();
            println!("line {} [{}] {}", d.line, d.code, d.message);
            println!("  Hint: {}", d.hint);
        }
    }
    Ok(if parsed.diagnostics.is_empty() { 0 } else { 1 })
}

fn cmd_generate(target: &str, output: Option<&str>) -> Result<i32> {
    let text = generate::generate_buildfile(target).map_err(QnxBootError::Message)?;
    match output {
        Some(path) => {
            std::fs::write(path, &text).map_err(|e| QnxBootError::Io(path.to_string(), e))?;
            println!("Wrote {path}");
        }
        None => {
            print!("{text}");
            std::io::stdout().flush().ok();
        }
    }
    Ok(0)
}

fn cmd_extract(image_path: &str, out_dir: &str, allow_symlinks: bool) -> Result<i32> {
    let model = image::load_image(image_path)?;
    let options = extract::ExtractOptions {
        allow_symlinks,
        ..Default::default()
    };
    let outcome = extract::extract(&model, std::path::Path::new(out_dir), &options)?;
    println!(
        "Extracted {} files ({} bytes) to {out_dir}",
        outcome.files_written, outcome.bytes_written
    );
    if !outcome.symlinks_created.is_empty() {
        println!("Recreated {} symlinks", outcome.symlinks_created.len());
    }
    if !outcome.symlinks_skipped.is_empty() {
        println!(
            "Skipped {} symlinks (use --allow-symlinks to recreate safe ones)",
            outcome.symlinks_skipped.len()
        );
    }
    if !outcome.devices_skipped.is_empty() {
        println!("Skipped {} device entries", outcome.devices_skipped.len());
    }
    Ok(0)
}

fn cmd_report(image_path: &str, output: &str) -> Result<i32> {
    let model = image::load_image(image_path)?;
    let audit_report = audit::audit(&model);
    let html = report::render_report(&model, &audit_report, image_path);
    std::fs::write(output, html).map_err(|e| QnxBootError::Io(output.to_string(), e))?;
    println!(
        "Wrote {output} ({} errors, {} warnings, {} notes)",
        audit_report.error_count, audit_report.warning_count, audit_report.note_count
    );
    Ok(if audit_report.has_errors() { 1 } else { 0 })
}
