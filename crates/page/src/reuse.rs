//! Reuse the unchanged prefix and suffix of the previous layout after an edit.
use super::block::Place;
use super::breaker::Caches;
use super::layout::Block;
use org_text::{Piece, Reveal};
use std::ops::Range;

/// The old block for each new one, where the ids say it is the same; `dropped` takes the old blocks that have none.
pub fn candidates<F: FnMut(Block)>(
    blocks: Vec<Block>,
    (old, new): (&[u64], &[u64]),
    same_source: bool,
    mut dropped: F,
) -> impl Iterator<Item = Option<Block>> + use<F> {
    let same = |(a, b): (&u64, &u64)| a == b;
    let prefix = if same_source {
        new.len()
    } else {
        old.iter().zip(new).take_while(|&pair| same(pair)).count()
    };
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|&pair| same(pair))
        .count();
    let tail = new.len() - suffix;
    let skip = old.len() - prefix - suffix;
    let mut blocks = blocks.into_iter();
    (0..new.len()).map(move |i| {
        if i == prefix {
            blocks.by_ref().take(skip).for_each(&mut dropped);
        }
        (i < prefix || i >= tail).then(|| blocks.next()).flatten()
    })
}

fn local_reveal(reveal: &Reveal, source: Range<usize>) -> impl Iterator<Item = (usize, usize)> {
    reveal
        .range((source.start, 0)..=(source.end, usize::MAX))
        .map(move |&(a, b)| (a - source.start, b - source.start))
}

impl Block {
    /// `old` moved to `source`, if it shows the same there; otherwise its rows go back to `caches`.
    pub fn reused(
        old: Option<Self>,
        source: &Range<usize>,
        place: Place,
        (was, now): (&Reveal, &Reveal),
        caches: &Caches,
    ) -> Option<Self> {
        let old = old?;
        let same = old.place == place
            && old.source.len() == source.len()
            && local_reveal(was, old.source.clone()).eq(local_reveal(now, source.clone()));
        if !same {
            old.give_back(caches);
            return None;
        }
        Some(old.moved_to(source))
    }

    /// The block with its ranges moved to start where `source` does.
    fn moved_to(mut self, source: &Range<usize>) -> Self {
        if self.source.start != source.start {
            let (from, to) = (self.source.start, source.start);
            let rebase = |r: &mut Range<usize>| *r = to + (r.start - from)..to + (r.end - from);
            for piece in &mut self.shown.pieces {
                match piece {
                    Piece::Text { source, .. }
                    | Piece::Hidden { source, .. }
                    | Piece::Widget { source, .. } => rebase(source),
                }
            }
            self.chips
                .iter_mut()
                .filter_map(|c| c.source.as_mut())
                .for_each(rebase);
            self.source = source.clone();
        }
        self
    }

    /// Give the rows of a block the page no longer shows back to the line cache, so the block that replaces it shapes only the lines that changed.
    pub fn give_back(self, caches: &Caches) {
        for line in self.lines {
            caches.lines.offer(line.key, line.rows);
        }
    }
}
