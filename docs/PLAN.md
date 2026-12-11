# Plan and milestones

Read [DECISIONS.md](DECISIONS.md) for the why, [MONACO_FEATURES.md](MONACO_FEATURES.md) for
the full feature list. This file is the order of work. Tick boxes as things land, and keep
"Where to resume" at the bottom current at the end of every session.

A milestone is done when: its boxes are ticked, `cargo test --workspace` and
`cargo clippy --workspace --all-targets -- -D warnings` pass, and the demo shows the feature.

## M0. Project setup
- [x] Cargo workspace with `rustext-core`, `rustext-syntax`, `rustext-diff`, `rustext-egui`, `rustext-demo`
- [x] CI: fmt, clippy `-D warnings`, tests
- [x] CLAUDE.md, README, docs

## M1. Text model (`rustext-core`)
- [x] `Text` over ropey: lines split on `\n` only, `line_content` without `\r\n`, `LineEnding::detect`
- [x] `Position`, `Range`, `Selection` (anchor/head), `Selections` (normalized: sorted, merged, one primary)
- [x] `Change` / `ChangeSet`: apply, invert, compose, `map_position(Bias)`
- [x] `Transaction`: change set + selections after it
- [x] Graphemes: next/previous boundary on a line; word classes and word boundaries (`word_separators`)
- [x] Indentation: detect (tabs/spaces, size), indent unit, visual columns with tabs

## M2. Editor state and commands (`rustext-core`)
- [x] `EditorState { document, selections, history, config }` with pure `apply(Command) -> EditorState`
- [x] Cursor motions: char, grapheme, word (start/end/part), line start (smart home)/end, doc start/end, page; with `select` variants; sticky visual column
- [x] Typing, backspace, delete (char, word), enter, tab; over every cursor
- [x] History: undo / redo, typing coalesced in groups, selections restored, `is_dirty` against a saved version
- [x] Clipboard commands: copy / cut whole line when the selection is empty; paste spread over cursors when the counts match
- [x] Multi-cursor: add above/below, add next occurrence (Ctrl+D), select all occurrences, cursors at line ends, column selection
- [x] Read-only mode: editing commands rejected, `EditorResponse` says so

## M3. `CodeEditor` widget v1 (`rustext-egui`) + demo
- [x] Paint visible lines, gutter with line numbers (absolute/relative/off), current line highlight
- [x] Cursors (line, block, underline; blinking), selections
- [x] Scrolling (wheel, Alt fast scroll, scrollbars, scroll beyond last line), reveal cursor with margin
- [x] Mouse: click, drag-select, double-click word, triple-click line, Alt+click adds a cursor, Shift+click extends, Alt+Shift drag column select, gutter click selects line
- [x] Keyboard via a `Keymap` value (VS Code defaults), clipboard, IME composition
- [x] `EditorResponse` (D10): changed, selection changed, clicked target
- [x] Demo app with a sample file and option toggles
- [x] Font zoom (Ctrl+wheel, Ctrl +/-)

## M4. Syntax highlighting (`rustext-syntax`)
- [x] Language detection by file name / extension / first line, via two-face grammars
- [x] Incremental line tokenizer with cached states, re-tokenize from the edited line — the cache follows `EditedLines` and re-tokenizing stops where the end state matches the cached one
- [x] Themes as values (D6): token rules + typed UI colors; built-in light, dark, high-contrast; gitgud's light and dark
- [x] Load `.tmTheme` / VS Code JSON themes — `.tmTheme` and two-face's ~30 themes; VS Code JSON not yet
- [x] Widget paints tokens; huge files: highlight visible part first, plain text past a limit
- [x] Tree-sitter for the languages with a bundled grammar (D22): incremental, parsed on a thread, highlight queries mapped to TextMate scopes; smart select from its nodes

## M5. Diff core (`rustext-diff`)
- [x] Line diff (histogram), `ignore_trim_whitespace`, size/time limits
- [x] Inner changes per hunk (words then chars), like Monaco's `charChanges`
- [x] Side-by-side alignment rows (padding where a side has no line)
- [x] Inline (unified) rows
- [x] Collapsed unchanged regions with context lines, reveal more
- [x] Next / previous change navigation
- [x] Patch builder: unified diff of a hunk, of selected lines (stage, unstage, discard), port of gitgud's `monaco-patch-builder.ts` and its tests

