//! Org tables, aligned the way `org-table-align` does it.
use org_model::{Cell, Rich, Row, Table};
use unicode_width::UnicodeWidthStr;

pub fn parse_row(line: &str) -> Row {
    let line = row_content(line);
    let body = line.strip_prefix('|').unwrap_or(line);
    if body.starts_with('-') {
        return Row::Rule;
    }
    let body = body.strip_suffix('|').unwrap_or(body);
    Row::Cells(
        body.split('|')
            .map(|cell| {
                let source = cell.trim_matches([' ', '\t']);
                Cell {
                    source: source.to_owned(),
                    text: crate::inline::parse_in(source, crate::inline::Scope::Cell),
                }
            })
            .collect(),
    )
}

fn row_content(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
        .trim_matches([' ', '\t'])
}

/// Count the columns in a separator row made entirely of dashes and plus signs.
pub fn separator_columns(line: &str) -> Option<usize> {
    let mut parts = row_content(line)
        .strip_prefix('|')?
        .strip_suffix('|')?
        .split('+');
    let columns = parts.clone().count();
    parts
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte == b'-'))
        .then_some(columns)
}

/// `org-table-number-regexp`, default value.
fn is_number(s: &str) -> bool {
    let s = s.strip_prefix(['<', '>']).unwrap_or(s);
    if s == "nan" || ["inf", "+inf", "-inf", "uinf"].contains(&s) {
        return true;
    }
    let lead = s
        .find(|c: char| !"-+^.0123456789".contains(c))
        .unwrap_or(s.len());
    let digit_in_lead = s[..lead].bytes().any(|b| b.is_ascii_digit());
    if digit_in_lead {
        let last_digit = s[..lead].rfind(|c: char| c.is_ascii_digit()).unwrap_or(0);
        if s[last_digit + 1..]
            .chars()
            .all(|c| "-+^.0123456789eEdDx()%:".contains(c))
        {
            return true;
        }
    }
    let hex = s.trim_start_matches(['-', '+']);
    if let Some(h) = hex.strip_prefix("0x").or_else(|| hex.strip_prefix("0X")) {
        return !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit() || c == '.');
    }
    if let Some((base, digits)) = hex.split_once('#') {
        return !base.is_empty()
            && base.bytes().all(|b| b.is_ascii_digit())
            && !digits.is_empty()
            && digits
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.');
    }
    false
}

/// Visible width: link targets and hidden emphasis markers don't count,
/// matching Emacs with `org-hide-emphasis-markers` and descriptive links.
fn width(cell: &Rich) -> usize {
    let mut atoms = cell.atoms.iter();
    cell.text
        .split(org_model::ATOM)
        .enumerate()
        .map(|(n, part)| {
            let atom = if n == 0 {
                0
            } else {
                atoms.next().map_or(0, atom_width)
            };
            atom + part.width()
        })
        .sum()
}

fn atom_width(a: &org_model::Atom) -> usize {
    match &a.kind {
        org_model::AtomKind::Link(target) => target.width(),
        _ => a.source.width(),
    }
}

pub fn write(t: &Table, out: &mut String) {
    let cells: Vec<Option<&Vec<Cell>>> = t
        .rows
        .iter()
        .map(|r| match r {
            Row::Rule => None,
            Row::Cells(c) => Some(c),
        })
        .collect();
    let columns = cells
        .iter()
        .flatten()
        .map(|c| c.len())
        .max()
        .unwrap_or(t.rule_columns)
        .max(1);
    let mut widths = vec![1; columns];
    let mut align = vec!['l'; columns];
    for (col, w) in widths.iter_mut().enumerate() {
        let (mut numbers, mut non_empty, mut fixed) = (0, 0, None);
        for row in cells.iter().flatten() {
            let Some(Cell {
                source: text,
                text: rich,
            }) = row.get(col)
            else {
                continue;
            };
            *w = (*w).max(width(rich));
            if fixed.is_some() || text.is_empty() {
                continue;
            }
            if let Some(a) = fixed_alignment(text) {
                fixed = Some(a);
                continue;
            }
            non_empty += 1;
            if is_number(text) {
                numbers += 1;
            }
        }
        align[col] = fixed.unwrap_or(
            if numbers as f64 >= 0.5 * non_empty as f64 && non_empty > 0 {
                'r'
            } else {
                'l'
            },
        );
    }
    for row in &cells {
        out.push_str(&t.indent);
        out.push('|');
        match row {
            None => {
                let dashes: Vec<String> = widths.iter().map(|w| "-".repeat(w + 2)).collect();
                out.push_str(&dashes.join("+"));
            }
            Some(row) => {
                for col in 0..columns {
                    let (text, w) = row
                        .get(col)
                        .map_or((String::new(), 0), |c| (c.source.clone(), width(&c.text)));
                    let pad = widths[col] - w;
                    let field = match align[col] {
                        'r' => format!(" {}{text} ", " ".repeat(pad)),
                        'c' => {
                            let left = pad / 2;
                            format!(" {}{text}{} ", " ".repeat(left), " ".repeat(pad - left))
                        }
                        _ => format!(" {text}{} ", " ".repeat(pad)),
                    };
                    out.push_str(&field);
                    out.push('|');
                }
                out.pop();
            }
        }
        out.push_str("|\n");
    }
    for f in &t.formulas {
        out.push_str(f);
        out.push('\n');
    }
}

fn fixed_alignment(cell: &str) -> Option<char> {
    let inner = cell.strip_prefix('<')?.strip_suffix('>')?;
    let mut chars = inner.chars();
    let a = chars.next().filter(|c| "lrc".contains(*c))?;
    chars.all(|c| c.is_ascii_digit()).then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use org_model::BlockKind;

    fn cell(s: &str) -> Cell {
        Cell {
            source: s.to_owned(),
            text: Rich::plain(s),
        }
    }

    /// A row keeps an empty first cell, and every character that is not padding: non-breaking spaces and carriage returns.
    #[test]
    fn table_rows_keep_their_cells_as_written() {
        let cases = [
            ("|| value |", vec![cell(""), cell("value")]),
            (
                "| \u{a0}x\u{a0} | y\rz |\r\n",
                vec![cell("\u{a0}x\u{a0}"), cell("y\rz")],
            ),
            ("| x\u{a0}", vec![cell("x\u{a0}")]),
        ];
        for (row, cells) in cases {
            assert_eq!(parse_row(row), Row::Cells(cells), "{row:?}");
        }
    }

    #[test]
    fn a_table_with_only_separators_keeps_its_columns() {
        let doc = crate::parse("  |----+--+----|\n  |---|\n");
        let BlockKind::Table(t) = &doc.blocks[0].kind else {
            panic!("a table")
        };
        assert_eq!(crate::align_table(t), "  |---+---+---|\n  |---+---+---|\n");
    }

    #[test]
    fn numbers_follow_org() {
        for n in ["12", "-3.5", "1e10", "50%", "0x1F", "2#101", "12:30", "inf"] {
            assert!(is_number(n), "{n}");
        }
        for n in ["abc", "v1", "", "12a"] {
            assert!(!is_number(n), "{n}");
        }
    }
}
