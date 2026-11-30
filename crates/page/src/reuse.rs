//! Reuse the unchanged prefix and suffix of the previous layout after an edit.
use super::block::Place;
use super::breaker::Caches;
use super::layout::Block;
use org_text::Reveal;
use std::ops::Range;

/// The old block for each of `new` blocks: the first `front` and the last `back` of `blocks` are the same blocks as the first and last new ones; `dropped` takes the old blocks between.
pub fn candidates<F: FnMut(Block)>(
    blocks: Vec<Block>,
    new: usize,
    (front, back): (usize, usize),
    mut dropped: F,
) -> impl Iterator<Item = Option<Block>> + use<F> {
    let front = front.min(blocks.len()).min(new);
    let back = back.min(blocks.len() - front).min(new - front);
    let tail = new - back;
    let skip = blocks.len() - front - back;
    let mut blocks = blocks.into_iter();
    (0..new).map(move |i| {
        if i == front {
            blocks.by_ref().take(skip).for_each(&mut dropped);
        }
        (i < front || i >= tail).then(|| blocks.next()).flatten()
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

    /// The block moved to `source`: what it shows is kept relative to its start.
    fn moved_to(mut self, source: &Range<usize>) -> Self {
        self.source = source.clone();
        self
    }

    /// Give the rows of a block the page no longer shows back to the line cache, so the block that replaces it shapes only the lines that changed.
    pub fn give_back(self, caches: &Caches) {
        for line in self.lines {
            caches.lines.offer(line.key, line.rows);
        }
    }
}
