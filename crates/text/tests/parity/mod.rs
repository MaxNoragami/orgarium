//! The cases, each command against the text Org's own command writes.
pub mod commands;
pub mod cookies;
pub mod repeat;

/// A case: the commands one after another, the text, the text the caret starts at, and each command's status, `ok` or `error`.
pub type Case = (&'static str, String, &'static str, String);

pub fn case(commands: &'static str, text: &str, at: &'static str, status: &str) -> Case {
    (commands, text.to_owned(), at, status.to_owned())
}

/// A case whose every command succeeds.
pub fn ok(commands: &'static str, text: &str, at: &'static str) -> Case {
    let steps = commands.split(' ').count();
    case(commands, text, at, &vec!["ok"; steps].join(" "))
}

/// Org's `org-tags-column` of -77: a headline with tags that end at column 77, as `string-width` counts.
pub fn aligned(head: &str, tags: &str) -> String {
    let pad = 77usize
        .saturating_sub(org_syntax::width(head) + tags.len())
        .max(1);
    format!("{head}{}{tags}", " ".repeat(pad))
}
