//! Safe extraction: files from an image are written under an output
//! directory with no path traversal, no symlink following, and byte caps.

use std::path::{Component, Path, PathBuf};

use crate::error::{QnxBootError, Result};
use crate::image::{ImageModel, OwnedKind};

pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
pub const DEFAULT_MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct ExtractOutcome {
    pub files_written: usize,
    pub bytes_written: u64,
    pub symlinks_created: Vec<String>,
    pub symlinks_skipped: Vec<String>,
    pub devices_skipped: Vec<String>,
}

/// Check that a stored path stays inside the output directory.
/// Returns the joined path, or an error.
pub fn safe_join(out_dir: &Path, stored: &str) -> Result<PathBuf> {
    let path = Path::new(stored);
    if path.is_absolute() {
        return Err(QnxBootError::UnsafePath(format!(
            "absolute path {stored:?}"
        )));
    }
    let mut joined = out_dir.to_path_buf();
    for component in path.components() {
        match component {
            Component::Normal(part) => joined.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(QnxBootError::UnsafePath(format!(
                    ".. component in {stored:?}"
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(QnxBootError::UnsafePath(format!(
                    "absolute path {stored:?}"
                )));
            }
        }
    }
    Ok(joined)
}

pub struct ExtractOptions {
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
    pub allow_symlinks: bool,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        ExtractOptions {
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            allow_symlinks: false,
        }
    }
}

/// Extract every entry of a parsed image into `out_dir`.
pub fn extract(
    model: &ImageModel,
    out_dir: &Path,
    options: &ExtractOptions,
) -> Result<ExtractOutcome> {
    let Some(parsed) = &model.parsed else {
        return Err(QnxBootError::Parse(
            model
                .parse_error
                .clone()
                .unwrap_or_else(|| "image did not parse".to_string()),
        ));
    };
    std::fs::create_dir_all(out_dir)
        .map_err(|e| QnxBootError::Io(out_dir.display().to_string(), e))?;
    let mut outcome = ExtractOutcome::default();
    for entry in &parsed.entries {
        match &entry.kind {
            OwnedKind::Dir => {
                let dest = safe_join(out_dir, &entry.path)?;
                std::fs::create_dir_all(&dest)
                    .map_err(|e| QnxBootError::Io(dest.display().to_string(), e))?;
            }
            OwnedKind::File { bytes, .. } => {
                if bytes.len() as u64 > options.max_file_bytes {
                    return Err(QnxBootError::CapExceeded(format!(
                        "{} is {} bytes, over the {} byte per-file cap",
                        entry.path,
                        bytes.len(),
                        options.max_file_bytes
                    )));
                }
                if outcome.bytes_written + bytes.len() as u64 > options.max_total_bytes {
                    return Err(QnxBootError::CapExceeded(format!(
                        "total extracted bytes would exceed the {} byte cap",
                        options.max_total_bytes
                    )));
                }
                let dest = safe_join(out_dir, &entry.path)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| QnxBootError::Io(parent.display().to_string(), e))?;
                }
                std::fs::write(&dest, bytes)
                    .map_err(|e| QnxBootError::Io(dest.display().to_string(), e))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = entry.mode & 0o7777;
                    let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(mode));
                }
                outcome.files_written += 1;
                outcome.bytes_written += bytes.len() as u64;
            }
            OwnedKind::Symlink { target } => {
                if !options.allow_symlinks {
                    outcome.symlinks_skipped.push(entry.path.clone());
                    continue;
                }
                // Absolute targets point at the target system's root, not
                // at the extraction directory; never recreate them.
                let target_path = Path::new(target);
                if target_path.is_absolute() {
                    outcome.symlinks_skipped.push(entry.path.clone());
                    continue;
                }
                // Only recreate the link when the target stays inside the
                // output directory.
                let dir = Path::new(&entry.path)
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_default();
                let resolved = dir.join(target_path);
                if resolved.components().any(|c| c == Component::ParentDir) {
                    outcome.symlinks_skipped.push(entry.path.clone());
                    continue;
                }
                let dest = safe_join(out_dir, &entry.path)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| QnxBootError::Io(parent.display().to_string(), e))?;
                }
                #[cfg(unix)]
                {
                    std::os::unix::fs::symlink(target, &dest)
                        .map_err(|e| QnxBootError::Io(dest.display().to_string(), e))?;
                }
                outcome.symlinks_created.push(entry.path.clone());
            }
            _ => {
                outcome.devices_skipped.push(entry.path.clone());
            }
        }
    }
    Ok(outcome)
}
