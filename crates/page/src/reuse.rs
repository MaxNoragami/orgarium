//! Reuse the unchanged prefix and suffix of the previous layout after an edit.
use super::block::{Pass, Place};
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

/// The ranges of `reveal` that reach past the end of the block they start in, such as the settings block's, where `end` gives the end of the block that holds an offset. Found once a layout, so each block looks only at these besides the ranges that start in it.
pub fn wide(reveal: &Reveal, end: impl Fn(usize) -> Option<usize>) -> Vec<(usize, usize)> {
    (reveal.iter())
        .filter(|&&(a, b)| end(a).is_some_and(|e| b > e))
        .copied()
        .collect()
}

/// The ranges of `reveal` that reach into `source`, counted from its start, with `wide` those that start above it.
fn local_reveal<'a>(
    reveal: &'a Reveal,
    wide: &'a [(usize, usize)],
    source: Range<usize>,
) -> impl Iterator<Item = (isize, isize)> + 'a {
    let start = source.start as isize;
    let above = (wide.iter()).filter(move |&&(a, b)| a < source.start && b >= source.start);
    (above.chain(reveal.range((source.start, 0)..=(source.end, usize::MAX))))
        .map(move |&(a, b)| (a as isize - start, b as isize - start))
}

impl Block {
    /// `old` moved to `source`, if it shows the same there; otherwise its rows go back to `caches`.
    pub fn reused(
        old: Option<Self>,
        source: &Range<usize>,
        place: Place,
        (was, now): (&Reveal, &Reveal),
        pass: &Pass,
    ) -> Option<Self> {
        let old = old?;
        let caches = pass.caches;
        let (wide_was, wide_now) = (&pass.wide.0, &pass.wide.1);
        let same = old.place == place
            && old.source.len() == source.len()
            && local_reveal(was, wide_was, old.source.clone()).eq(local_reveal(
                now,
                wide_now,
                source.clone(),
            ));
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
