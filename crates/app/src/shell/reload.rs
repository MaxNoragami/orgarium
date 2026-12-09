//! Keeping the caret on the same text when a note is reloaded after a change on disk.

const MAX_LCS_CELLS: usize = 250_000;

/// Where `old_caret` lands in `new_text`: on the same text, found by diffing the old text against the new.
pub(super) fn remap_caret(old_text: &str, old_caret: usize, new_text: &str) -> usize {
    let caret = old_text.floor_char_boundary(old_caret.min(old_text.len()));
    if old_text == new_text || new_text.is_empty() {
        return caret.min(new_text.len());
    }
    let (p, s) = common_affixes(old_text, new_text);
    if caret < p {
        return caret;
    }
    if caret >= old_text.len() - s {
        return new_text.len() - (old_text.len() - caret);
    }
    let mapped = p + remap_mid(
        &old_text[p..old_text.len() - s],
        caret - p,
        &new_text[p..new_text.len() - s],
    );
    new_text.floor_char_boundary(mapped.min(new_text.len()))
}

fn remap_mid(old_mid: &str, rel: usize, new_mid: &str) -> usize {
    fn spans(t: &str) -> Vec<(usize, &str)> {
        let mut off = 0;
        t.split_inclusive('\n')
            .map(|l| {
                let s = off;
                off += l.len();
                (s, l)
            })
            .collect()
    }
    let (old_lines, new_lines) = (spans(old_mid), spans(new_mid));
    if old_lines.is_empty() || new_lines.is_empty() {
        return 0;
    }
    if old_lines.len().saturating_mul(new_lines.len()) > MAX_LCS_CELLS {
        return map_slice(old_mid, rel, new_mid);
    }
    let matches = lcs_lines(&old_lines, &new_lines);
    let oi = old_lines.iter().rposition(|(s, _)| *s <= rel).unwrap_or(0);
    if let Ok(idx) = matches.binary_search_by_key(&oi, |&(o, _)| o) {
        return new_lines[matches[idx].1].0 + (rel - old_lines[oi].0);
    }
    let (o_lo, n_lo) = matches
        .iter()
        .rev()
        .find(|&&(o, _)| o < oi)
        .map_or((0, 0), |&(o, n)| (o + 1, n + 1));
    let (o_hi, n_hi) = matches
        .iter()
        .find(|&&(o, _)| o > oi)
        .copied()
        .unwrap_or((old_lines.len(), new_lines.len()));
    if n_lo >= n_hi {
        return new_lines.get(n_lo).map_or(new_mid.len(), |(s, _)| *s);
    }
    let (old_line, col) = (old_lines[oi].1, rel - old_lines[oi].0);
    let same_len = o_hi - o_lo == n_hi - n_lo;
    let (ni, score) = if same_len {
        (n_lo + (oi - o_lo), 1)
    } else {
        (n_lo..n_hi)
            .map(|j| {
                let (cp, cs) = common_affixes(old_line, new_lines[j].1);
                (j, cp + cs)
            })
            .max_by_key(|&(_, score)| score)
            .unwrap_or((n_lo, 0))
    };
    if score > 0 {
        return new_lines[ni].0 + map_slice(old_line, col, new_lines[ni].1);
    }
    let (os, oe) = (
        old_lines[o_lo].0,
        old_lines[o_hi - 1].0 + old_lines[o_hi - 1].1.len(),
    );
    let (ns, ne) = (
        new_lines[n_lo].0,
        new_lines[n_hi - 1].0 + new_lines[n_hi - 1].1.len(),
    );
    ns + map_slice(&old_mid[os..oe], rel - os, &new_mid[ns..ne])
}

fn lcs_lines(a: &[(usize, &str)], b: &[(usize, &str)]) -> Vec<(usize, usize)> {
    let (n, m, stride) = (a.len(), b.len(), b.len() + 1);
    let mut dp = vec![0u32; (n + 1) * stride];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * stride + j] = if a[i].1 == b[j].1 {
                dp[(i + 1) * stride + j + 1] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].1 == b[j].1 {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn map_slice(old: &str, caret: usize, new: &str) -> usize {
    let (p, s) = common_affixes(old, new);
    if caret < p {
        return caret;
    }
    if caret >= old.len() - s {
        return new.len() - (old.len() - caret);
    }
    let pos = p + ((caret - p) * (new.len() - s - p)) / (old.len() - s - p).max(1);
    new.floor_char_boundary(pos.min(new.len()))
}

fn common_affixes(a: &str, b: &str) -> (usize, usize) {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let p = a.floor_char_boundary(ab.iter().zip(bb).take_while(|(x, y)| x == y).count());
    let mut s = ab[p..]
        .iter()
        .rev()
        .zip(bb[p..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    while s > 0 && (!a.is_char_boundary(a.len() - s) || !b.is_char_boundary(b.len() - s)) {
        s -= 1;
    }
    (p, s)
}
