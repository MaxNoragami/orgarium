use gpui::SharedString;

#[derive(Clone, Debug)]
pub struct NoteRef {
    pub title: SharedString,
    pub target: String,
    pub detail: SharedString,
}

fn rank(title: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let (t, q) = (title.to_lowercase(), query.to_lowercase());
    if t.starts_with(&q) {
        return Some(0);
    }
    if t.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&q))
    {
        return Some(1);
    }
    if t.contains(&q) {
        return Some(2);
    }
    let initials: String = t
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| w.chars().next())
        .collect();
    let mut chars = initials.chars();
    q.chars().all(|c| chars.any(|x| x == c)).then_some(3)
}

pub fn matches(notes: &[NoteRef], query: &str) -> Vec<usize> {
    let mut found: Vec<(u8, usize)> = notes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| rank(&n.title, query).map(|r| (r, i)))
        .collect();
    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| notes[a.1].title.cmp(&notes[b.1].title))
    });
    found.into_iter().take(8).map(|(_, i)| i).collect()
}
