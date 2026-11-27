//! Block parser: splits Org source into a flat list of blocks.
use crate::lines::*;
use org_model::*;

pub struct Context {
    pub todo: Vec<String>,
    pub top_level: bool,
}

#[derive(Clone, Copy)]
struct Place {
    after_heading: bool,
    properties: bool,
}

impl Context {
    /// TODO keywords: `TODO`/`DONE` plus any `#+TODO:` style lines.
    pub fn scan(src: &str) -> Self {
        let mut todo: Vec<String> = Vec::new();
        for line in src.lines() {
            let Some((key, _, value)) = keyword(line.trim_start()) else {
                continue;
            };
            if ["todo", "seq_todo", "typ_todo"].contains(&key.to_ascii_lowercase().as_str()) {
                let words = value.split_whitespace().filter(|w| *w != "|");
                todo.extend(words.map(|w| w.split('(').next().unwrap_or(w).to_owned()));
            }
        }
        if todo.is_empty() {
            todo = vec!["TODO".into(), "DONE".into()];
        }
        Self {
            todo,
            top_level: true,
        }
    }
}

pub fn blocks(lines: &[&str], cx: &Context) -> Document {
    let mut doc = Document {
        final_newline: true,
        ..Document::default()
    };
    let mut i = 0;
    while i < lines.len() && blank(lines[i]) {
        doc.leading.push_str(lines[i]);
        i += 1;
    }
    while i < lines.len() {
        if let Some(end) = container_end(lines, i) {
            // Quote, center and special blocks become fences around
            // ordinary blocks, so their content is edited in place.
            let inner = Context {
                todo: cx.todo.clone(),
                top_level: false,
            };
            let body = blocks(&lines[i + 1..end], &inner);
            doc.blocks.push(Block {
                kind: BlockKind::Begin(Fence::new(content(lines[i]))),
                source: Some(lines[i].to_owned()),
                trailing: body.leading,
            });
            doc.blocks.extend(body.blocks);
            let mut trailing = String::new();
            i = end + 1;
            while i < lines.len() && blank(lines[i]) {
                trailing.push_str(lines[i]);
                i += 1;
            }
            doc.blocks.push(Block {
                kind: BlockKind::End(Fence::new(content(lines[end]))),
                source: Some(lines[end].to_owned()),
                trailing,
            });
            continue;
        }
        let last = doc.blocks.last();
        let tight = last.is_some_and(|b| b.trailing.is_empty());
        let after_heading = tight && last.is_some_and(|b| matches!(b.kind, BlockKind::Heading(_)));
        let after_planning = tight
            && last.is_some_and(|b| matches!(b.kind, BlockKind::Planning(_)))
            && doc.blocks.len() >= 2
            && matches!(doc.blocks[doc.blocks.len() - 2].kind, BlockKind::Heading(_));
        // Org reads properties right after a heading (and its planning
        // line) or at the top of the file, before anything but comments.
        let top = cx.top_level
            && doc.blocks.iter().all(
                |b| matches!(&b.kind, BlockKind::Literal(l) if l.kind == LiteralKind::Comment),
            );
        let place = Place {
            after_heading,
            properties: after_heading || after_planning || top,
        };
        let (kind, used) = element(lines, i, place, cx);
        let source = lines[i..i + used].concat();
        i += used;
        let mut trailing = String::new();
        while i < lines.len() && blank(lines[i]) {
            trailing.push_str(lines[i]);
            i += 1;
        }
        doc.blocks.push(Block {
            kind,
            source: Some(source),
            trailing,
        });
    }
    doc
}

const VERBATIM: [&str; 5] = ["src", "example", "export", "comment", "verse"];

/// Closing line of a quote, center or special block opened at line `i`.
fn container_end(lines: &[&str], i: usize) -> Option<usize> {
    let (_, rest) = split_indent(lines[i]);
    let lower = rest.to_ascii_lowercase();
    let name = lower
        .strip_prefix("#+begin_")?
        .split_whitespace()
        .next()?
        .to_owned();
    if VERBATIM.contains(&name.as_str()) {
        return None;
    }
    let close = format!("#+end_{name}");
    find(lines, i + 1, |l| l.trim_end().eq_ignore_ascii_case(&close))
}

