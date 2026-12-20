use crate::plan::{render_template, PlannedAction};
use crate::rule::Action;
use crate::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// What happened. The UI uses this for the activity log and for undo.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Moved { from: PathBuf, to: PathBuf },
    Copied { from: PathBuf, to: PathBuf },
    Renamed { from: PathBuf, to: PathBuf },
    Recycled { from: PathBuf },
    Deleted { from: PathBuf },
}

/// Carry out one planned action. `folder` is the rule's watched folder.
pub fn apply(planned: &PlannedAction, folder: &Path) -> Result<Outcome, Error> {
    let from = planned.file.clone();
    match &planned.action {
        Action::Move { destination } => {
            let to = unique_target(&dest_dir(folder, destination)?, &from);
            move_file(&from, &to)?;
            Ok(Outcome::Moved { from, to })
        }
        Action::Copy { destination } => {
            let to = unique_target(&dest_dir(folder, destination)?, &from);
            fs::copy(&from, &to)?;
            Ok(Outcome::Copied { from, to })
        }
        Action::Rename { template } => {
            let name = render_template(template, &from);
            let dir = from.parent().unwrap_or(Path::new("."));
            let to = unique_target(dir, Path::new(&name));
            fs::rename(&from, &to)?;
            Ok(Outcome::Renamed { from, to })
        }
        Action::Recycle => {
            trash::delete(&from).map_err(|e| Error::Recycle(e.to_string()))?;
            Ok(Outcome::Recycled { from })
        }
        Action::DeletePermanently => {
            fs::remove_file(&from)?;
            Ok(Outcome::Deleted { from })
        }
    }
}

fn dest_dir(folder: &Path, destination: &Path) -> Result<PathBuf, Error> {
    // Same rule as the planner: relative paths sit inside the watched folder.
    let dir = if destination.is_absolute() {
        destination.to_path_buf()
    } else {
        folder.join(destination)
    };
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn move_file(from: &Path, to: &Path) -> Result<(), Error> {
    // rename fails across drives, so fall back to copy then remove.
    if fs::rename(from, to).is_err() {
        fs::copy(from, to)?;
        fs::remove_file(from)?;
    }
    Ok(())
}

/// Never overwrite. "a.pdf" becomes "a (1).pdf", "a (2).pdf", ...
fn unique_target(dir: &Path, file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default();
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = Path::new(name).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}
