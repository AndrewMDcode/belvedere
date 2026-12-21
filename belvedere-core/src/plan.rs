use crate::matching::matches;
use crate::rule::*;
use crate::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// One thing the engine would do. Safe to show to the user before it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedAction {
    pub rule: String,
    pub file: PathBuf,
    pub action: Action,
    /// Final path after the action (for move, copy, rename). None for delete.
    pub target: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PlanOptions {
    /// Skip files changed more recently than this. Avoids half-written downloads.
    pub settle_time: Duration,
    /// Skip hidden and system files.
    pub skip_hidden: bool,
    pub now: SystemTime,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            settle_time: Duration::from_secs(60),
            skip_hidden: true,
            now: SystemTime::now(),
        }
    }
}

const PARTIAL_EXTENSIONS: &[&str] = &["crdownload", "part", "partial", "tmp", "download", "opdownload"];

/// Dry run. Reads the folder and returns what the rule would do. Changes nothing.
pub fn plan(rule: &Rule, opts: &PlanOptions) -> Result<Vec<PlannedAction>, Error> {
    if !rule.enabled {
        return Ok(vec![]);
    }
    if !rule.folder.is_dir() {
        return Err(Error::FolderMissing(rule.folder.clone()));
    }
    let skip_dir = destination_dir(rule);
    let mut files = vec![];
    collect(&rule.folder, rule.recursive, &skip_dir, &mut files)?;
    files.sort();

    let mut out = vec![];
    for path in files {
        let Ok(meta) = fs::metadata(&path) else { continue };
        if is_partial(&path) || (opts.skip_hidden && is_hidden(&path, &meta)) {
            continue;
        }
        if let Ok(modified) = meta.modified() {
            let age = opts.now.duration_since(modified).unwrap_or(Duration::ZERO);
            if age < opts.settle_time {
                continue;
            }
        }
        if matches(rule, &path, &meta, opts.now)? {
            let target = target_for(rule, &path);
            out.push(PlannedAction {
                rule: rule.name.clone(),
                file: path,
                action: rule.action.clone(),
                target,
            });
        }
    }
    Ok(out)
}

pub(crate) fn resolve_destination(rule: &Rule, dest: &Path) -> PathBuf {
    if dest.is_absolute() {
        dest.to_path_buf()
    } else {
        rule.folder.join(dest)
    }
}

fn destination_dir(rule: &Rule) -> Option<PathBuf> {
    match &rule.action {
        Action::Move { destination } | Action::Copy { destination } => {
            Some(resolve_destination(rule, destination))
        }
        _ => None,
    }
}

fn target_for(rule: &Rule, file: &Path) -> Option<PathBuf> {
    let name = file.file_name()?;
    match &rule.action {
        Action::Move { destination } | Action::Copy { destination } => {
            Some(resolve_destination(rule, destination).join(name))
        }
        Action::Rename { template } => Some(file.with_file_name(render_template(template, file))),
        Action::Recycle | Action::DeletePermanently => None,
    }
}

pub(crate) fn render_template(template: &str, file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = file.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    let now = chrono::Local::now();
    let s = template
        .replace("[filename]", &stem)
        .replace("[fullname]", &format!("{stem}{ext}"))
        .replace("[ext]", &ext)
        .replace("[YYYY]", &now.format("%Y").to_string())
        .replace("[MM]", &now.format("%m").to_string())
        .replace("[DD]", &now.format("%d").to_string());
    // Remove characters Windows does not allow in names.
    s.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect()
}

fn collect(dir: &Path, recursive: bool, skip: &Option<PathBuf>, out: &mut Vec<PathBuf>) -> Result<(), Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue; // never follow links
        }
        if ft.is_dir() {
            // Do not look inside the destination folder, or rules would loop.
            if recursive && skip.as_deref() != Some(path.as_path()) {
                collect(&path, recursive, skip, out)?;
            }
        } else if ft.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn is_partial(path: &Path) -> bool {
    path.extension()
        .map(|e| PARTIAL_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(windows)]
fn is_hidden(_path: &Path, meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    meta.file_attributes() & (HIDDEN | SYSTEM) != 0
}

#[cfg(not(windows))]
fn is_hidden(path: &Path, _meta: &fs::Metadata) -> bool {
    path.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(false)
}