## M6. `DiffEditor` widget
- [x] Side-by-side with synchronized scroll and padding rows
- [x] Inline view
- [x] Hunk view (collapsed unchanged regions, click to expand)
- [x] Line / inner change backgrounds from theme, +/- indicators, overview ruler of changes
- [x] Resizable split, inline when narrow — inline below a width; the separator drags
- [x] Line selection on either side → `DiffResponse` with the selected lines (for staging)
- [x] Context menu hooks (application-provided items) — each side's `EditorResponse.response` takes egui's `context_menu`

## M7. Editing power
- [x] Line ops: move, copy, delete, duplicate, join, sort, reverse, unique, trim trailing whitespace
- [x] Comments: toggle line comment, block comment (language configuration)
- [x] Indent / outdent, auto-indent on Enter (indent rules, brackets), Tab inserts indent unit
- [x] Auto-closing pairs, overtype closing char, delete pair, surround selection
- [x] Case transforms (upper, lower, title, snake, camel, kebab, pascal)
- [x] Find / replace: model search (case, whole word, regex, in selection), widget, replace all with groups, select all matches
- [x] Go to line

## M8. Decorations, folding, markers
- [x] `DecorationSet` mapped through edits; typed styles (D11); whole-line, inline, gutter, overview ruler
- [x] Hidden areas in a display map (buffer line ↔ display row)
- [x] Indentation folding, fold markers in the gutter, fold/unfold/all/level N, `…` placeholder
- [x] Markers (diagnostics) with squiggles, hover text, next/previous problem
- [x] Blame demo (shaded line groups, click on a line number)

## M9. Rendering extras
- [x] Whitespace rendering modes, control characters, visible `␍`
- [x] Rulers, indent guides with active guide
- [x] Matching bracket highlight, jump to bracket; bracket pair colorization — brackets inside strings and comments are colored too (needs token scopes from the styler)
- [x] Selection and word occurrence highlights
- [x] Word wrap (off, viewport, column, bounded) with wrapping indent, in the display map — continuation rows indented like their line (`wrappingIndent: same`); Up/Down move by visual row (D20)
- [ ] View zones (blocks between lines) in the display map

## M10. Merge editor
- [x] Three-way model: base, ours, theirs → conflicts and non-conflicting changes
- [x] Widget: two inputs + result, accept ours / theirs / both per conflict, accept all of a side

## M11. Language services (D9)
- [x] `LanguageServices` trait, versioned async results — `Reply::Pending` makes the editor ask again on the next frames
- [x] Completion widget (fuzzy filter, details, snippets with tab stops) — snippets with tab stops, mirrors and `$0`; word-based completions built in
- [x] Hover, signature help, go to definition (Ctrl+click), document highlights, rename — hover, definition (F12, Ctrl+click, same text), rename (F2), signature help, document highlights done
- [x] LSP client implementation (stdio) — `rustext-lsp`: completion, hover, definition, full document sync; tested against a fake server binary; playground `--lsp "<server>"`

## M12. Extras
- [x] Minimap (token-colored runs, viewport slider, click or drag to scroll; off by default)
- [x] Sticky scroll (indentation headers, up to 5 pinned; click to go back)
- [x] Command palette (F1, Ctrl+Shift+P; every keymap binding by name with its keys)
- [x] Inlay hints, code lens, inline completions (ghost text) — injected text decorations, inlay hints from `LanguageServices::inlay_hints` (LSP too) and ghost text from `LanguageServices::inline_completion`; code lens not yet

## M14. Playground as a small editor
- [x] Release pipeline `.github/workflows/playground.yml`: gitgud's six targets (Linux x64/arm64
  on ubuntu-22.04, Windows x64/arm64, macOS x64/arm64), `cargo build -p rustext-demo --release
  --target`, a .tar.gz / .zip per target uploaded on main pushes, attached to a release on `v*` tags
- [x] Releases (D36): crates published to crates.io through release-plz (`release-plz.toml`,
  `release-plz.yml`), one shared version and `vX.Y.Z` tag, `CHANGELOG.md`; one release job adds the
  playground binaries once the tag matches the workspace version
