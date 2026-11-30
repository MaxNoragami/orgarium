//! Checks against Emacs: the same elements and inline objects as `org-element`, and tables as `org-table-align` aligns them.
use crate::{element, exceptions};
use std::path::{Path, PathBuf};
use testkit::Check;
use testkit::emacs::Emacs;

/// Documents Emacs gets at once.
const BATCH: usize = 1000;

pub fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/checks")
        .join(name)
}

/// We read the same elements and inline objects in a document as Emacs.
pub struct SameAsEmacs(pub Emacs);

impl Check for SameAsEmacs {
    fn failures(&mut self, docs: &[&str]) -> Vec<Option<String>> {
        let mut failures = compare_elements(&self.0, docs);
        if std::env::var_os("ORG_RAW").is_some() {
            return failures;
        }
        let retry: Vec<_> = docs
            .iter()
            .enumerate()
            .filter(|(i, _)| failures[*i].is_some())
            .filter_map(|(i, &doc)| {
                let normalized = exceptions::normalize(doc);
                (normalized != doc).then_some((i, normalized))
            })
            .collect();
        if retry.is_empty() {
            return failures;
        }
        let docs: Vec<&str> = retry.iter().map(|(_, s)| s.as_str()).collect();
        let mut explained = 0;
        for ((i, _), failure) in retry.iter().zip(compare_elements(&self.0, &docs)) {
            if failure.is_none() {
                failures[*i] = None;
                explained += 1;
            }
        }
        if explained > 0 {
            eprintln!(
                "org-element: {explained} differences require the named exceptions (set ORG_RAW=1 to inspect)"
            );
        }
        failures
    }

    fn batch(&self) -> usize {
        BATCH
    }

    fn shrink_by_default(&self) -> bool {
        false
    }
}

fn compare_elements(emacs: &Emacs, docs: &[&str]) -> Vec<Option<String>> {
    let (_, theirs) = emacs.run(&script("element.el"), docs);
    docs.iter()
        .zip(theirs)
        .map(|(doc, theirs)| differ(&element::ours(doc), &theirs))
        .collect()
}

/// Where `ours` and `theirs` part, with a few lines around it, or `None` when they agree.
fn differ(ours: &str, theirs: &str) -> Option<String> {
    fn elements(s: &str) -> Vec<&str> {
        s.lines()
            .filter(|line| !line.starts_with("TEXT\t"))
            .collect()
    }
    let (a, b) = (elements(ours), elements(theirs));
    if a == b {
        return None;
    }
    let at = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let around = |l: &[&str]| l[at.saturating_sub(1)..(at + 3).min(l.len())].join(" | ");
    Some(format!(
        "line {at} differs\n  emacs: {}\n  ours:  {}",
        around(&b),
        around(&a)
    ))
}

/// Every table in a document, written from its structure, is aligned as `org-table-align` aligns it.
pub struct AlignedAsEmacs(pub Emacs);

impl Check for AlignedAsEmacs {
    fn failures(&mut self, docs: &[&str]) -> Vec<Option<String>> {
        let tables: Vec<Vec<(String, String)>> = docs.iter().map(|d| tables(d)).collect();
        let emacs_input: Vec<String> = tables
            .iter()
            .flatten()
            .map(|(source, _)| source.replace("\r\n", "\n"))
            .collect();
        let sources: Vec<&str> = emacs_input.iter().map(String::as_str).collect();
        let (_, mut theirs) = self.0.run(&script("align.el"), &sources);
        theirs.reverse();
        tables
            .into_iter()
            .map(|doc| {
                let mut why = None;
                for (source, ours) in doc {
                    let emacs = theirs.pop().expect("one alignment per table");
                    if why.is_none() && !same_alignment(&source, &ours, &emacs) {
                        why = Some(format!(
                            "table {source:?}\n  emacs: {emacs:?}\n  ours:  {ours:?}"
                        ));
                    }
                }
                why
            })
            .collect()
    }

    fn batch(&self) -> usize {
        BATCH
    }

    fn shrink_by_default(&self) -> bool {
        false
    }
}

