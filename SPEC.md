# Folio spec

A native notes app. Notion-style editing, Org files as storage, Emacs-style agenda.

Design principle: Org mode with a real graphical UI. Every Org construct gets a direct-manipulation control (chips, pickers, toggles, pills, collapsible panels) in a Notion-like page, with the plain Org text underneath.

## Ground truth: ~/notes

| Feature | Count | Where |
|---|---|---|
| Headings (depth up to 10) | 1327 | everywhere |
| Bullets / numbered items | 1951 / 235 | everywhere |
| `[[id:…]]` links, `:ID:` drawers | 466 / 148 | zettel (org-roam style) |
| `#+title` / `#+filetags` | 149 / 111 | every zettel |
| Inline / display math | 339 / 120 | cde, networks, lfa |
| `\begin{align}` with `\label` | 21 | lfa |
| Table rows | 326 | philosophy, db |
| Source blocks (sql, go, java, kt, sh) | 75 | db, oop |
| Quotes, incl. `[!info]` callouts | 69 | oop, db, philosophy |
| Active timestamps with time range + repeater | 75 | uni_sem*, outlook.org |
| DEADLINE / SCHEDULED / CLOSED | 23 / 10 / 32 | uni_sem* |
| TODO / DONE, priorities A–C, heading tags | 62 / 20 / 56 | uni_sem* |
| Dynamic block `#+begin: dir-view` | 5 | topic indexes |
| Images via `file:` + `#+attr_org` | 6 | db |

Test corpus: copies of `archive/uni_sem{3,4,5}.org`, `zettel/{oop,db,philosophy,lfa}/`, `calendar/outlook.org`.

## Storage

- Org is the file format. A document tree is the editing model.
- Lossless: unchanged blocks are written back byte-for-byte. Unknown syntax is an opaque block, editable as source in place.
- Two notebook kinds, one engine:
  - Folder: any directory of `.org` files, edited in place (`~/notes`, git stays in charge). SQLite index in the cache dir.
  - Archive: `.folio` ZIP with Org notes, `.excalidraw` boards, assets, and the SQLite index inside.
- Index: titles, IDs, links, dates, tags.
- Autosave on idle. Single-writer lock per notebook. Reopens the last notebook and note.
- Formats behind a trait. Markdown slots in later as a second format.

## Architecture: the text is the document

Details: `docs/editing.md`, `docs/rendering.md`, `docs/org-rules.md`. Code carries short doc comments only; rules and reasons live in those files.


The note's Org text is the only document. The editor edits text; the page draws that text, replacing ranges of it with UI. Nothing is stored that isn't in the text, so saving is writing the text, and every edit, of any kind, is a text edit.

- **Caret and selection** are byte offsets in the note's text. Left/Right walk the text (stepping over concealed ranges as below); Up/Down move between rows as drawn; a click lands on a text offset or on a widget.
- **Structure** is read from the text after each edit (the changed blocks, with the lines around them that decide what they are): the same parser that reads files.
- **Decorations** turn ranges of text into what is shown. Each declares what it shows, how the caret treats it, and what a click does:
  - *Style*: the range drawn in a face (emphasis, headings, code).
  - *Conceal, revealed at the caret*: the range hidden while the caret is away and shown as text when it is in or beside it: emphasis delimiters, heading stars, a setting's `#+key:`, a code block's `#+begin_src` line, link targets.
  - *Inline widget, atomic*: the range drawn as a chip or pill (TODO, priority, tags, dates, math). The caret steps over it as one unit; a click selects it and opens its control; typing over it replaces its text.
  - *Block widget*: a whole block drawn as a component (table grid, figure, query result, board, display math). Arrows stop on it as one unit; Enter or a click works inside it, where its own keys apply; its edits rewrite its text. "Edit as Org" shows the text.
- Copy gives the selected text; undo restores text. A new kind of block is a new decoration, never new caret, click or selection code.
- **Planning** (`SCHEDULED:`, `DEADLINE:`, `CLOSED:`) stays on its own line under the headline, as in Org: the line drawn as date pills, the caret moving into it like any line.

## Org parity

The line is drawn by what touches the file.

