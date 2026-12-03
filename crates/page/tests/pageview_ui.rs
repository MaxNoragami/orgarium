//! PageView UI parity: two-part org-modern date pills, overdue/due-today/done tints, custom TODO states, bare link accent, inline code pills, muted revealed syntax, and code language pills.
mod common;
use chrono::{Duration, Local, NaiveDate};
use common::{app, open, put_caret};
use gpui::{Modifiers, px};
use note_page::{chips, style};

fn org_date(d: NaiveDate, time: Option<&str>) -> String {
    let day = d.format("%Y-%m-%d %a");
    match time {
        Some(t) => format!("<{day} {t}>"),
        None => format!("<{day}>"),
    }
}

#[test]
fn date_pills_split_into_two_org_modern_parts_when_timed_or_repeating() {
    let today = Local::now().date_naive();
    let future = org_date(today + Duration::days(5), Some("09:00-10:30 +1w"));
    let plain = org_date(today + Duration::days(6), None);
    let org = format!("* Plan\nSCHEDULED: {future}\nMeet on {plain} and {future}.\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    view.update(cx, |v, _| v.record_text());
    put_caret(&view, cx, org.len());
    let parts = view.read_with(cx, |v, _| v.pill_parts());
    assert_eq!(parts.len(), 3, "planning, plain inline, timed inline");
    let ((head, head_bg), tail) = parts[0];
    let (tail_box, tail_bg) = tail.expect("timed planning pill has inverted tail");
    assert_eq!(head_bg, chips::date().1);
    assert_eq!(tail_bg, chips::date().0);
    assert!(
        (head.right() - tail_box.left()).abs() < px(0.5),
        "seamless seam: {head:?} {tail_box:?}"
    );
    assert_eq!(head.size.height, tail_box.size.height);
    assert!(parts[1].1.is_none(), "date without time is single-part");
    assert!(parts[2].1.is_some(), "timed inline date is two-part");
    let painted = view.read_with(cx, |v, _| v.text_painted().to_vec());
    assert!(
        painted
            .iter()
            .any(|(t, c)| t.contains("09:00") && *c == style::paper()),
        "tail text painted in paper color: {painted:?}"
    );
    // Clicking the inverted tail opens the picker just like clicking the head.
    cx.simulate_click(tail_box.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.is_picking()));
    cx.simulate_keystrokes("escape");
}

#[test]
fn planning_dates_tint_overdue_due_today_closed_and_update_when_marked_done() {
    let today = Local::now().date_naive();
    let past = org_date(today - Duration::days(2), Some("14:00"));
    let now = org_date(today, Some("18:00"));
    let future = org_date(today + Duration::days(3), None);
    let closed = format!(
        "[{} 10:00]",
        (today - Duration::days(1)).format("%Y-%m-%d %a")
    );
    let org = format!(
        "#+TODO: TODO NEXT | DONE CANCELLED\n\
         * TODO Late\nDEADLINE: {past}\n\
         * NEXT Today\nSCHEDULED: {now}\n\
         * TODO Later\nSCHEDULED: {future}\n\
         * CANCELLED Dropped\nCLOSED: {closed} DEADLINE: {past}\n\nEnd.\n"
    );
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    view.update(cx, |v, _| v.record_chips());
    put_caret(&view, cx, org.len());
    let parts = view.read_with(cx, |v, _| v.pill_parts());
    assert_eq!(parts.len(), 5, "{parts:?}");
    // 0: overdue open deadline -> overdue tint + overdue inverted tail
    assert_eq!(parts[0].0.1, chips::overdue().1, "overdue head");
    assert_eq!(parts[0].1.unwrap().1, chips::overdue().0, "overdue tail");
    // 1: due today open scheduled -> due_today tint + due_today inverted tail
    assert_eq!(parts[1].0.1, chips::due_today().1, "due today head");
    assert_eq!(
        parts[1].1.unwrap().1,
        chips::due_today().0,
        "due today tail"
    );
    // 2: future open scheduled -> calm date tint
    assert_eq!(parts[2].0.1, chips::date().1, "future head");
    // 3: CLOSED -> neutral tint
    assert_eq!(parts[3].0.1, chips::neutral().1, "closed head");
    assert_eq!(parts[3].1.unwrap().1, chips::neutral().0, "closed tail");
    // 4: past deadline under CANCELLED (custom done keyword) -> calm date tint, NOT overdue!
    assert_eq!(parts[4].0.1, chips::date().1, "done heading not overdue");
    let painted_chips = view.read_with(cx, |v, _| v.chips_painted().to_vec());
    let cancelled = painted_chips
        .iter()
        .find(|(t, ..)| t.as_ref() == "CANCELLED")
        .expect("CANCELLED chip");
    assert_eq!(
        (cancelled.1, cancelled.2),
        chips::todo("CANCELLED", true),
        "custom done keyword takes done colours"
    );
    // Toggling the first heading from TODO to DONE clears the overdue tint without full reload.
    let late = org.find("Late").unwrap();
    put_caret(&view, cx, late);
    view.update(cx, |v, cx| {
        let now = org_model::Moment {
            date: today,
            time: None,
            until: None,
        };
        v.editor.set_todo(1, Some("DONE"), now);
        cx.notify();
    });
    put_caret(&view, cx, view.read_with(cx, |v, _| v.text().len()));
    let after = view.read_with(cx, |v, _| v.pill_parts());
    // Now block 2 has CLOSED + DEADLINE (both non-overdue!).
    assert_eq!(after[0].0.1, chips::neutral().1, "added CLOSED is neutral");
    assert_eq!(
        after[1].0.1,
        chips::date().1,
        "deadline cleared from overdue once DONE"
    );
}