/// Compare corresponding lines, allowing only the documented alignment differences.
fn same_alignment(source: &str, ours: &str, emacs: &str) -> bool {
    if ours == emacs {
        return true;
    }
    let unusual_width = source
        .lines()
        .any(|line| line.contains(['\t', '\r', '\u{200b}', '\u{feff}']) || crowded_marks(line));
    let has_cells = source.lines().any(|line| {
        let line = line.trim();
        line.starts_with('|') && line != "|" && !line.starts_with("|-")
    });
    let mut ours = ours.lines();
    let mut emacs = emacs.lines();
    source.lines().all(|line| {
        let (Some(ours), Some(emacs)) = (ours.next(), emacs.next()) else {
            return false;
        };
        if ours == emacs {
            return true;
        }
        let line = line.trim();
        let (ours, emacs) = (ours.trim(), emacs.trim());
        let blank_row = |row: &str| {
            row == "|"
                || row.len() >= 2
                    && row.starts_with('|')
                    && row.ends_with('|')
                    && row[1..row.len() - 1].chars().all(|c| c == ' ' || c == '|')
        };
        if blank_row(line) && blank_row(ours) && blank_row(emacs) {
            return true;
        }
        let ours_rule = org_syntax::separator_columns(ours);
        let emacs_rule = org_syntax::separator_columns(emacs);
        if line.starts_with("|-") && org_syntax::separator_columns(line).is_none() {
            return ours_rule.is_some() && (emacs_rule.is_some() || (!has_cells && emacs == "||"));
        }
        unusual_width
            && match (ours_rule, emacs_rule) {
                (Some(a), Some(b)) => a == b,
                (None, None) => same_cell_text(ours, emacs),
                _ => false,
            }
    }) && ours.next().is_none()
        && emacs.next().is_none()
}

/// Whether a cell holds one emphasis character three or more times, as `~m ~t~`, where Org's display and its parser disagree on what is hidden.
fn crowded_marks(line: &str) -> bool {
    line.split('|').any(|cell| {
        ['*', '/', '_', '+', '~', '=']
            .iter()
            .any(|&m| cell.matches(m).count() >= 3)
    })
}

fn same_cell_text(ours: &str, emacs: &str) -> bool {
    fn cells(row: &str) -> Option<impl Iterator<Item = &str>> {
        let body = row.strip_prefix('|')?.strip_suffix('|')?;
        Some(body.split('|').map(|cell| cell.trim_matches([' ', '\t'])))
    }
    match (cells(ours), cells(emacs)) {
        (Some(ours), Some(emacs)) => ours.eq(emacs),
        _ => false,
    }
}

/// Each table in `doc`: its source and its alignment with existing cell spellings retained.
fn tables(doc: &str) -> Vec<(String, String)> {
    org_syntax::parse(doc)
        .blocks
        .into_iter()
        .filter(|b| matches!(b.kind, org_model::BlockKind::Table(_)))
        .map(|b| {
            let org_model::BlockKind::Table(t) = &b.kind else {
                unreachable!("filtered to tables")
            };
            (b.source.clone(), org_syntax::align_table(t))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligning_retains_the_spelling_of_dates_in_cells() {
        let date = "<2026-11-30>--<2026-12-01>";
        let aligned = tables(&format!("| x |{date}|\n"));
        assert_eq!(aligned[0].1, format!("| x | {date} |\n"));
    }

    #[test]
    fn padding_exceptions_do_not_hide_changes_to_cells_or_valid_separators() {
        let source = "|\ta| b |\n";
        assert!(same_alignment(source, "| a  | b |\n", "| a | b |\n"));
        assert!(!same_alignment(source, "| a |\n", "| a | b |\n"));
        assert!(!same_alignment("|---+---|\n", "|---|\n", "|---+---|\n"));
    }

    #[test]
    fn a_bare_row_may_be_padded_differently_but_stays_empty() {
        let source = "|\n| ~s~ |\n";
        assert!(same_alignment(
            source,
            "|   |\n| ~s~ |\n",
            "|     |\n| ~s~ |\n"
        ));
        assert!(!same_alignment(
            source,
            "| x |\n| ~s~ |\n",
            "|     |\n| ~s~ |\n"
        ));
        let empty_cell = "||\n| ~m ~t~ |\n";
        assert!(same_alignment(
            empty_cell,
            "|      |\n| ~m ~t~ |\n",
            "|     |\n| ~m ~t~ |\n"
        ));
    }

    #[test]
    fn crowded_marks_may_change_padding_but_not_cell_text() {
        let source = "|~\n| ~m ~t~\n";
        assert!(same_alignment(
            source,
            "| ~      |\n| ~m ~t~ |\n",
            "| ~     |\n| ~m ~t~ |\n"
        ));
        assert!(!same_alignment(
            source,
            "| ~      |\n| ~m t~ |\n",
            "| ~     |\n| ~m ~t~ |\n"
        ));
    }

    #[test]
    fn carriage_return_width_can_differ_but_the_cell_must_keep_it() {
        let source = "| x | a\rb |\n";
        let emacs = "| x | a\rb  |\n";
        assert!(same_alignment(source, "| x | a\rb |\n", emacs));
        assert!(!same_alignment(source, "| x | ab |\n", emacs));
    }

    #[test]
    fn alignment_removes_only_one_line_ending() {
        let source = "| x\r\r\n";
        let aligned = tables(source);
        assert_eq!(aligned, [(source.into(), "| x\r |\n".into())]);
    }
}