- [x] Documents and tabs: Open file / Open folder / Save / Save as (rfd, `xdg-portal`), close tab,
  dirty dot, files dropped on the window open, `rustext-demo <file|folder>`, options panel toggled

## M15. Sublime Text features
Pure logic in a new egui-free crate `rustext-workspace`; widgets in `rustext-egui/src/workspace/`.
- [x] Sidebar file explorer (.gitignore honored, rescan on save or focus, Ctrl+B)
- [x] Fuzzy file finder, Ctrl+P (nucleo-matcher, `:line` suffix, preview tab; `rustext_workspace::rank`,
  `rustext_egui::GotoAnything`)
- [x] Indexed find in files, Ctrl+Shift+F (background trigram index narrows the files, the regex
  runs on those only; results grouped by file; F4 / Shift+F4). Searches files on disk: unsaved
  edits are not seen yet
- [x] Go to definition across files (symbol index from tree-sitter tags, built in the background;
  F12 without a language server: one definition opens, several are listed; Ctrl+Shift+R and
  `@name` in Ctrl+P rank the folder's definitions). By name only, from files on disk; Ctrl+click
  still needs a language server
- [x] Sessions (folder, sidebar, file tabs with selections, folds and scroll, through eframe
  persistence; restored when the playground starts without a file). Untitled tabs and unsaved
  edits are not kept
- [x] Build command, Ctrl+Shift+B (rustc, gcc/clang, tsc, Python output parsed into problems,
  shown as diagnostics, F4 between them). The command comes from the folder's Cargo.toml,
  tsconfig.json or Makefile, else from the active file's extension; not configurable yet

## M16. GitCraft fit
In the migration order of `GITCRAFT_INTEGRATION.md` (branch `docs/gitcraft-requirements`).
- P0
  - [x] `rustext-egui` depends on `egui = { default-features = false }` (D38, checked by
    `scripts/egui_features.sh`)
  - [x] Tree-sitter grammars behind cargo features (one per language, plus `all`; D39, checked by
    `scripts/grammar_features.sh`)
  - [x] `DiffDocument::with_diff` / `set_diff`: a diff supplied by the host (D40)
  - [x] `rustext_diff::unified`: Git's unified hunks to a `LineDiff` (`unified_diff`, D41)
  - [x] Picked lines in Git's hunk numbering (hunk index, line indices in its body; `git_hunk_picks`, D42)
  - [x] Host actions on hunk headers, reported in `DiffResponse` with the hunk index and the
    line ranges they act on, so the host builds its patch without looking them up
    (`DiffEditor::hunk_actions`, `DiffResponse::hunk_action`, D44)
  - [x] `Keymap::handles(modifiers, key)`: whether a focused editor takes a key, asked by the host
    before its own shortcut
  - [x] Conflict-marker parsing (with `conflict-marker-size`) into `MergeRegion`s
    (`parse_conflict_markers`, `MergeDocument::with_regions`, D48)
  - [x] Per-line merge picks (`LinePicks`, `MergeDocument::pick_line`, a check box per conflict line; D45)
  - [x] `MergeDocument::set_region_text` and a note on a conflict (a code lens above the region,
    `MergeResponse::clicked_note`; D47)
- P1
  - [x] A font family in `ViewConfig` (`ViewConfig::font_family`: the text, gutter, lenses and
    the code in completion, signature help and references)
  - [x] A CRLF / LF preference for new lines (`EditingConfig::new_line_ending`: the text's line
    ending or a fixed one; pasted, typed and snippet line breaks normalized to it; D50)
  - [x] `DiffOptions::ignore_line_endings`: lines whose only change is CRLF ↔ LF (`core.autocrlf`)
    are not changes, and the diff says once that the line endings differ (not silently hidden)
    (`LineDiff::line_ending_change`, a notice row above the diff; off by default, D51)
  - [x] `EditorView::open_find(replace)` for a host's toolbar, focusing the query
    (`EditorView::open_find(&state, shows_replace)` / `close_find`, the Ctrl+F code path;
    `DiffDocument::open_find` on the side focused last)
  - [x] A file's `.editorconfig` settings applied to its editor (`editorconfig_settings`,
    `EditorconfigSettings::apply`, a ruler at `max_line_length` in the demo; D54)