fn literal(kind: LiteralKind, lines: &[&str]) -> BlockKind {
    BlockKind::Literal(Literal {
        kind,
        text: lines.concat(),
    })
}

fn run(lines: &[&str], i: usize, test: impl Fn(&str) -> bool) -> usize {
    lines[i..]
        .iter()
        .take_while(|l| test(split_indent(l).1))
        .count()
}

fn element(lines: &[&str], i: usize, place: Place, cx: &Context) -> (BlockKind, usize) {
    let line = content(lines[i]);
    let (indent, rest) = split_indent(line);
    if let Some(level) = heading(line) {
        return (BlockKind::Heading(heading_block(line, level, cx)), 1);
    }
    if place.after_heading
        && let Some(p) = planning(indent, rest)
    {
        return (BlockKind::Planning(p), 1);
    }
    if let Some(found) = drawer(lines, i, place.properties) {
        return found;
    }
    let lower = rest.to_ascii_lowercase();
    if lower.starts_with("#+begin:")
        && let Some(end) = find(lines, i + 1, |l| {
            l.to_ascii_lowercase().starts_with("#+end:")
        })
    {
        return (literal(LiteralKind::Dynamic, &lines[i..=end]), end - i + 1);
    }
    if let Some(name) = lower.strip_prefix("#+begin_") {
        let name = name.split_whitespace().next().unwrap_or("").to_owned();
        let close = format!("#+end_{name}");
        let end = find(lines, i + 1, |l| l.trim_end().eq_ignore_ascii_case(&close));
        if let Some(end) = end.filter(|_| VERBATIM.contains(&name.as_str())) {
            let v = Verbatim {
                open: line.to_owned(),
                body: Rich::plain(
                    lines[i + 1..end]
                        .concat()
                        .strip_suffix('\n')
                        .unwrap_or_default(),
                ),
                close: content(lines[end]).to_owned(),
            };
            return (BlockKind::Verbatim(v), end - i + 1);
        }
    }
    if let Some((key, gap, value)) = keyword(rest) {
        if key.eq_ignore_ascii_case("title") {
            let title = Title {
                indent: indent.into(),
                key: key.into(),
                gap: gap.into(),
                text: crate::inline::parse(value),
            };
            return (BlockKind::Title(title), 1);
        }
        let kw = Keyword {
            indent: indent.into(),
            key: key.into(),
            gap: gap.into(),
            value: Rich::plain(value),
        };
        return (BlockKind::Keyword(kw), 1);
    }
    if comment(rest) {
        let n = run(lines, i, comment);
        return (literal(LiteralKind::Comment, &lines[i..i + n]), n);
    }
    if let Some(name) = rest
        .strip_prefix("\\begin{")
        .and_then(|r| r.split_once('}'))
    {
        let end_tag = format!("\\end{{{}}}", name.0);
        if let Some(end) = find(lines, i, |l| l.contains(&end_tag)) {
            return (literal(LiteralKind::LatexEnv, &lines[i..=end]), end - i + 1);
        }
    }
    if rest.starts_with('|') {
        return table(lines, i, indent);
    }
    if rule(rest) {
        return (literal(LiteralKind::Rule, &lines[i..=i]), 1);
    }
    if fixed_width(rest) {
        let n = run(lines, i, fixed_width);
        return (literal(LiteralKind::FixedWidth, &lines[i..i + n]), n);
    }
    if rest.starts_with("CLOCK:") {
        return (literal(LiteralKind::Clock, &lines[i..=i]), 1);
    }
    if line.starts_with("%%(") {
        return (literal(LiteralKind::Diary, &lines[i..=i]), 1);
    }
    if let Some(found) = footnote(lines, i) {
        return found;
    }
    if let Some(len) = list_marker(indent, rest) {
        return list_item(lines, i, indent, rest, len);
    }
    paragraph(lines, i)
}

