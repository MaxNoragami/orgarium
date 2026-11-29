# Working on this repo

A native GPUI notes app on plain Org files.

Read first, in order:

1. `SPEC.md`: what we build, the architecture, Org parity, UI rules, known gaps.
2. `docs/roadmap.md`: where the work stands, what comes next, open decisions.
3. `docs/development.md`: setup, commands, conventions, tests.
4. `docs/editing.md`, `docs/rendering.md`, `docs/org-rules.md`: the rules the code follows.

`make check` passes before every commit. Every block must be reachable by arrows and mouse,
editable and deletable. A new kind of block is a new decoration, never new caret code.