- Fixes
  - [x] Unicode highlight: joiners, variation selectors and tags of a real emoji sequence are not
    invisible characters; the same characters elsewhere still are (D43)
  - [x] Copy as coloured HTML (`ViewConfig::copy_with_syntax_highlighting`,
    `EditorResponse::copied_html`; the host writes text and HTML, D46)
  - [x] A `MergeDocument` revision counter (`MergeDocument::revision`: the result's text revision
    plus the resolutions and line picks chosen)
  - [x] A CI job building against GitCraft's egui patch block — `scripts/check_egui_fork.sh`, CI's `egui-fork` job; the `storytold-egui` feature builds the fork's `IMEOutput` (D37)

## M17. Markdown preview (D52)
- [ ] `rustext-markdown`: `pulldown-cmark` (tables, task lists, strikethrough, footnotes) into
  blocks holding their source lines; line ↔ block lookup, task-list toggle as a `Transaction`
- [ ] `rustext_egui::MarkdownPreview`: blocks drawn with egui layouts, fenced code coloured by
  `rustext-syntax`, clicked links and the clicked block's source line in its response, images
  through the host's loaders
- [ ] Preview beside the editor: scroll sync by block, the cursor's block marked, a click goes to
  the source; the playground opens it for `.md` files (Ctrl+K V)

## M13. Gitgud integration
- [x] An adapter matching gitgud's uses (table in MONACO_FEATURES.md) — `docs/GITGUD_INTEGRATION.md` maps each Monaco use to the API; `tests/gitgud_snippets.rs` keeps it compiling
- [x] Performance: 100k-line file opens and scrolls at 60 fps (see D19 for the numbers); 10k-line diff in 4 ms, 100k in 45 ms (D14)

## Where to resume

Last updated: 2026-12-04, M16 under way (GitCraft fit).

**State**: M0–M10 done, M11 and M12 mostly done, M13 done (integration guide, performance).
`scripts/check.sh` green; ~400 tests, including seeded random tests (`random_commands.rs`
in core, `random_diffs.rs` in diff, `random_events.rs` in egui: raise their case counts or
change their seeds locally to hunt for rarer bugs), and `crates/rustext-lsp/tests/
rust_analyzer.rs` (ignored: needs `rust-analyzer`), which checks every LSP feature against a
real server. Every feature is a commit on `main`.

**Next**: M16 P0 and P1 are done; what is left of GitCraft's list (`GITCRAFT_INTEGRATION.md` on
`docs/gitcraft-requirements`) beyond P1, or M17 (Markdown preview, D52). Releases need a `RELEASE_PLZ_TOKEN` secret next to `CARGO_REGISTRY_TOKEN` (D36). One commit per item, with tests and docs; stop
after each item so the user can compact.

**Done in the last sessions** (newest first):
- Minimap in every editor: under a given layout (diff, merge) it shows the layout's rows, their
  backgrounds (inserted and removed lines, three times as opaque) and the inline diff's removed
  text; the left pane of a side-by-side diff or merge, scrolled with the right one, has none
  (`CodeEditor::hide_minimap`). The playground's `--minimap` and a Diff panel toggle reach them.
- `DiffOptions::ignore_line_endings` (off by default, as in Git): lines whose only change is
  CRLF ↔ LF are not changes, and `LineDiff::line_ending_change` names them once in a row above
  the diff; `ignore_trim_whitespace` reports the `\r` it hides the same way (D51).
- `ViewConfig::font_family`: the text, gutter, lenses and the code in completion, signature help
  and references; rulers, guides and the minimap still count in `M` widths. `Metrics` moved to
  `code_editor/metrics.rs`.
- `EditorView::open_find(&state, shows_replace)` / `close_find`, the Ctrl+F code path, for a
  host's toolbar; `DiffDocument::open_find` opens on the side focused last.
- `EditingConfig::new_line_ending`: the text's line ending or a fixed one for new lines; pasted,
  typed and snippet line breaks are normalized to it (pastes were not normalized before; D50).
- `rustext_diff::parse_conflict_markers`: a file with Git's conflict markers (any
  `conflict-marker-size`, diff3 and zdiff3 base sections) read into a merge that
  `MergeDocument::with_regions` opens; checked against `git merge-file --ours/--theirs/--union`
  (D48). The playground opens one with `--merge <file>`.