/// Index of the first line at or after `from` whose trimmed text passes
/// `test`, stopping at headings.
fn find(lines: &[&str], from: usize, test: impl Fn(&str) -> bool) -> Option<usize> {
    (from..lines.len())
        .take_while(|&j| j == from || heading(lines[j]).is_none())
        .find(|&j| test(content(lines[j]).trim_start()))
}

fn heading_block(line: &str, level: usize, cx: &Context) -> Heading {
    let mut rest = &line[level + 1..];
    let mut keyword = None;
    let word = rest.split(' ').next().unwrap_or("");
    if cx.todo.iter().any(|k| k == word) {
        keyword = Some(word.to_owned());
        rest = rest[word.len()..]
            .strip_prefix(' ')
            .unwrap_or(&rest[word.len()..]);
    }
    let mut priority = None;
    let b = rest.as_bytes();
    if b.len() >= 4 && &b[..2] == b"[#" && b[3] == b']' && (b.len() == 4 || b[4] == b' ') {
        priority = Some(b[2] as char);
        rest = rest.get(5..).unwrap_or("");
    }
    let trimmed = rest.trim_end();
    let tail = rest[trimmed.len()..].to_owned();
    let start = trimmed.rfind([' ', '\t']).map_or(0, |k| k + 1);
    let token = &trimmed[start..];
    let is_tags = token.len() > 2
        && token.starts_with(':')
        && token.ends_with(':')
        && token[1..token.len() - 1]
            .split(':')
            .all(|t| !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || "_@#%".contains(c)));
    let (title, tags, tags_gap) = if is_tags {
        let before = &trimmed[..start];
        let title = before.trim_end();
        let tags = token[1..token.len() - 1]
            .split(':')
            .map(String::from)
            .collect();
        (title, tags, before[title.len()..].to_owned())
    } else {
        (trimmed, Vec::new(), String::new())
    };
    Heading {
        level,
        keyword,
        priority,
        title: crate::inline::parse(title),
        tags,
        tags_gap,
        tail,
    }
}

fn planning(indent: &str, rest: &str) -> Option<Planning> {
    let mut items = Vec::new();
    let mut s = rest;
    loop {
        let trimmed = s.trim_start();
        if trimmed.is_empty() {
            break;
        }
        let (kind, after) = [
            ("SCHEDULED:", PlanningKind::Scheduled),
            ("DEADLINE:", PlanningKind::Deadline),
            ("CLOSED:", PlanningKind::Closed),
        ]
        .into_iter()
        .find_map(|(p, k)| trimmed.strip_prefix(p).map(|a| (k, a)))?;
        let at = after.trim_start();
        let (stamp, len) = crate::time::parse(at)?;
        items.push(PlanningItem {
            kind,
            stamp,
            source: Some(at[..len].to_owned()),
        });
        s = &at[len..];
    }
    let body = rest.trim_end();
    (!items.is_empty()).then(|| Planning {
        indent: indent.into(),
        items,
        tail: rest[body.len()..].into(),
    })
}

fn drawer(lines: &[&str], i: usize, properties_here: bool) -> Option<(BlockKind, usize)> {
    let (indent, rest) = split_indent(lines[i]);
    let name = drawer_name(rest)?;
    let end = (i + 1..lines.len())
        .take_while(|&j| heading(lines[j]).is_none())
        .find(|&j| drawer_end(lines[j]))?;
    let body_lines = &lines[i + 1..end];
    let props = (properties_here && name.eq_ignore_ascii_case("properties")).then(|| {
        body_lines
            .iter()
            .map(|l| {
                let (ind, r) = split_indent(l);
                let inner = r.strip_prefix(':')?;
                let colon = inner.find(':')?;
                let value_part = &inner[colon + 1..];
                let value = value_part.trim_start_matches([' ', '\t']);
                (ind == indent && colon > 0).then(|| Property {
                    key: inner[..colon].into(),
                    gap: value_part[..value_part.len() - value.len()].into(),
                    value: value.into(),
                })
            })
            .collect::<Option<Vec<_>>>()
    });
    let body = match props.flatten() {
        Some(p) => DrawerBody::Properties(p),
        None => DrawerBody::Lines(body_lines.concat()),
    };
    let d = Drawer {
        indent: indent.into(),
        name: name.into(),
        body,
        close: content(lines[end]).into(),
    };
    Some((BlockKind::Drawer(d), end - i + 1))
}

