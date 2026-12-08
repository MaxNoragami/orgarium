use super::normalize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nested {
    pub outer: PathBuf,
    pub inner: PathBuf,
}

impl std::fmt::Display for Nested {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the notebook {} is inside the notebook {}, and notebooks do not nest",
            self.inner.display(),
            self.outer.display()
        )
    }
}

pub fn nested(folders: &[PathBuf]) -> Vec<Nested> {
    let folders: Vec<_> = folders.iter().map(|f| resolve_folder(f)).collect();
    let mut pairs = Vec::new();
    for (i, a) in folders.iter().enumerate() {
        for b in &folders[i + 1..] {
            let (outer, inner) = if a == b {
                continue;
            } else if b.starts_with(a) {
                (a, b)
            } else if a.starts_with(b) {
                (b, a)
            } else {
                continue;
            };
            pairs.push(Nested {
                outer: outer.clone(),
                inner: inner.clone(),
            });
        }
    }
    pairs
}

/// Resolves symlinks through the nearest existing ancestor, so a folder not made yet resolves too.
pub fn resolve_folder(folder: &Path) -> PathBuf {
    let folder = normalize(&std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()));
    for base in folder.ancestors() {
        if let Ok(real) = crate::canonicalize(base) {
            let rest = folder.strip_prefix(base).expect("an ancestor");
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    folder
}