- `MergeDocument::set_region_text`: the host's text for a region, one undoable edit that leaves
  the user's cursor where it was, the region decided as `RegionChoice::Text` (next to
  `Resolution` and `Lines`, now public); `set_region_note` shows a note as a code lens above the
  region in the result, a click on it is `MergeResponse::clicked_note` (D47). The scroll sync moved to `merge_editor/scroll.rs`.
- `MergeDocument::revision`: grows when the result's text (edits, undo, `accept`) or a chosen
  resolution or line pick changes, so the host caches what it derives from the merge (a choice
  that leaves the text alike still counts: the decorations and unresolved count changed).
- Copy as coloured HTML (D46): with `ViewConfig::copy_with_syntax_highlighting` a copy or cut
  leaves the clipboard to the host, giving it the plain text and `EditorResponse::copied_html`
  (`rustext_core::clipboard::styled_html`, skipped past `copy_html_max_chars`). The playground
  writes both with arboard. The copy code moved to `rustext_core::clipboard`, `EditorResponse`
  to `code_editor/response.rs`.
- Per-line merge picks: `rustext_diff::merge::LinePicks` (ours' picked lines, then theirs'),
  `MergeDocument::pick_line` / `accept_lines` / `line_picks`, and a check box in the inputs'
  glyph margin of each conflict line; `merge_editor` split into the document and the widget (D45).
- `Keymap::handles(modifiers, key)`: a host asks whether the focused editor takes a key (bound,
  or the start of a sequence) before running its own shortcut; while `pending_chords` is not
  empty the editor takes every key.
- Hunk headers: `DiffEditor::hunk_actions` puts the host's actions in a lens row above each
  hunk; a click comes back as `DiffResponse::hunk_action` with the hunk index and its line
  ranges (D44). `Collapsing` gained `hunk_headers`, a breaking change of rustext-diff.
- Unicode highlight no longer boxes the joiners, variation selectors and tags of emoji
  sequences (reported by GitCraft); each is checked against its neighbours, so they stay boxed
  inside words and after letters (D43).
- `rustext_diff::git_hunk_picks`: picked lines numbered in Git's hunks (hunk index, line indices
  in its body), as GitCraft keeps them (D42).
- `rustext_diff::unified_diff`: Git's unified diff of a file read as a `LineDiff`, checked against
  the texts and against real `git diff` output (D41).
- `DiffDocument::with_diff` / `set_diff`: the host's diff (Git's hunks) is shown, and rustext
  stops diffing until the next `set_diff` or `set_texts` (D40).
- Tree-sitter grammars are rustext-syntax cargo features (one per language, `all` by default);
  the other rustext crates turn none on, so the host picks; checked by
  `scripts/grammar_features.sh`, which also tests rustext-syntax without any grammar (D39).
- rustext-egui turns on no egui feature: `egui = { default-features = false }` in the workspace,
  checked by `scripts/egui_features.sh` (D38).
- `storytold-egui` feature: rustext-egui builds against GitCraft's egui fork, whose `IMEOutput` gained an owner and a context generation (D37); `scripts/check_egui_fork.sh` and CI's `egui-fork` job hold the fork revision, to keep equal to GitCraft's.
- Build (M15 done): `rustext_workspace::build` picks the command and reads problems from rustc,
  gcc/clang, tsc and Python output; the playground runs it in the background, lists the problems
  in a bottom panel, underlines them in their tabs, F4 / Shift+F4 go through them (`--build`).
- Sessions: `rustext_workspace::Session` (a versioned text format) saved by eframe; folds made
  before the syntax tree is parsed are kept until it is (they were dropped on the first frame).
- Sidebar explorer: `rustext_workspace::FileTree` (scan with `ignore`, `.gitignore` honored
  without Git, folders first) and `rustext_egui::FileExplorer`; the playground's Ctrl+B, rescans
  on save and window focus. Tabs, open/save and dropped files in the playground (M14).
- Minimap marks (D35): find matches, selections and `Decoration::minimap` (diagnostics) colored
  behind the minimap's text; the minimap moved to `code_editor/minimap.rs`.
- Linked editing (`EditingConfig::linked_editing`, D34): typing in a tag name renames its pair,
  by running the edit with a mirrored cursor; tags read from the text.