fn table(lines: &[&str], i: usize, indent: &str) -> (BlockKind, usize) {
    let rows = run(lines, i, |r| r.starts_with('|'));
    let formulas = lines[i + rows..]
        .iter()
        .take_while(|l| {
            split_indent(l)
                .1
                .to_ascii_lowercase()
                .starts_with("#+tblfm:")
        })
        .map(|l| content(l).to_owned())
        .collect::<Vec<_>>();
    let t = Table {
        indent: indent.into(),
        rows: lines[i..i + rows]
            .iter()
            .map(|l| crate::table::parse_row(content(l)))
            .collect(),
        formulas,
    };
    let used = rows + t.formulas.len();
    (BlockKind::Table(t), used)
}

/// Common leading whitespace of the given lines.
fn common_indent<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut common: Option<&str> = None;
    for l in lines {
        let (ind, _) = split_indent(l);
        common = Some(match common {
            None => ind,
            Some(c) => {
                let n = c
                    .bytes()
                    .zip(ind.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                &c[..n]
            }
        });
    }
    common.unwrap_or("").to_owned()
}

fn join(first: &str, rest: &[&str], hang: &str) -> String {
    let mut text = first.to_owned();
    for l in rest {
        text.push('\n');
        text.push_str(&content(l)[hang.len()..]);
    }
    text
}

fn list_item(lines: &[&str], i: usize, indent: &str, rest: &str, len: usize) -> (BlockKind, usize) {
    let own = columns(indent);
    let cont = lines[i + 1..]
        .iter()
        .take_while(|l| !starts_element(l) && columns(split_indent(l).0) > own)
        .count();
    let more = &lines[i + 1..i + 1 + cont];
    let hang = common_indent(more.iter().copied());
    let item = ListItem {
        indent: indent.into(),
        marker: rest[..len].into(),
        text: crate::inline::parse(&join(&rest[len..], more, &hang)),
        hang,
    };
    (BlockKind::ListItem(item), cont + 1)
}

/// `[fn:label] text` at column 0, running like a paragraph.
fn footnote(lines: &[&str], i: usize) -> Option<(BlockKind, usize)> {
    let line = content(lines[i]);
    let label_end = line.strip_prefix("[fn:")?.find(']')? + 4;
    let label = &line[4..label_end];
    let valid = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    if label.is_empty() || !label.chars().all(valid) {
        return None;
    }
    let after = &line[label_end + 1..];
    let text = after.trim_start_matches([' ', '\t']);
    let n = 1 + lines[i + 1..]
        .iter()
        .take_while(|l| !starts_element(l))
        .count();
    let more = &lines[i + 1..i + n];
    let hang = common_indent(more.iter().copied());
    let f = Footnote {
        label: label.into(),
        gap: after[..after.len() - text.len()].into(),
        text: crate::inline::parse(&join(text, more, &hang)),
        hang,
    };
    Some((BlockKind::Footnote(f), n))
}

fn paragraph(lines: &[&str], i: usize) -> (BlockKind, usize) {
    let n = 1 + lines[i + 1..]
        .iter()
        .take_while(|l| !starts_element(l))
        .count();
    let all = &lines[i..i + n];
    let indent = common_indent(all.iter().copied());
    let first = &content(all[0])[indent.len()..];
    let p = Paragraph {
        text: crate::inline::parse(&join(first, &all[1..], &indent)),
        indent,
    };
    (BlockKind::Paragraph(p), n)
}
