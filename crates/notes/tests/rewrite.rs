use notebook::{
    LinkTarget, apply_edits, explicit_title, file_target, parse_link, remap_path,
    rewrite_links_edits, sanitize_filename, set_title_edits, stem_matches_title, title,
};
use std::path::{Path, PathBuf};
use testkit::{Rng, cases};

#[test]
fn title_ignores_first_heading_and_falls_back_to_file_stem() {
    let doc = org_syntax::parse("* Just a heading\nBody.\n");
    assert_eq!(explicit_title(&doc), None);
    assert_eq!(title(&doc, Path::new("/n/notes.org")), "notes");

    let doc = org_syntax::parse("#+TITLE: Real title\n* Heading\n");
    assert_eq!(explicit_title(&doc).as_deref(), Some("Real title"));
    assert_eq!(title(&doc, Path::new("/n/notes.org")), "Real title");
}

#[test]
fn set_title_edits_updates_in_place_and_collapses_multi_line_titles() {
    let src = ":PROPERTIES:\n:ID: 1\n:END:\n#+TITLE: Old\n#+author: Ada\n#+title: Extra\n* H\n";
    let edits = set_title_edits(src, "New Title");
    let after = apply_edits(src, &edits);
    assert_eq!(
        after,
        ":PROPERTIES:\n:ID: 1\n:END:\n#+TITLE: New Title\n#+author: Ada\n* H\n"
    );
    assert_eq!(
        explicit_title(&org_syntax::parse(&after)).as_deref(),
        Some("New Title")
    );
}

#[test]
fn set_title_edits_inserts_after_leading_property_drawer_when_missing() {
    let src = ":PROPERTIES:\n:ID: 1\n:END:\n* H\n";
    let after = apply_edits(src, &set_title_edits(src, "Added"));
    assert_eq!(after, ":PROPERTIES:\n:ID: 1\n:END:\n#+title: Added\n* H\n");

    let plain = "* H\n";
    let after = apply_edits(plain, &set_title_edits(plain, "Added"));
    assert_eq!(after, "#+title: Added\n* H\n");
}

#[test]
fn sanitize_and_stem_matching_handle_punctuation_and_reserved_names() {
    assert_eq!(
        sanitize_filename("Q1: Goals / Risks?").as_deref(),
        Some("Q1 Goals Risks")
    );
    assert!(stem_matches_title("Q1 Goals Risks", "Q1: Goals / Risks?"));
    assert!(stem_matches_title("plan", "Plan"));
    assert!(!stem_matches_title("README", "Orgarium"));
    assert_eq!(sanitize_filename("CON").as_deref(), Some("CON_"));
    assert_eq!(sanitize_filename("...").as_deref(), None);
}