#[test]
fn bare_links_use_accent_and_inline_code_and_code_lang_get_pills() {
    let org = "See [[https://example.org/docs]] and ~inline~ and =verb=.\n\n#+begin_src rust\nfn main() {}\n#+end_src\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, _| v.record_text());
    put_caret(&view, cx, org.len());
    let painted = view.read_with(cx, |v, _| v.text_painted().to_vec());
    assert!(
        painted
            .iter()
            .any(|(t, c)| t.contains("https://example.org/docs") && *c == style::accent()),
        "closed bare link uses accent: {painted:?}"
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.inline_code_pills()),
        2,
        "~inline~ and =verb= each get an inline code background"
    );
    let lang_at = org.find("rust").unwrap();
    let lang_face = view.read_with(cx, |v, _| v.face_at(lang_at)).unwrap();
    assert_eq!(
        lang_face,
        (style::SANS.to_owned(), px(chips::LABEL)),
        "code block language uses label sans chip face"
    );
    let parts = view.read_with(cx, |v, _| v.pill_parts());
    assert_eq!(parts.len(), 2, "bare link pill + code language pill");
    assert_eq!(parts[1].0.1, style::chip(), "code language pill fill");
}

#[test]
fn revealed_org_syntax_is_muted() {
    let org =
        "* TODO Title :tag:\n- item\nA *bold* and ~code~ word.\n\n#+begin_src sh\nls\n#+end_src\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    view.update(cx, |v, _| v.record_text());
    let has_muted = |cx: &mut gpui::VisualTestContext, needle: &str| {
        let painted = view.read_with(cx, |v, _| v.text_painted().to_vec());
        painted
            .iter()
            .any(|(t, c)| t.contains(needle) && *c == style::muted())
    };
    put_caret(&view, cx, org.find("bold").unwrap());
    assert!(has_muted(cx, "*"), "revealed bold delimiters are muted");
    put_caret(&view, cx, org.find("code").unwrap());
    assert!(has_muted(cx, "~"), "revealed code delimiters are muted");
    put_caret(&view, cx, 0);
    assert!(has_muted(cx, "* TODO"), "revealed heading prefix is muted");
    put_caret(&view, cx, org.find("- item").unwrap());
    assert!(has_muted(cx, "-"), "revealed list marker is muted");
    put_caret(&view, cx, org.find("#+begin_src").unwrap());
    assert!(has_muted(cx, "#+begin_src"), "revealed code fence is muted");
}

