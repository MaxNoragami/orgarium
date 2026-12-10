use notebook::Index;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    NoOp,
    Impossible,
    Clash { target: PathBuf, can_replace: bool },
    Ok(PathBuf),
}

pub fn check_move(from: &Path, dir: &Path, here: &Index) -> Move {
    let Some(name) = from.file_name().filter(|_| !dir.starts_with(from)) else {
        return Move::Impossible;
    };
    let target = dir.join(name);
    match target == from {
        true => Move::NoOp,
        false => landing(from, target, here),
    }
}

fn landing(from: &Path, target: PathBuf, here: &Index) -> Move {
    if from.starts_with(&target) {
        return Move::Clash {
            target,
            can_replace: false,
        };
    }
    match here.has(&target) {
        true => Move::Clash {
            target,
            can_replace: true,
        },
        false => Move::Ok(target),
    }
}
