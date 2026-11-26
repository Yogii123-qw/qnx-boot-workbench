use clap::{Parser, Subcommand};

/// Inspect, audit, lint, and generate QNX 8.0 boot images without
/// target hardware or a QNX license.
#[derive(Debug, Parser)]
#[command(name = "qnx-boot", version, about)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Parse a boot image and show its structure.
    Inspect {
        /// Path to the .ifs image file.
        image: String,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Run the boot-health audit rules over an image.
    Audit {
        /// Path to the .ifs image file.
        image: String,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Lint an mkifs buildfile.
    Lint {
        /// Path to the buildfile.
        buildfile: String,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Generate a minimal buildfile for a QEMU target.
    Generate {
        /// Target CPU: x86_64 or aarch64.
        #[arg(long, default_value = "x86_64")]
        target: String,
        /// Write to this file instead of stdout.
        #[arg(long)]
        output: Option<String>,
    },
    /// Extract files from an image into a directory, safely.
    Extract {
        /// Path to the .ifs image file.
        image: String,
        /// Output directory.
        #[arg(long)]
        out_dir: String,
        /// Recreate symlinks whose targets stay inside the output directory.
        #[arg(long)]
        allow_symlinks: bool,
    },
    /// Write a self-contained HTML audit report.
    Report {
        /// Path to the .ifs image file.
        image: String,
        /// Output HTML file.
        #[arg(long)]
        output: String,
    },
}