- `#region` folding markers in any language (`rustext_core::fold_markers`, D33), the end
  marker hidden with the region; a click on a folded line's `⋯` unfolds it
  (`unfold_on_click_after_end_of_line` for any click past its end).
- Insert final newline (`Command::InsertFinalNewline`), a palette-only command: a keymap
  binding without chords is listed by the palette and matches no key.
- Cursor undo / redo (Ctrl+U, Ctrl+Shift+U: selections before each cursor move, forgotten on
  an edit) and transpose letters (Ctrl+K Ctrl+T). `Command` moved to `state/command.rs`.
- Unicode highlighting (D32): invisible characters and ASCII look-alikes boxed, explained on
  hover (`ViewConfig::unicode_highlight`).
- Folding in diffs (D31): the diff's editors fold, and the layouts hide the folded rows on
  both sides.
- Moved code in diffs (D30): `DiffOptions::detect_moves`, moved blocks tinted with a
  "Moved to/from line N" lens that jumps to the other end ("Show moved code" in the demo).
- Embedded languages (D29): HTML's scripts and styles are parsed as JavaScript and CSS over
  their parts, for colors, brackets, symbols, folds and smart select; HTML's prose brackets
  come from its tree too. The existing complexity-lint violations are pinned (D28).
- The language services' code lenses (D25): LSP `codeLens` and `codeLens/resolve`, asked
  once the text rests, following their lines through edits; "N implementations" lists its
  places, other commands go to the application (`EditorResponse::service_command`).
- Format on type (the server's trigger chars and Enter; rust-analyzer indents a `.` chain)
  and format on paste, both off by default as in Monaco (`ViewConfig::format_on_type`,
  `format_on_paste`; checkboxes in the demo).
- Brackets from tree-sitter tokens where a grammar is bundled (D27): colors and matching
  understand raw strings, nested comments and heredocs.
- Language services: a lightbulb where the cursor rests on code actions; code actions (Ctrl+.), format document (Shift+Alt+F) and selection (Ctrl+K Ctrl+F), Go to Symbol
  (Ctrl+Shift+O, from LSP or tree-sitter tags), definitions and references in other
  documents (`EditorResponse::open_request`, D26), F12 answered on a later frame.
- Editing and display: accessible diff viewer (Alt+F2); links (Ctrl+click), word wrap in diffs, screen readers read the
  visible lines and the selection, bracket pair guide (`--bracket-guides`), snippet
  placeholders highlighted, folding by syntax tree, code lenses (D25, `--code-lens`).
- Helix's crates (D22–D24): tree-sitter highlighting for 18 languages parsed on a thread,
  smart select (Shift+Alt+→/←), `lsp-types` messages, `nucleo` fuzzy matching, `regex-cursor`
  find over the rope.
- Before that: same-text services (diagnostics, rename, signature help, document highlights,
  inlay hints, references) with incremental LSP sync; brackets in strings and comments (D21);
  Up/Down by visual row when wrapping; snippets; ghost text; random tests.

**Known gaps / debts**:
- An application passing its own `DisplayLayout` (other than the diff editor) gets no folding.
- Text from egui's TextEdit (find input) can't use rustext's keymap (Ctrl+D etc. there are
  egui's).
- The bracket lexer (D21), still used without a bundled grammar, doesn't know
  raw strings, nested comments or heredocs.
- Find References and code actions aren't visible in the demo without `--lsp` (word
  completions answer none).
- The references list shows `file:line` for other documents, not their line's text.
- Code actions that are server commands (`workspace/executeCommand`) are left out; they could
  become `ServiceCommand`s like the code lenses'.
- Tree-sitter highlight queries are the grammar crates' own (Helix's are richer, D22).
- Screen readers get the visible lines only, not the lines scrolled out of view.
- Another agent's worktrees live in `.claude/worktrees/` (ignored): don't commit them.

**How to verify visually**: `scripts/screenshot.sh <png> [file] [--showcase | --find x |
--page diff | --page merge | --merge conflicted | --inline | --diff old new | --blame | --wrap N | --complete |
--minimap | --scroll N | --code-lens | --bracket-guides]`, then look at the PNG.
Performance: `cargo test --release -p rustext-egui --test performance -- --ignored
--nocapture` (numbers in D19).
