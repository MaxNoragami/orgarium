//! Reuse the unchanged prefix and suffix of the previous layout after an edit.
use super::block::Place;
use super::layout::Block;
use org_text::{Piece, Reveal};
use std::ops::Range;

pub fn candidates(
    blocks: Vec<Block>,
    old: &[u64],
    new: &[u64],
    same_source: bool,
) -> impl Iterator<Item = Option<Block>> + use<> {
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
        if i < prefix || i > tail {
            blocks.next()
        } else if i == tail {
            blocks.nth(skip)
        } else {
            None
        }
    })
}

fn local_reveal(reveal: &Reveal, source: Range<usize>) -> impl Iterator<Item = (usize, usize)> {
    reveal
        .range((source.start, 0)..=(source.end, usize::MAX))
        .map(move |&(a, b)| (a - source.start, b - source.start))
}

impl Block {
    pub fn reuse(
        mut self,
        source: &Range<usize>,
        place: Place,
        old: &Reveal,
        new: &Reveal,
    ) -> Option<Self> {
        if self.place != place
            || self.source.len() != source.len()
            || !local_reveal(old, self.source.clone()).eq(local_reveal(new, source.clone()))
        {
            return None;
        }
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
        Some(self)
    }
}