#[test]
fn all_pills_share_one_sans_face_and_chip_height_and_ranges_pair_with_en_dash() {
    let org = "#+title: Uniform\n#+date: <2026-12-03 Thu 09:30>\n\n\
               * TODO Plan <2026-12-08 Tue 16:00> :work:\n\
               SCHEDULED: <2026-12-07 Mon 10:00>\n\
               :PROPERTIES:\n:ID: 1\n:END:\n\
               Plain <2026-12-10 Thu>, range <2026-12-12 Sat>--<2026-12-14 Mon>, \
               timed <2026-12-15 Tue 09:00>--<2026-12-16 Wed 17:00>.\n\n\
               #+begin_src rust\nfn f() {}\n#+end_src\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    // chip_boxes[0] is the `date` setting key (row-tall, no box); chip_boxes[1] is `TODO`; chip_boxes[2] is `:work:`.
    let (key, todo, tag) = view.read_with(cx, |v, _| {
        let c = v.chip_boxes();
        (c[0], c[1], c[2])
    });
    assert_eq!(todo.size.height, px(chips::HEIGHT));
    assert_eq!(
        todo.center().y,
        tag.center().y,
        "heading TODO and tag share one optical middle"
    );
    let parts = view.read_with(cx, |v, _| v.pill_parts());
    // Setting date pill is centred on the exact same row middle as its `date` key label.
    let setting_date = view.read_with(cx, |v, _| v.to_page_point(parts[0].0.0.center()));
    assert!(
        (setting_date.y - key.center().y).abs() < px(0.5),
        "setting date pill aligns with its key: {setting_date:?} vs {:?}",
        key.center()
    );
    // Heading inline date pill aligns with TODO and tag on the heading's optical middle.
    let heading_date = view.read_with(cx, |v, _| v.to_page_point(parts[1].0.0.center()));
    assert!(
        (heading_date.y - todo.center().y).abs() < px(0.5),
        "heading date pill aligns with TODO: {heading_date:?} vs {:?}",
        todo.center()
    );
    // setting date + heading date + planning + props + plain + 2 range segs + 2 timed range segs + code lang = 10 segments
    assert_eq!(parts.len(), 10, "{parts:?}");
    for ((head, _), tail) in &parts {
        assert_eq!(
            head.size.height, todo.size.height,
            "every pill matches chip height ({:?}): {head:?}",
            todo.size.height
        );
        if let Some((t, _)) = tail {
            assert_eq!(t.size.height, todo.size.height);
        }
    }
    // Check both timed range segments carry inverted tails.
    assert!(parts[7].1.is_some() && parts[8].1.is_some());
    // Every date pill and property pill uses Noto Sans 12 px, even inline in prose and in settings.
    for needle in [
        "2026-12-03",
        "2026-12-08",
        "2026-12-07",
        ":PROPERTIES:",
        "2026-12-10",
        "2026-12-12",
        "2026-12-15",
        "rust",
    ] {
        let at = org.find(needle).unwrap();
        let face = view.read_with(cx, |v, _| v.face_at(at)).unwrap();
        assert_eq!(face, (style::SANS.to_owned(), px(chips::LABEL)), "{needle}");
    }
    // No unicode arrow in shown text for multi-day ranges.
    let body = view.read_with(cx, |v, _| v.shown_at(org.find("Plain").unwrap()));
    assert!(!body.contains('→'), "no unicode arrow: {body:?}");
    assert!(body.contains(" – "), "en-dash separator: {body:?}");
    // Clicking the second half of a multi-day range still opens the picker.
    cx.simulate_click(parts[6].0.0.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.is_picking()));
    cx.simulate_keystrokes("escape");
}

#[test]
fn clicking_decorations_while_scrolled_away_from_the_caret_keeps_scroll() {
    let mut org = String::from("Top line where the caret stays.\n\n");
    for n in 0..80 {
        org.push_str(&format!("Filler line {n}.\n\n"));
    }
    org.push_str("* TODO Bottom task\n- [ ] Check me\nDate <2026-12-10 Thu>\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, 0);
    // Scroll down to the bottom section while the caret remains at offset 0.
    view.update(cx, |v, cx| v.scroll_to(px(10_000.), cx));
    cx.run_until_parked();
    let scrolled = view.read_with(cx, |v, _| v.scrolled());
    assert!(
        scrolled > px(1000.),
        "scrolled far below caret: {scrolled:?}"
    );
    // 1. Toggle checkbox by click -> text changes, scroll stays.
    let check_at = org.find("- [ ] Check me").unwrap();
    let check_pt = view.read_with(cx, |v, _| v.margin_marker(check_at).unwrap().1);
    cx.simulate_click(check_pt, Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.text().contains("- [X] Check me")));
    assert_eq!(
        view.read_with(cx, |v, _| v.scrolled()),
        scrolled,
        "checkbox click must not jump back to caret"
    );
    // 2. Pick DONE from the TODO chip menu -> text changes, scroll stays.
    let heading_block = view.read_with(cx, |v, _| {
        let at = v.text().find("* TODO Bottom task").unwrap();
        v.editor.note.block_at(at).unwrap()
    });
    let todo_pt = view.read_with(cx, |v, _| v.chip_point(heading_block, 0).unwrap());
    cx.simulate_click(todo_pt, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.text().contains("* DONE Bottom task")));
    assert!(
        (view.read_with(cx, |v, _| v.scrolled()) - scrolled).abs() < px(40.),
        "TODO menu click must not jump back to caret"
    );
    // 3. Edit date pill via picker -> scroll stays.
    let pill_pt = view.read_with(cx, |v, _| v.pills_drawn().last().unwrap().center());
    cx.simulate_click(pill_pt, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("right enter");
    cx.run_until_parked();
    assert!(
        (view.read_with(cx, |v, _| v.scrolled()) - scrolled).abs() < px(40.),
        "date picker edit must not jump back to caret"
    );
    // 4. Typing on the keyboard DOES bring the off-screen caret back into view.
    cx.simulate_input("A");
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| v.scrolled()) < px(100.),
        "typing at the caret scrolls back to it"
    );
}

