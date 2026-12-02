//! Diff-anchored caret remapping across external disk reloads.

const MAX_LCS_CELLS: usize = 250_000;

/// Map `old_caret` in `old_text` onto the anchored char boundary in `new_text` through a diff.
pub(super) fn remap_caret(old_text: &str, old_caret: usize, new_text: &str) -> usize {
    let caret = old_text.floor_char_boundary(old_caret.min(old_text.len()));
    if old_text == new_text || new_text.is_empty() {
        return caret.min(new_text.len());
    }
    let (p, s) = common_prefix_suffix(old_text, new_text);
    if caret < p {
        return caret;
    }
    if caret >= old_text.len() - s {
        return new_text.len() - (old_text.len() - caret);
    }
    let old_mid = &old_text[p..old_text.len() - s];
    let new_mid = &new_text[p..new_text.len() - s];
    let mapped = p + remap_mid(old_mid, caret - p, new_mid);
    new_text.floor_char_boundary(mapped.min(new_text.len()))
}

fn remap_mid(old_mid: &str, rel: usize, new_mid: &str) -> usize {
    let old_lines = line_spans(old_mid);
    let new_lines = line_spans(new_mid);
    if old_lines.is_empty() || new_lines.is_empty() {
        return 0;
    }
    if old_lines.len().saturating_mul(new_lines.len()) > MAX_LCS_CELLS {
        return map_slice(old_mid, rel, new_mid);
    }
    let matches = lcs_lines(&old_lines, &new_lines);
    let oi = old_lines
        .iter()
        .rposition(|(start, _)| *start <= rel)
        .unwrap_or(0);
    if let Ok(idx) = matches.binary_search_by_key(&oi, |&(o, _)| o) {
        let ni = matches[idx].1;
        return new_lines[ni].0 + (rel - old_lines[oi].0);
    }
    let prev = matches.iter().rev().find(|&&(o, _)| o < oi).copied();
    let next = matches.iter().find(|&&(o, _)| o > oi).copied();
    let (o_lo, n_lo) = prev.map_or((0, 0), |(o, n)| (o + 1, n + 1));
    let (o_hi, n_hi) = next.map_or((old_lines.len(), new_lines.len()), |(o, n)| (o, n));
    if n_lo >= n_hi {
        return new_lines.get(n_lo).map_or(new_mid.len(), |(s, _)| *s);
    }
    let old_line = old_lines[oi].1;
    let col = rel - old_lines[oi].0;
    if o_hi - o_lo == n_hi - n_lo {
        let (new_start, new_line) = new_lines[n_lo + (oi - o_lo)];
        return new_start + map_slice(old_line, col, new_line);
    }
    let best = (n_lo..n_hi)
        .max_by_key(|&ni| {
            let (cp, cs) = common_prefix_suffix(old_line, new_lines[ni].1);
            cp + cs
        })
        .unwrap_or(n_lo);
    let (cp, cs) = common_prefix_suffix(old_line, new_lines[best].1);
    if cp + cs > 0 {
        return new_lines[best].0 + map_slice(old_line, col, new_lines[best].1);
    }
    let o_start = old_lines[o_lo].0;
    let o_end = old_lines[o_hi - 1].0 + old_lines[o_hi - 1].1.len();
    let n_start = new_lines[n_lo].0;
    let n_end = new_lines[n_hi - 1].0 + new_lines[n_hi - 1].1.len();
    n_start
        + map_slice(
            &old_mid[o_start..o_end],
            rel - o_start,
            &new_mid[n_start..n_end],
        )
}

fn line_spans(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut off = 0;
    for line in text.split_inclusive('\n') {
        out.push((off, line));
        off += line.len();
    }
    out
}

fn lcs_lines(a: &[(usize, &str)], b: &[(usize, &str)]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let stride = m + 1;
    let mut dp = vec![0u32; (n + 1) * stride];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * stride + j] = if a[i].1 == b[j].1 {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].1 == b[j].1 {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn map_slice(old: &str, caret: usize, new: &str) -> usize {
    let (p, s) = common_prefix_suffix(old, new);
    if caret < p {
        return caret;
    }
    if caret >= old.len() - s {
        return new.len() - (old.len() - caret);
    }
    let old_span = (old.len() - s - p).max(1);
    let new_span = new.len() - s - p;
    let pos = p + ((caret - p) * new_span) / old_span;
    new.floor_char_boundary(pos.min(new.len()))
}

fn common_prefix_suffix(a: &str, b: &str) -> (usize, usize) {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let mut p = ab.iter().zip(bb).take_while(|(x, y)| x == y).count();
    p = a.floor_char_boundary(p);
    let (at, bt) = (&ab[p..], &bb[p..]);
    let mut s = at
        .iter()
        .rev()
        .zip(bt.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    while s > 0 && (!a.is_char_boundary(a.len() - s) || !b.is_char_boundary(b.len() - s)) {
        s -= 1;
    }
    (p, s)
}
