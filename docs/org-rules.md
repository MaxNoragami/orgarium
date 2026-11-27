# Org rules we follow

Short notes on how Org reads and writes text, where it isn't obvious.
Each is checked against Emacs where it can be.

- **Planning line**: `SCHEDULED:`, `DEADLINE:`, `CLOSED:` on the line right
  after the headline, all on that one line. It is planning only there.
- **Planning order**: a new `CLOSED:` goes first; other items in the order
  they are added. To verify against `org-add-planning-info`.
- **Property drawer**: `:PROPERTIES:` … `:END:` only right under a headline
  (or its planning line), or at the top of the file.
- **Paragraphs**: lines with no blank line between are one paragraph; a
  blank line separates paragraphs. Enter at the end of a paragraph adds one.
- **Emphasis**: `*b*`, `/i/`, `_u_`, `+s+`, `~code~`, `=verbatim=`, with
  Org's border rules (no space inside the delimiters, a non-word or line
  edge outside). A zero-width space separates a delimiter from a letter
  when Org would read them together.
- **Tags**: `:a:b:` at the end of a headline, after whitespace.
- **Lists**: Enter on an empty item leaves the list; a numbered list keeps
  its first number and counts on.
- **Repeaters**: `+1w` shifts once, `++1w` until in the future, `.+1w` from
  today; a done repeating task moves its date and returns to TODO.