#[test]
fn inline_date_pills_sit_on_row_middle_and_code_and_links_hug_ink() {
    let org = "Meet <2026-12-05 Sat 15:30> inside.\n\nSee [[https://example.org/docs]] and ~code~ and =verb=.\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let rows = view.read_with(cx, |v, _| v.rows());
    let parts = view.read_with(cx, |v, _| v.pill_parts());
    // Inline timed date pill (row 0) sits centred on the row's vertical middle, not sagging below it.
    let (date_top, date_h) = rows[0];
    let date_mid = date_top + date_h / 2.;
    let pill_center = view.read_with(cx, |v, _| v.to_page_point(parts[0].0.0.center()));
    assert!(
        (pill_center.y - date_mid).abs() < px(0.5),
        "inline date pill must sit on row middle ({date_mid:?}), got {:?}",
        pill_center.y
    );
    // Bare link pill and inline code boxes (row 2) hug glyph ink tightly with balanced padding.
    let (code_top, code_h) = rows[2];
    let link_win = parts[1].0.0;
    let link_top = view
        .read_with(cx, |v, _| v.to_page_point(link_win.origin))
        .y;
    let link_bottom = link_top + link_win.size.height;
    assert!(
        link_top > code_top + px(3.) && link_bottom < code_top + code_h - px(1.),
        "bare link pill hugs body ink inside row {code_top:?}..{:?}: {link_top:?}..{link_bottom:?}",
        code_top + code_h
    );
    let code_boxes = view.read_with(cx, |v, _| v.inline_code_boxes());
    assert_eq!(code_boxes.len(), 2);
    for b in code_boxes {
        assert!(
            b.size.height < px(chips::HEIGHT),
            "inline code box hugs mono ink tighter than chip height: {b:?}"
        );
        assert!(
            b.top() > code_top + px(4.5) && b.bottom() < code_top + code_h - px(1.5),
            "inline code box avoids excess top headroom: {b:?} in {code_top:?}..{:?}",
            code_top + code_h
        );
    }
}

#[test]
fn editing_todo_setting_updates_done_chips_and_planning_overdue_tint() {
    let today = Local::now().date_naive();
    let past = org_date(today - Duration::days(3), Some("10:00"));
    let org = format!("#+TODO: TODO HOLD | DONE\n* HOLD Wait\nDEADLINE: {past}\n\nEnd.\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    view.update(cx, |v, _| v.record_chips());
    put_caret(&view, cx, org.len());
    // HOLD is active: chip uses active colours and past deadline is overdue.
    let before_parts = view.read_with(cx, |v, _| v.pill_parts());
    assert_eq!(before_parts[0].0.1, chips::overdue().1);
    let before_hold = view
        .read_with(cx, |v, _| v.chips_painted().to_vec())
        .into_iter()
        .find(|(t, ..)| t.as_ref() == "HOLD")
        .expect("HOLD chip");
    assert_eq!((before_hold.1, before_hold.2), chips::todo("HOLD", false));
    // Move HOLD past the pipe in #+TODO: without reopening the page.
    let from = org.find("TODO HOLD | DONE").unwrap();
    let to = from + "TODO HOLD | DONE".len();
    view.update(cx, |v, cx| {
        v.editor.sel = org_text::Selection {
            anchor: from,
            head: to,
        };
        cx.notify();
    });
    cx.simulate_input("TODO | DONE HOLD");
    cx.run_until_parked();
    put_caret(&view, cx, view.read_with(cx, |v, _| v.text().len()));
    let after_parts = view.read_with(cx, |v, _| v.pill_parts());
    assert_eq!(
        after_parts[0].0.1,
        chips::date().1,
        "moving HOLD to done clears overdue tint on following planning line"
    );
    let after_hold = view
        .read_with(cx, |v, _| v.chips_painted().to_vec())
        .into_iter()
        .find(|(t, ..)| t.as_ref() == "HOLD")
        .expect("HOLD chip after edit");
    assert_eq!((after_hold.1, after_hold.2), chips::todo("HOLD", true));
}