1. **File fidelity: full parity.** Everything Org can write is read, kept byte for byte and written back; unknown syntax included. Emacs reading a saved file sees the same structure. Checked by round trips over the corpus and by Emacs as an oracle.
2. **Writes to the file: exactly what Org writes.** When an action here changes the file, the result is what Org would write, checked against Emacs: DONE adds `CLOSED:`; a repeating task done moves its date by the repeat, returns to TODO and logs to `:LOGBOOK:` with `LAST_REPEAT`; state-change logging where the file asks for it; `#+TODO` sequences and priority ranges; table alignment; `:ID:` properties created for links; archiving and moving subtrees. Reading dates for the agenda (deadline warnings, scheduled carry-over, repeats, time ranges) matches `org-agenda`.
3. **Workflows: designed here, from need.** Capture, refile, agenda views, search, clocking, the index behind links and queries: built for how notes are actually used, not copied from Emacs. Org-style keys stay optional extras.
4. **Out of scope:** running Elisp (configuration lives in the files' own settings and a small app settings file), executing code blocks, Org's export engine (export gets its own pipeline later).

## UI rules

Enforced by checks; a break is a failing test.

- Every block and element is reachable with the arrows (Left/Right through every text offset, Up/Down through every drawn row) and with the mouse, and can be edited and deleted.
- Selecting everything and copying gives exactly the file; any selection of whole blocks gives exactly their Org.
- Opening a popover, a menu or a picker, or moving the caret, shifts no other block.
- Menus and dropdowns are popovers over the content, anchored to what opened them. A section expands in place only as a deliberate collapsible section (labelled header and chevron, one component everywhere).
- Labels are a word or two. Explanations go in tooltips and the accessible description, not in the card.
- Text meets 4.5:1 contrast against its background, control edges 3:1.
- Controls are kit components (button, menu, dropdown, segmented, field, calendar, clock), named, inside the window, at least 24 px, not covering each other. Page code builds no clickable element of its own.
- Chosen things (a picked date, the current state, a selected option) show in soft pastel tints, as the state chips do.

## Editor

### Text
- One surface per note. Caret moves and selection crosses every block.
- Mouse: click, drag, double-click word, triple-click paragraph, shift-click extend.
- Keyboard: arrows, word/line/document jumps, shift variants, Home/End.
- Undo/redo grouped by typing burst; formatting and block moves are single steps.
- Copy as plain text and Org; paste Org or plain text; IME input.
- Everything shown can be selected and copied, chips included: state, priority, tags and dates on a heading, dates in text, folded drawers. A selection that spans them highlights them like text; copying gives their Org (and, as plain text, what they say); pasting Org brings them back. *(To do: chips are not selectable yet.)*

### Inline marks
- Bold, italic, underline, strike, code/verbatim, link, nested (`*/x/*`).
- `Ctrl+B/I/U/E`, toggle on selection or caret.
- Markers appear on the styled run under the caret and hide when the caret leaves.
- Typing at a mark edge stays inside the mark.

### Blocks
- Title from `#+title`, filetags as pills under it.
- Headings: distinct sizes for levels 1–3, weight and indent beyond. Fold chevron on hover. Stars drawn as `org-bullets` glyphs per level (◉ ○ ✸ ✿ …) hanging in the left margin, like list bullets.
- TODO keyword as a clickable chip that cycles state; custom sequences from `#+TODO:` / `#+SEQ_TODO:`. Priority badge with picker. Statistics cookies (`[1/3]`, `[33%]`) as progress.
- Tags: heading tags as pills with add/remove and autocomplete from the notebook; `#+filetags` on the page; inherited tags shown faded; `:ARCHIVE:` dims the subtree.
- Headings carry inline timestamps (`*** oop lab <2024-11-25 Mon 08:00-09:30 +1w> :lab:`) as chips in the heading line.
- Lists: bullets, numbers, nesting via Tab/Shift+Tab, Enter continues, Enter on empty item exits. Clickable checkboxes.
- Quote; callout when the quote starts with `[!type]`.
- Source block: language label, syntax highlighting, monospace, Tab indents.
- Table: grid with editable cells, Tab/Shift+Tab between cells, add row/column.
- Math: inline and display rendered in place via RaTeX display lists painted by GPUI. Caret entering shows source for that equation only. `align` with note-wide numbering (injected `\tag`), `\label` stripped before layout, `\emph` mapped to `\textit`.
- Image: rendered at `#+attr_org` width.
- Board: inline preview card.
- Drawers: `:PROPERTIES:` (any case) as a collapsed chip that expands to editable key/value rows; `:LOGBOOK:` as a collapsed history (state changes, notes, CLOCK entries with durations); custom drawers as named collapsible panels.
- Dynamic block: rendered list, read-only.
- Planning line (DEADLINE/SCHEDULED/CLOSED): date chips under the heading.

### Creation
- Notion-style autoformat at line start: `* ` heading, `- ` list, `1. ` numbered, `> ` quote, triple backtick source, `$$` math, `|` table.
- Org syntax typed in full becomes what Org reads, at inline and block level: `#+title:`, `#+begin_quote`, `#+begin_src lang` (an editable code block), `| table |` rows, `:PROPERTIES:` drawers.
- `@` at the start of a word opens recommended actions, filtered by typing: TODO, date, deadline, schedule, link to a note, table, quote, code block, heading, checkbox, math, board, image. Each inserts a snippet or opens its editor: the date picker, note search, or a table size grid chosen by mouse sweep or arrow keys.
- `[[` opens note search, inserts an `id:` link. New notes get an `:ID:`.

### Links
- Click follows. Back/forward restores note and caret.
- Backlinks listed at the bottom of each note.

### Source at the caret
- Org syntax is always editable text underneath. Away from the caret it renders as UI: heading bullets, TODO and priority chips, tag pills, date chips, planning chips.
- The caret entering an element (arrows, Backspace, typing next to it) reveals its Org source as editable text; leaving renders it again. Like emphasis delimiters, this covers heading prefixes (`** TODO [#A] `), tags (`:a:b:`), timestamps (`<2025-06-13 Fri 17:00>`) and planning lines (`DEADLINE: <…>`).
- Deleting a star raises a heading, typing one lowers it; editing `TODO` or a date's digits changes it once the caret leaves.
- Clicking a chip selects it and opens its control: date picker with repeat and warning, TODO state menu, priority menu, tag editor with autocomplete. A selected chip also takes typing (replaces it as text), Delete (removes it) and Enter (opens its control).

### Dates
- Every Org timestamp kind:
  - active `<…>` and inactive `[…]`
  - date only, date + time, same-day time range `10:00-11:30`
  - date range `<…>--<…>`
  - repeaters `+1w`, `++1w`, `.+1w`, habit form `.+2d/3d`; units h d w m y
  - warning / delay `-3d`, `--3d`
  - diary sexp `<%%(…)>` (shown as a recurring chip, edited as source)
- Planning: `SCHEDULED`, `DEADLINE`, `CLOSED`; `CLOCK` lines in and out of drawers.
- Timestamps render as chips wherever they appear: heading or TODO line, planning line, paragraph, list item, table cell, property value.
- Chip style tells kind apart: active / inactive, scheduled / deadline / closed, repeating, overdue.
- Click a chip: picker with date, time, range end, repeater, warning. Toggle active/inactive.
- Moving a date edits only that timestamp in the file.

## Calendar

- Side panel next to the note whenever the window is wide enough; collapses to a toggle on narrow windows.
  - Top: month calendar with dots on days that have entries; click a day to focus it.
  - Below: week list, agenda style, grouped by day with times, kinds, and tags.
  - Drag an entry onto a calendar day to reschedule it.
- Full calendar view: month grid, week time grid, day list. Agenda keys: `n`/`p` next/previous, `t` today, `d`/`w`/`m` views.
- Sources: active timestamps, SCHEDULED, DEADLINE with lead time, repeaters (`+`, `++`, `.+`), ranges.
- Class blocks from uni files and outlook.org appear as timed blocks, colored by tag.
- Overdue deadlines and scheduled items carry forward to today, like org-agenda.
- Click an entry to open its heading. Drag in week view to reschedule.
- Reference: `emacs --batch` org-agenda output with the user config for the same range must match.

## Boards

- `.excalidraw` scenes stored in the archive, unknown fields preserved.
- Inline preview and full editing on a native GPUI canvas.
- Tools: select, rectangle, ellipse, diamond, arrow, line, freehand, text, image.
- Move, resize, rotate, multi-select, undo/redo, zoom and pan, stroke/fill/color.
- Hand-drawn look matching Excalidraw (roughness, seeds preserved).
- Elements outside the tool set render and survive edits untouched.

## Interaction and accessibility

- Every control works by keyboard: Tab / Shift+Tab move focus in a predictable order (header, note, side panel); Enter/Space activate; Escape closes popovers and returns focus to where it came from.
- Visible focus ring on every focusable element; focus never lands on something invisible.
- Inline elements are reachable from the text: caret onto a chip, then Enter opens it (date picker, TODO cycle, tag editor, drawer expand, table cell, equation source).
- Pickers and menus: arrow keys move, type-ahead filters, Enter picks, Escape cancels. The date picker accepts typed input (`tomorrow`, `+3d`, `fri 14:00`, `2025-05-29`) like org-read-date.
- Shortcuts are optional and discoverable: every chip and control shows its shortcut in its tooltip, the `@` menu lists shortcuts beside actions, and a cheat sheet lists them all. Nothing requires memorising keys.
- Org-familiar keys alongside Notion ones, chosen to avoid clashing with selection and copy: `Alt+↑/↓` move a block or subtree, `Alt+Shift+←/→` promote/demote, `Alt+←` back, `Ctrl+Enter` follows a link, `Alt+T` / `Alt+Shift+T` cycle TODO, `Alt+P` cycle priority, `Alt+Q` edit tags (Org's `C-c C-q`), `Alt+X` tick a checkbox, `Alt+.` timestamp, `Alt+S` schedule and `Alt+D` deadline (on a heading; in text they insert a date at the caret), `Tab` on a heading folds.
- Hit targets at least 24 px; hover and pressed states on every control.
- Contrast meets WCAG AA in light and dark themes; color never the only signal (chips also differ by icon or shape).
- Screen reader names and roles exposed through GPUI's accessibility support where the platform provides it.
- Respect system settings: font scale (`Ctrl+=`/`Ctrl+-`), reduced motion, light/dark.

## Shell

- Draggable header: notebook switcher, note switcher, calendar. Nothing else.
- `Ctrl+P` note search, `Ctrl+Shift+O` outline, `Ctrl+F` find in note, `Ctrl+N` new note.
- Labels only where an icon is ambiguous.

## Acceptance scenarios

Each one runs as an automated test with simulated input, then once by hand with screenshots.

1. **Round-trip.** Open and save every corpus file without edits; output is byte-identical.
2. **Uni render.** `uni_sem3.org` shows DONE chips, priority badges, tag pills, CLOSED/DEADLINE chips, class timestamps as chips, and folded property drawers.
3. **Edit inside marks.** In `kant_synthesis.org`, drag-select three letters in the middle of `*backwards*` and type; text stays bold. Delete the whole bold word; its markers go with it. Caret inside a bold word shows its markers; leaving hides them.
4. **Write from blank.** Title, two heading levels, paragraph with bold/italic/code/link, nested bullets, numbered list, checklist (Enter continues, Enter on empty exits), quote, SQL block, table, inline and display math, deadline via picker. Close, reopen: same render, expected Org.
5. **Cross-block selection.** In `worldview.org`, select from mid-paragraph through a quote and a table into the next paragraph, delete, undo, redo. Every step matches the expected Org.
6. **Zettel links.** In `oop.org`, the dir-view block renders as a list and callouts render as callouts. Click an ID link, then go back; caret returns to the link.
7. **Math.** In the LFA note, `align` with `\label` renders numbered. Click into it, change a symbol, click out; it re-renders and only that equation changed in the file.
8. **Agenda.** Week of 2024-11-25 shows the oop and ams classes from `uni_sem3.org` with correct weekly and biweekly repeats, plus deadlines. Output matches Emacs org-agenda for the same range.
9. **Timestamp kinds.** A fixture with one of every timestamp kind (in headings, planning, body, list, table, property) renders each as the right chip, appears correctly in the side panel and agenda, and round-trips byte-identical. Toggling active/inactive and adding a repeater via the picker each change only that timestamp.
10. **Side panel.** Wide window: note plus calendar panel; week list of 2024-11-25 matches scenario 8. Dragging the ams lab 6 deadline to the next day updates the file. Narrow window: panel collapses to a toggle.
11. **Move a deadline.** Picker moves 28 May to 29 May; time stays 23:00; file diff is one timestamp.
12. **Board.** Insert, draw, return, preview updates. Remove the board.
13. **Crash safety.** Kill during typing; reopen to the same notebook and note with at most one second of text lost.
14. **Speed.** Typing latency under one frame in the largest corpus note and a 5000-line synthetic note.
15. **Keyboard only.** Without the mouse: open a note via `Ctrl+P`, reschedule a deadline with the picker's calendar keys, toggle a TODO, add a tag, expand a drawer, move a subtree with `Alt+↓`, jump to the side panel and open a week entry. Focus ring visible at every step; Escape always returns focus to the caret.
16. **Select and copy anything.** In every corpus note, select across each kind of block and chip (from mid-title through the TODO chip, tags, planning dates, a drawer, a quote and a table) and copy. The Org copied equals that span of the file; pasting it into an empty note gives the same blocks and chips; the selection is drawn over chips as over text.

## Queries and views (beyond Org)

Goal: the notebook is queryable data, not just files. Replaces hacks like `#+begin: dir-view`.

- Data model: the notebook index exposes Org-roam-style nodes (every note and every heading with an ID), links and backlinks, tags (own and inherited), properties, TODO state, priority, planning, and timestamp occurrences with repeaters already expanded.
- Query blocks live in notes and render live in the page: list, table, calendar, board, or graph view of the result. The block's source stays in the Org file, so Emacs sees it as a normal block.
- Example uses: this week's calendar with repeats evaluated; open TODOs across a folder; notes tagged `:lfa:` changed this month; backlinks of the current note; unlinked mentions.
- Language: open question. Candidates are SQL over the SQLite index (no new language, works with any SQLite tool), an embedded scripting language (Lua, Rhai, Steel, a small Lisp), or a small query DSL compiled to SQL. Start with whatever covers the examples above with the least machinery, then add scripting for custom widgets.
- Decided: our own index, designed for queries and the dashboard, never the source of truth (deleted, it is rebuilt from the notes). org-roam compatibility lives in the files: `:ID:` properties and `id:` links are written exactly as org-roam writes them. `org-roam.db` is not read or written.
- Study Notion databases (typed properties as columns, views over one collection, relations, rollups) and decide what maps onto Org headings and properties.

## Dashboard

- Opens with the notebook: calendar (today and the week), agenda items, recent notes, and widgets defined by query blocks.
- Graph of notes and links, ported from the user's `~/dev/graphite` (Go, raylib): spring force on links (k 0.0025, rest length ≈ 25), inverse-square repulsion between nodes (k 300), pull toward the centre, velocity damping 0.9; pan, zoom, hover to highlight neighbours, click to open. Filterable by the same queries.
- The port keeps graphite's concepts and names so the user can navigate it like their own code: `Graph`, `Node`, `Edge`, `ForceConf`, `apply_elastic_forces` / `apply_magnetic_forces` / `apply_center_force`, `GraphWidget`, `GraphProvider`; memex's `nodes`, `node_type` and `links` shape the query index tables.

## Known gaps

Bugs we have not fixed yet; each is a failing check or test until it is. Tick them off here as they land.

- [x] A code block's opening line (`#+begin_src python :session`) can be opened and edited: language, header arguments, block type; deleting it turns the code back into text.
- [x] Fuzzer revisions inside code blocks: change a language, change a block's type, delete a whole code block.
- [ ] Markdown-style emphasis typed (`**Bold**`) reads as Org reads it, with no hidden separator added (lab1 in `make corpus`).
- [ ] Tables render their cells (links, emphasis) and are edited as a grid (worldview in `make corpus`).
- [ ] Dynamic blocks such as dir-view render as the list they hold (oop in `make corpus`).
- [x] Chips are selectable and copyable like text (Text, scenario 16): the text core selects and copies source; covered by `text_rules.rs`.
- [ ] The `@` menu: date here, deadline, scheduled, table with a size grid, quote, code, link.
- [ ] Dates in text drawn as two-part pills like heading dates (today single pastel pills).
- [x] Settings lines (`#+author:`, `#+startup:`, `#+filetags:` …) are editable where they show, as Org text read back on leaving; today the ⚙ fold opens them read-only.
- [ ] Property drawers, tables and LaTeX environments get their own editors (today they open as their Org text, which is editable).
- [ ] Repeating tasks: DONE moves the date by its repeat, back to TODO, logged to `:LOGBOOK:` with `LAST_REPEAT`, as Org does (checked against Emacs).
- [ ] Links to headings create `:ID:` properties and `id:` links, as org-roam does.
- [ ] The text core (Architecture): caret and editing on text and the page drawn from decorations are done; kit controls, selection mechanics, then the switch remain (`docs/roadmap.md`).
- [ ] Parser: incremental reparse, a random-input round-trip test, a typing-latency test (scenario 14).
- [ ] More of the corpus in `make corpus`, then all of it.

## Later

Markdown format, table formulas (`#+TBLFM`), export, sync, Xournal++ files, clocking, Tectonic as exact LaTeX renderer for export and formulas outside RaTeX's coverage.