#[test]
fn rewrites_incoming_outgoing_and_folder_links_preserving_syntax_and_ignoring_code() {
    let root = Path::new("/nb");
    let src = "\
* See [[file:meetings/plan.org::*Goals][Our *plan*]] and [[meetings/plan.org]]
- Plain file:meetings/plan.org and [[id:keep-me][ID]] and [[https://example.org][web]]
| [[file:meetings/plan.org][in table]] |
#+begin_src org
[[file:meetings/plan.org][code stays untouched]]
#+end_src
# [[file:meetings/plan.org][comment stays untouched]]
";
    let old_note = root.join("index.org");
    let from = root.join("meetings/plan.org");
    let to = root.join("archive/Q1 plan.org");
    let edits = rewrite_links_edits(src, &old_note, &from, &to, None);
    let out = apply_edits(src, &edits);
    assert!(out.contains("[[file:archive/Q1 plan.org::*Goals][Our *plan*]]"));
    assert!(out.contains("[[archive/Q1 plan.org]]"));
    assert!(out.contains("Plain [[file:archive/Q1 plan.org]] and"));
    assert!(out.contains("[[id:keep-me][ID]]"));
    assert!(out.contains("| [[file:archive/Q1 plan.org][in table]] |"));
    assert!(out.contains("[[file:meetings/plan.org][code stays untouched]]"));
    assert!(out.contains("# [[file:meetings/plan.org][comment stays untouched]]"));
}

#[test]
fn moving_a_folder_keeps_internal_sibling_links_untouched_and_updates_boundary_links() {
    let root = Path::new("/nb");
    let old_note = root.join("meetings/a.org");
    let src = "Sibling [[file:b.org][B]] and parent [[file:../index.org][Index]].\n";
    let from = root.join("meetings");
    let to = root.join("archive/2026/calls");
    let edits = rewrite_links_edits(src, &old_note, &from, &to, None);
    assert_eq!(edits.len(), 1, "sibling link must not be touched");
    let out = apply_edits(src, &edits);
    assert_eq!(
        out,
        "Sibling [[file:b.org][B]] and parent [[file:../../../index.org][Index]].\n"
    );
}

#[test]
fn home_relative_links_stay_home_relative() {
    let home = Path::new("/home/ada");
    let old_note = home.join("notes/a.org");
    let src = "See [[file:~/notes/b.org][B]].\n";
    let edits = rewrite_links_edits(
        src,
        &old_note,
        &home.join("notes/b.org"),
        &home.join("notes/sub/c.org"),
        Some(home),
    );
    assert_eq!(
        apply_edits(src, &edits),
        "See [[file:~/notes/sub/c.org][B]].\n"
    );
}

#[test]
fn file_target_uses_forward_slashes_tilde_home_and_strips_verbatim_prefix() {
    let home = Path::new("/home/ada");
    assert_eq!(
        file_target(&home.join("notes").join("plan.org"), Some(home)),
        "file:~/notes/plan.org"
    );
    assert_eq!(
        file_target(Path::new(r"\\?\/home/ada/notes/plan.org"), Some(home)),
        "file:~/notes/plan.org"
    );
    assert_eq!(file_target(home, Some(home)), "file:~");
    assert_eq!(
        file_target(Path::new("/srv/notes/plan.org"), Some(home)),
        "file:/srv/notes/plan.org"
    );
    assert_eq!(
        file_target(Path::new("/srv/notes/plan.org"), None),
        "file:/srv/notes/plan.org"
    );
}

#[test]
fn property_every_rewritten_link_resolves_to_remapped_destination() {
    let dirs = ["", "a", "a/b", "c", "c/d/e"];
    let names = ["one.org", "two.org", "three plan.org", "four.org"];
    let root = PathBuf::from("/vault");
    for seed in 0..cases(60) {
        let mut rng = Rng::new(seed as u64 + 7);
        let mk = |r: &mut Rng| -> PathBuf {
            let d = r.pick(&dirs);
            let n = r.pick(&names);
            if d.is_empty() {
                root.join(n)
            } else {
                root.join(d).join(n)
            }
        };
        let note = mk(&mut rng);
        let target = mk(&mut rng);
        let (from, to) = if rng.one_in(2) {
            (mk(&mut rng), mk(&mut rng))
        } else {
            let d1 = dirs[1 + rng.below(dirs.len() - 1)];
            let d2 = dirs[1 + rng.below(dirs.len() - 1)];
            (root.join(d1), root.join(d2))
        };
        if from == to || to.starts_with(&from) {
            continue;
        }
        let rel = notebook::Index::target(
            &notebook::Note {
                path: target.clone(),
                title: "T".into(),
                titled: false,
                id: None,
                heading: false,
                tags: Vec::new(),
            },
            &note,
        );
        let src = format!("Link [[{rel}][label]].\n");
        let edits = rewrite_links_edits(&src, &note, &from, &to, None);
        let after = apply_edits(&src, &edits);
        let new_note = remap_path(&note, &from, &to).unwrap_or(note.clone());
        let expected_target = remap_path(&target, &from, &to).unwrap_or(target.clone());
        let start = after.find("[[").unwrap() + 2;
        let end = after.find("][").unwrap();
        let new_target_str = &after[start..end];
        assert_eq!(
            parse_link(new_target_str, &new_note),
            Some(LinkTarget::File(expected_target)),
            "seed={seed} from={} to={} note={} target={} after={after:?}",
            from.display(),
            to.display(),
            note.display(),
            target.display(),
        );
    }
}
