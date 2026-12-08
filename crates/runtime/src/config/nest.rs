use super::normalize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nested {
    pub outer: PathBuf,
    pub inner: PathBuf,
}

impl std::fmt::Display for Nested {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (inner, outer) = (self.inner.display(), self.outer.display());
        if self.inner == self.outer {
            write!(f, "the notebook {inner} has a tab already")
        } else {
            write!(
                f,
                "the notebook {inner} is inside the notebook {outer}, and notebooks do not nest"
            )
        }
    }
}

/// The folders left out, each with the first one it is inside or repeats.
pub fn nested(folders: &[PathBuf]) -> Vec<Nested> {
    left_out(folders)
        .into_iter()
        .map(|(_, pair)| pair)
        .collect()
}

pub(super) fn left_out(folders: &[PathBuf]) -> Vec<(usize, Nested)> {
    let folders: Vec<_> = folders.iter().map(|f| resolve_folder(f)).collect();
    let mut out = Vec::new();
    for (j, inner) in folders.iter().enumerate() {
        let outer = folders
            .iter()
            .enumerate()
            .find(|(i, outer)| *i != j && inner.starts_with(outer) && (inner != *outer || *i < j));
        if let Some((_, outer)) = outer {
            let pair = Nested {
                outer: outer.clone(),
                inner: inner.clone(),
            };
            out.push((j, pair));
        }
    }
    out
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
