//! Where a plain link, an inline source block and an inline call start, against what Org reads after a sample of characters from many scripts, recorded in `word_start.txt` by `word_start.el`.
use org_model::MarkKind;
use org_syntax::spans::{Opaque, Span, SpanKind, spans};

/// Whether `spans`, or the spans inside them, hold one at `at` that `kind` accepts.
fn starts(spans: &[Span], at: usize, kind: &dyn Fn(&SpanKind) -> bool) -> bool {
    spans.iter().any(|sp| {
        (sp.range.start == at && kind(&sp.kind))
            || matches!(&sp.kind, SpanKind::Mark { children, .. } if starts(children, at, kind))
    })
}

/// Whether we read an object `kind` accepts right after `c` in `a {c}{tail}`, as the generator asks Org.
fn found(c: char, tail: &str, kind: &dyn Fn(&SpanKind) -> bool) -> bool {
    let s = format!("a {c}{tail}\n");
    starts(&spans(&s), 2 + c.len_utf8(), kind)
}

#[test]
fn objects_start_where_org_sees_a_word_start() {
    let link = |k: &SpanKind| {
        matches!(
            k,
            SpanKind::Mark {
                kind: MarkKind::Url,
                ..
            }
        )
    };
    let source = |k: &SpanKind| *k == SpanKind::Opaque(Opaque::InlineSource);
    let call = |k: &SpanKind| *k == SpanKind::Opaque(Opaque::BabelCall);
    let mut wrong = Vec::new();
    let mut n = 0;
    for line in include_str!("word_start.txt").lines() {
        if line.starts_with(";;") {
            continue;
        }
        let mut f = line.split(' ');
        let code = u32::from_str_radix(f.next().unwrap(), 16).unwrap();
        let c = char::from_u32(code).unwrap();
        let org: Vec<bool> = f.map(|v| v == "1").collect();
        let ours = [
            found(c, "http://x", &link),
            found(c, "src_sh{*b*}", &source),
            found(c, "call_f(x)", &call),
        ];
        if org != ours {
            wrong.push(format!("U+{code:04X} {c:?}: Org {org:?}, ours {ours:?}"));
        }
        n += 1;
    }
    assert!(n > 3000, "{n} characters in the sample");
    assert!(
        wrong.is_empty(),
        "{} of {n}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
