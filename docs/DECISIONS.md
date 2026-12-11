# Design decisions

Each decision: what was chosen, why, and what was rejected. Number them; never renumber.
When a decision is changed, edit it in place and say why the new choice is better (no history log).

## D1. Goal and scope

A code editor and diff editor component in Rust, as good as Monaco for what gitgud needs
(diff view, staging hunks and lines, blame, merge editor), then for general editing.
Gitgud is meant to move from Tauri + Angular + Monaco to full Rust, so the editor is a
native widget, not a web view.

## D2. Workspace layout: a UI-agnostic core, thin UI crates

| Crate | Holds | Depends on UI? |
|---|---|---|
| `rustext-core` | text, positions, selections, edits, history, commands, find, folding, decorations, language configuration | no |
| `rustext-syntax` | tokenizing (syntect grammars), themes' token colors | no |
| `rustext-diff` | line + inner diff, hunks, aligned views, unchanged-region collapsing, patch building | no |
| `rustext-egui` | the `CodeEditor` and `DiffEditor` widgets | egui |
| `rustext-demo` | a playground app, like Monaco's playground | eframe |

Everything that can be decided without pixels lives in the core crates and is unit tested.
The UI crate turns state into shapes and input events into commands. A second UI
(gpui, iced, a TUI) would only reimplement `rustext-egui`.

## D3. UI toolkit: egui (for now)

- Immediate mode fits an editor: we paint every line ourselves anyway (Monaco does too),
  and "the widget returns what happened this frame" replaces Monaco's event listeners (D10).
- Mature, portable (Linux, Windows, macOS, web via wasm), small dependency, good IME support,
  AccessKit integration, and `egui_kittest` for headless widget tests.
- Rejected for now: **gpui** (Zed's, best text quality, but its API follows Zed's needs and
  changes often), **iced** (Elm architecture is nice but custom text rendering is harder),
  **floem** (Lapce's, smaller community), **Tauri + web**: that is what we leave.
- This is the decision most likely to be revisited when gitgud's own toolkit is chosen;
  D2 keeps it cheap.

## D4. Text storage: `ropey` 1.x behind our own `Text` type

- O(log n) edits and line lookups, cheap clones by structural sharing: a `Text` is a
  value. Every edit returns a new `Text` and old versions stay valid, which makes undo,
  diffing against a previous version, and functional state updates free.
- Wrapped in `rustext_core::Text` so the rest of the code never calls ropey directly and the
  storage can change (ropey 2 is in beta; Zed's sum-tree rope is the other candidate).
- Lines are split on `\n` only (`\r\n` is a `\n` with a `\r` before it; see D5). Ropey's
  default would also break on `\r`, U+2028 and others, which makes columns lie.

## D5. Coordinates: 0-based lines, columns in chars, line endings kept as they are

Monaco: 1-based lines and columns, columns counted in UTF-16 code units, `\r\n` normalized
away on load (gitgud had to replace `\r` with `␍` to see them).

Here:
- `Position { line, column }`, both **0-based**; `column` counts Unicode scalar values (`char`).
  0-based removes the `+ 1` / `- 1` everywhere; chars match ropey and Rust strings
  (convert to UTF-16 only at an LSP boundary).
- Cursor motions step over grapheme clusters (an emoji with modifiers is one step),
  using `unicode-segmentation`.
- The text keeps the exact bytes it was given: a `\r` before `\n` stays in the text,
  `line_content` returns the line without its `\n` nor its `\r`, and
  `LineEnding::detect` tells which one the file uses. A diff therefore sees CRLF ↔ LF
  changes, and the renderer can show `␍` without changing the text.
- Inside the core, selections and changes use **char offsets** into the text (like Helix):
  mapping through edits is then one subtraction, with no line bookkeeping. `Position` is for
  the API surface, display and tests; `Text::offset` / `Text::position` convert.
- `Range { start, end }` is always ordered (`start <= end`). A `Selection` is
  `{ anchor, head }`: where the selection started and where the cursor is. Monaco's
  `Selection` has four numbers and a `getDirection()`; Monaco's `Range` can be built
  reversed and is then silently swapped.

## D6. No global state

Monaco keeps global registries: models by URI (`createModel`, `getModel`), one theme for
every editor on the page (`setTheme`), language providers keyed by language id, markers by
owner and URI. Two editors can't have different themes; tests leak state into each other.

Here every editor owns or borrows what it uses: its `Document`, its `Theme`, its
`Language`. Sharing is explicit: two editors showing the same document hold the same
`Document` value (or the application syncs them). A registry of languages exists
(`LanguageRegistry`), but it is a value passed in, not a static.

## D7. Functional core: values and pure transitions

- `Text`, `Selection`, `Selections`, `ChangeSet`, `Decoration` are immutable values.
- Every command is a pure function `fn(&EditContext) -> Option<Transaction>` (a `ChangeSet`
  + the selections after it + how history groups it), computed from borrowed state without
  mutating. `EditorState::execute` is the one place that applies a transaction: new text,
  selections, history entry. Cloning the whole state per keystroke (history included) would
  be the purer `state -> state`, but costs O(history) per key for nothing observable.
  Helix's `Transaction` was the inspiration.
- A `ChangeSet` maps positions through an edit (`map_position(pos, Bias)`). Selections,
  decorations, folds, markers and view-state all follow edits with this one function
  (Monaco has a separate "tracked range" mechanism per feature).
- Mutation is allowed where it is an implementation detail with no observable sharing
  (caches: tokenizer states, layout galleys).

## D8. Commands are an enum, not string ids; no context keys

Monaco runs actions by string id (`editor.getAction('editor.action.commentLine')`) and gates
them with `when` clauses on string context keys. Typos fail at run time, arguments are `any`.

Here `Command` is an enum (`Command::MoveLines(Direction::Up)`, `Command::Type(String)`…).
Each command is a function of the state, so "is this command available" is just a function
too (`command.is_available(&state)`), no context-key language. Keybindings map a `KeyChord`
(sequence allowed, for Ctrl+K Ctrl+C) to a `Command`; a `Keymap` is a value an application
can extend or replace. Every command also has a stable `name()` for settings files and
the command palette.

## D9. Language services: traits returning data, called by the application

Monaco: `registerXProvider(languageId, provider)` into a global registry, providers return
promises, the editor decides when to call them.

Here a `LanguageServices` trait with one method per feature (`completions`, `hover`,
`definition`…), each returning plain data and defaulting to "nothing". The editor asks
through the trait; an LSP client is one implementation. Async: requests carry the document
version, results for an older version are dropped. Done after the core (P2).

## D10. Events: the widget reports what happened, no listener soup

Monaco has ~40 `onDidX(listener) -> IDisposable` events and you must dispose each.
Here `CodeEditor::show(ui, &mut state) -> EditorResponse` returns what happened in that
frame: `text_changed`, `selection_changed`, `scrolled`, the `Transaction`s applied, the
mouse target clicked (gutter line, glyph, text position…). The application reacts with
plain `if`s. Nothing to unsubscribe.

## D11. Decorations are typed data, not CSS class names

Monaco decorations carry CSS class names (`className: 'blame-shaded'`) whose look lives in
a style sheet elsewhere; `deltaDecorations(oldIds, new)` makes callers juggle string ids.

Here a `Decoration { range, kind }` where the style is data: background / foreground
colors or theme roles, underline style (squiggle, dotted, solid), whole line, gutter
glyph, line-number color, overview-ruler mark. Callers keep a `DecorationSet` (a value
they own, mapped through edits), and replace it wholesale when they recompute; no ids.

## D12. Options: small typed structs with defaults, no 200-key bag

Monaco's `IEditorOptions` is one flat bag of ~180 optional keys, some taking
`boolean | 'on' | 'off' | 'relative' | function`. Here: `EditorConfig` groups
`Display` (line numbers, whitespace, rulers, guides, wrap…), `Editing` (tab size,
auto-closing, auto-indent…), `Scroll`, `Cursor`, each a struct with `Default`; every
choice is an enum (`LineNumbers::Relative`), no stringly types and no overloaded booleans.

## D13. Syntax highlighting: syntect + two-face grammars, behind a trait

- Diff views must highlight any file. Syntect reads Sublime/TextMate grammars;
  `two-face` bundles bat's ~200 grammars (TypeScript, TOML, Dockerfile… which syntect's
  defaults lack). Pure Rust regexes (`fancy-regex`), no C build.
- Tokenizing is line by line with a saved state per line, like Monaco's tokenizer and
  syntect's own model: an edit re-tokenizes from the edited line until the state
  matches the cached one again.
- Behind a `Tokenizer` trait so tree-sitter can be added (better structure for folding,
  smart select, sticky scroll), the way Zed and Helix do it.
- Rejected: writing a Monarch interpreter first (Monaco's format, but few grammars outside
  Monaco); tree-sitter first (one crate per language, harder to cover "any file" for diffs).
- Since D22, TextMate grammars only highlight the languages without a bundled tree-sitter
  grammar (`textmate.rs`).

## D14. Diff: `imara-diff` (Myers) for lines, our own refinement inside hunks

- Myers with a line post-processing heuristic is git's default (`diff.algorithm` defaults to
  myers, plus its indent heuristic), so hunks look like `git diff`'s. Histogram was the first
  choice, but imara-diff's histogram took 467 ms on a 100k-line file of distinct lines where
  Myers takes 1.6 ms (`crates/rustext-diff/tests/performance.rs`). Patches don't depend on
  the algorithm: `git apply` takes any valid diff (`tests/git_apply.rs`).
- Inner (char / word) changes are computed per changed hunk with the same library on
  word tokens, then on chars, as Monaco's `charChanges`.
- Results are data (`LineDiff { hunks: Vec<Hunk> }`, each with `inner_changes`), and the
  aligned side-by-side layout, the inline layout and the collapsed unchanged regions are
  pure functions of it. The widget only draws them.

## D15. Rendering text: egui galleys per visible line

Only visible lines are laid out (`LayoutJob` with token colors), egui caches galleys by
content. Columns ↔ x go through the galley, not `column * char_width`, so wide chars,
tabs and ligatures are placed right. Monospace is not assumed in the core.

## D16. Licensing

GPL-3.0-or-later like gitgud, so code can move between the two freely. Easy to relicense
while the author is the only contributor.

## D17. Editors paint display rows, not lines

`CodeEditor` paints a list of display rows (`rustext_core::display::DisplayLayout`): a line of
its text, padding, one collapsed row standing for hidden lines, or a line of a *foreign* text.
Without a layout it is one row per line.

- The diff editor is two plain code editors given aligned layouts (padding where a side has
  no line, collapsed unchanged regions); the inline view is one editor whose removed lines
  are foreign rows from the old text. No second rendering path, no diff-specific widget code
  beyond wiring (Monaco needs view zones for the same).
- Folding and word wrap will be more layouts of the same kind (hidden lines; a line split in
  several rows), Zed's "display map" idea kept to a flat `Vec` of rows: KISS until a 1M-line
  file needs a tree.
- What to show is computed by pure functions (`rustext_diff::display`), tested without UI.

## D18. Partial staging: one rule for every hunk shape

Gitgud's patch builder had five cases (pure insertion, pure deletion, equal and unequal line
counts…), and could not stage a deletion selected in the new side. `rustext_diff::patch` uses
the rule GitHub Desktop uses: for staging, unselected removed lines become context and
unselected added lines are dropped; for reverting (unstage / discard, `apply -R`), the other
way round. `tests/git_apply.rs` applies every subset of changed lines of nine text pairs with
the real `git apply --unidiff-zero` and checks the result.

## D19. No whole-text work per keystroke

Anything computed every frame or every edit reads only the visible lines, a bounded
neighbourhood of the cursor, or the part of a cache an edit touched. Whole-text passes happen
on explicit actions (fold all, replace all, a new diff) or behind a budget (the highlighter).

- Commands report `Outcome::edited_lines` (first line, old last line, new last line per change
  set). Caches keyed by lines shift with `EditedLines::map_line` and recompute only what the
  edit touched (folded blocks, plain-text find matches).
- Fold markers ask `is_fold_header(line)` per visible line; only folded blocks know their
  extent. Indent guides cover the visible lines. `HiddenLines` are disjoint sorted ranges
  (binary search).
- `crates/rustext-egui/tests/performance.rs` (ignored, run in release) measures a 100k-line
  file: idle 0.4 ms, typing 0.5 ms (at the end of the file too), typing with 20 000
  folds 0.7 ms, typing with the find widget open on 20 000 matches 4.7 ms, fold all 37 ms,
  Ctrl+End 12 ms (the bracket line states of 10 000 lines, the per-frame budget; the next
  frames average 3.6 ms while the states of the lines above catch up). Highlighted
  with tree-sitter (D22): typing 1.6 ms (fold markers from the tree included), at the end
  5.4 ms, Ctrl+End 15 ms; the first parse
  (~450 ms) runs on its thread while frames take 0.4 ms. Run it after touching anything
  per-frame; a regression there is a bug. kittest keeps AccessKit on, so these include the
  screen reader text runs (~0.15 ms a frame), which an application without a screen reader
  doesn't build.

## D20. Word wrap: continuation rows, column-based breaking

- A wrapped line is one `RowContent::Line(line)` row for its first segment and one
  `RowContent::Wrapped { line, start_column }` row per continuation. Everything that already
  works on rows (folding, padding, scrolling, the gutter) keeps working; a row paints the
  segment of its line from its start column to the next row's.
- Breaking counts visual columns (tabs to tab stops, East Asian wide chars as two), breaking
  after the last whitespace or separator that fits, else inside the word, like Monaco's
  `wordWrapBreakAfterCharacters`. It assumes the editor's monospace font; a proportional
  font would need galley-measured breaks.
- Breaks are cached per line and follow edits through `EditedLines` (D19): only edited lines
  are wrapped again; a width change wraps everything (an explicit, rare event).
- Diffs wrap too (Monaco's `diffWordWrap: 'inherit'`): each side's editor wraps its lines
  under the layout it is given (`wrap_under_given_layout`), and the diff editor lays the
  rows out from those points the next frame: an aligned pair of lines takes the rows of the
  longer one, the other side padded. Removed lines of an inline view are the old text's,
  painted as foreign rows: they don't wrap.
- Up/Down move by visual row when wrapping, as in VS Code: the widget handles them (it knows
  the rows), keeping the visual column within the row in `Selection::preferred_visual_column`.
  The core's line-based vertical motion stays for unwrapped views.

## D21. Brackets in strings and comments: a lexer from the language configuration

Bracket colors and matching ignore brackets inside strings and comments, as Monaco does, but
without asking the highlighter (which is budgeted, lazy and behind `LineStyler`): a small
lexer (`rustext_core::lexical`) reads the comment markers and quotes of the
`LanguageConfiguration`, line by line, carrying a `LexicalContext` (code, block comment,
string) from one line to the next.

- `string_quotes` open strings that may span lines (Rust, Python's `"""`, JS templates);
  `char_quote` only opens a char literal when one follows (`'x'`, `'\n'`), so a Rust
  lifetime `'a` stays code. Plain text has no strings (an apostrophe in prose opens nothing).
- `BracketLineStarts` caches the depth and context at each line start, follows edits like
  the highlighter (D19) and is shared by colorization and matching, so matching backwards
  reads the states of earlier lines instead of guessing.
- Accepted: raw strings (`r#"..."#`), nested comments and heredocs are not understood.
  Where a tree-sitter grammar is bundled, its tokens replace the lexer (D27).

## D22. Tree-sitter where a grammar is bundled, TextMate grammars elsewhere

`SyntaxHighlighter` stays the one type applications use; it parses with tree-sitter when the
language has a bundled grammar (18 crates: Rust, Python, JS, TS/TSX, JSON, Go, C, C++, Bash,
HTML, CSS, TOML, YAML, Java, C#, Ruby, Lua) and falls back to syntect (D13) for the ~200
others, so diffs of any file stay highlighted. Each grammar is a cargo feature (D39).

- Highlighting runs the grammar crate's `highlights.scm` over the lines being painted, in
  blocks of 32 lines (one query per block, not per line). A smaller node wins over the node
  holding it; of two patterns capturing one node, the first wins (tree-sitter-highlight's
  rule). Capture names map to TextMate scopes (`function.method` → `entity.name.function`),
  so every theme, built-in or `.tmTheme`, keeps working.
- Parsing runs on a thread per highlighter: an incremental parse of a 3 MB Rust file takes
  ~11 ms whatever the edit (measured in `crates/rustext-syntax/tests/performance.rs`), too
  much for every keystroke's frame (D19). Until the new tree arrives, lines are highlighted
  from the previous tree edited to match the text (`Tree::edit` shifts its nodes); edits made
  while a parse runs are replayed on its tree. A frame waits up to 3 ms for a parse whose
  previous run fit in that time, so small files are highlighted in the frame that edited them.
- `LineStyler::text_edited` hands the styler each change set with the text before it, so it
  can edit its tree; `LineStyler::enclosing_syntax_node` gives smart select the node holding
  a selection. Both have defaults, so other stylers ignore them.
- Folding (`FoldingStrategy::Auto`, the default) asks the tree for the fold a line starts:
  a bracketed node (`{…}`, `[…]`, `(…)`) folds from its opening line; a node ending with a
  bracket doesn't (`if {…} else {…}` folds through its two blocks, as rust-analyzer's folding
  ranges do); another multi-line node (Python `def`, Ruby `def…end`, a comment, an HTML
  element) folds unless it is the last named child of a construct started earlier (Python's
  `block`). The last line stays visible when it only closes (`}`, `end`, `</div>`).
  Without a grammar, folding is by indentation, as before.
- Go to Symbol (Ctrl+Shift+O) asks the services first (an LSP server knows more), and runs
  the grammar crate's `tags.scm` when they have nothing: `@definition.*` captures named by
  `@name`. The command palette and the symbol list are one fuzzy list (`PaletteMode`).
- Queries come from the grammar crates (MIT). Helix's and nvim-treesitter's are richer but
  MPL/Apache files with their own conventions (`#set!`, `inherits`); vendoring them is a later
  choice. Injections (JS in HTML, code in Markdown) aren't run yet.
- Rejected: `tree-house` (Helix's highlighter): it loads grammars as shared libraries at run
  time and has its own bindings; the published grammar crates link statically with the
  official `tree-sitter` crate. `tree-sitter-highlight`: it highlights a whole `&[u8]`, not
  a range of a rope.

## D23. LSP messages are `lsp-types` values

The client builds and reads `lsp-types` structs instead of hand-written JSON: one generic
`ask::<R: Request>(text, key, R::Params) -> Reply<R::Result>` sends any request and parses its
answer, keyed by `R::METHOD` and the text revision and position asked about. A result that
doesn't parse counts as empty, like a server that has nothing to say.

- The protocol's shapes (`CompletionResponse` as a list or an array, three `HoverContents`,
  `GotoDefinitionResponse` links, `documentChanges` operations) are enums the compiler
  checks, not `value["key"]` lookups that return null on a typo.
- The fake server stays hand-written JSON on purpose: it checks the wire format independently
  of the types the client uses. `tests/rust_analyzer.rs` (ignored, needs `rust-analyzer`)
  checks that a real server's answers parse.
- Rejected: `async-lsp`/`tower-lsp` (async runtimes for servers; the client is poll-based, D9).

## D24. Fuzzy matching with `nucleo`, search with `regex-cursor`

Both come from Helix's authors and are published as standalone crates.

- `FuzzyQuery` wraps a `nucleo_matcher` atom and its matcher, so one query scores many
  candidates (completions, palette entries) without allocating. Case is ignored, prefixes
  are preferred; equal scores put the shorter label first.
- `find_matches` runs a `regex-cursor` regex over the rope's chunks: nothing is copied, and
  match offsets come back as bytes of the rope, converted to chars by the rope in O(log n).
  The `regex` crate stays for expanding `$1` groups in one match's replacement, from the same
  pattern (`SearchQuery::regex_pattern`).

## D25. Code lenses are rows the application fills, clicks are reported

`CodeEditor::code_lenses(&[CodeLens { line, label }])` puts a row above each line with
lenses, its labels aligned with the line's indentation. A click sets
`EditorResponse::clicked_code_lens` to the lens's index in that slice; the application runs
what it means (gitgud: stage a hunk, show a commit). No command ids, no resolve step: Monaco's
`CodeLensProvider` returns command ids to look up in a global registry (D8).

- The lens row is `RowContent::CodeLens(line)` in the editor's own layout (folds, wraps), so
  scrolling, clicks below it and hidden lines work as for any row; a layout an application
  passes (diffs) has no lens rows.
- Lenses come every frame from the caller (like decorations); keeping them on the right line
  across edits is the caller's job (recompute, or map through `Outcome::applied_changes`).
- The language services' lenses (`LanguageServices::code_lenses`, LSP `codeLens` then
  `codeLens/resolve` for each lens without a command) show after the application's, asked
  once the text rested 0.3 s (not on every keystroke); until the next answer they follow
  their line's text through edits. Their click is a `CodeLensAction`: `ShowLocations`
  opens the references list ("3 implementations": a command whose third argument is a list
  of locations, as VS Code's `editor.action.showReferences`), `Run(ServiceCommand)` is
  handed to the application as `EditorResponse::service_command` (a name and JSON
  arguments: it alone can run a test or a debugger). The LSP client announces the
  client-side commands the editor runs itself (`rust-analyzer.showReferences`), as
  rust-analyzer only sends the lenses whose command the client can run.

## D26. Other documents: the services name them, the application opens them

`definition` and `references` answer `Location { document: Option<String>, range }`:
`None` is the edited document, `Some` another one, named as the services name it (the LSP
client: its file URI). The editor shows one document, so going to another one ends as
`EditorResponse::open_request`; the application opens it (gitgud: in its file view).

- Ranges are in chars in every document (D5): the LSP client reads another file once per
  answer to convert its UTF-16 columns, and keeps the server's columns when it can't.
- F12 and Ctrl+click are requests answered on a later frame, like Find References: a real
  server rarely answers in the frame that asked. An edit before the answer drops it.

## D27. Brackets from the syntax tree's tokens, the lexer meanwhile

Where the styler parses the text (D22), a bracket is code when it is part of a bracket token
of the tree: `LineStyler::code_brackets` answers the columns of a line's bracket tokens, and
`BracketScanner` turns them into the same `LineScan` the lexer (D21) gives, so depths,
colors, matching and the bracket pair guide are unchanged and need no tree of their own.

- Bracket tokens are found once per grammar: its anonymous node kinds of at most three
  punctuation chars holding a bracket (`(`, `${`, `$((`, `[[`), queried in aligned blocks of
  256 lines cached until the tree changes. Brackets inside strings, raw strings, nested
  comments, heredocs and markup text belong to other tokens and are not captured.
- Only a tree matching the text answers (`SyntaxBrackets::Parsing` otherwise): an edited tree
  knows nothing of a bracket just typed. Meanwhile the lexer answers, and
  `BracketLineStarts` remembers the first line it scanned so; once the tree is parsed, the
  states after that line are computed again from it.
- A grammar without bracket tokens (HTML) has its `text` nodes queried instead: brackets of
  prose pair, those of attribute values don't; its scripts' come from their own tree (D29).
  Matching still counts brackets
  rather than following tree nodes, as Monaco does: it stays the same for both sources and
  works in broken code.
- Cost: steady typing is unchanged; the bracket states of a whole 100k-line file (after
  Ctrl+End) take ~25 ms frames for ten frames instead of ~16 ms.

## D28. Quality gates are Rust-native tools, no Sonar

CI fails on: rustfmt, clippy `-D warnings`, unused dependencies (`cargo shear`), source files
over 500 lines before their test module (`scripts/file_size.sh`), and tests (nextest, plus
doctests) on Linux, Windows and macOS. Weekly, `cargo mutants` runs on the pure crates (core,
diff, syntax) and uploads the mutants no test kills. Renovate opens grouped dependency updates.

- Files over the limit are pinned in `scripts/file_size_baseline.txt` at their current size:
  they may shrink, never grow, and leave the list once they fit. Splitting one means running
  `scripts/file_size.sh --baseline`.
- The complexity lints (`clippy.toml`: 60 lines, 5 arguments, nesting 5, complexity 15, 3
  bools) are pinned the same way: each function or struct over them when they came carries
  `#[expect(clippy::…, reason = "predates the complexity lints (D28)")]`. New code meets them;
  an `expect` fails once its item is brought under the limit, and is then removed.
- Sonar's Rust analysis mostly re-reads clippy's; its dashboards don't pay for a second
  service. Randomized tests (`random_commands`, `random_diffs`, `random_events`) stay
  hand-rolled and seeded; proptest would only add shrinking.

## D29. Embedded languages are layers parsed over the host's parts

A tree-sitter grammar may come with an injection query (HTML's: `<script>` is JavaScript,
`<style>` CSS). The background parser parses the text, runs that query on the tree, then
parses each embedded language over the captured parts only (`Parser::set_included_ranges`),
all the parts of one language in one tree, as Helix's combined injections: the scripts of a
page share their names, and one tree per language reuses its previous tree incrementally.

- `TreeHighlighter` holds layers: the text's own (first) and one per embedded language with a
  bundled grammar (`registry.grammar`); edits are applied to every tree.
- What is read from a tree is cut to the byte ranges it was parsed over
  (`Tree::included_ranges`), so a node of a combined tree spanning two scripts never colors
  the markup between them. Of two captures, an embedded language wins over the host.
- Brackets, symbols (Go to Symbol finds a script's functions), folds and smart select read
  every layer: smart select takes the smallest node of any layer, folds the one reaching
  furthest.
- One level only: an embedded language's own injections (JS regexes, JSDoc) are not followed.
- Markdown, Vue and Svelte stay with their TextMate grammars, which embed fenced code and
  scripts already (D13).

## D30. Moved code: blocks of removed lines found again among added ones

With `DiffOptions::detect_moves` (off by default, as Monaco's `experimental.showMoves`), the
line diff looks for blocks removed in one hunk and added in another: `LineDiff::moves`.

- Lines compare by their trimmed content, so a block moved into a `mod` or out of an `if` is a
  move. Going down the removed lines, each takes the longest run of equal added lines in
  another hunk that no earlier block took. A move has at least 3 lines and 20 chars that
  aren't whitespace (a `}` and a blank line match anywhere); a line with more than 64 equal
  added lines starts no move (cost stays linear).
- A hunk's own lines are not a move of themselves: lines re-indented in place stay a change.
- Shown as data the editors already paint: moved lines get `DiffColors::moved_line` instead of
  red/green, and a code lens row above each block on both sides ("Moved to line 12" /
  "Moved from line 3", D25), padded on the other side to keep rows aligned. A click on one
  puts the other side's cursor at the other end. Inline, only the new side has lenses (the
  removed lines are foreign rows there), and its lens is a label.
- Moves inside a moved block (changed lines within it) are not diffed again, unlike Monaco.

## D31. Folding in diffs: the editors keep the folds, the layout leaves their rows out

A diff's editors are given their rows (D17), so they can't hide folded lines themselves. They
fold anyway (`CodeEditor::fold_under_given_layout`): fold markers in the gutter, the fold
actions, the folded blocks in their `EditorView`, the hidden lines for motions. The diff
editor reads both views' folded ranges into `Collapsing` (`old_folds`, `new_folds`), and the
layouts leave out the rows after a fold's header up to the row of the first line after it.

- The rows between with no line of the folded side (the other side's removed or added lines)
  go with them, so both sides stay aligned: folding a function on the new side hides the old
  side's lines beside it too.
- Inline, only the new side's folds apply (the old lines are foreign rows).
- A fold changes the layout's key: the rows are laid out again on the next frame, as after a
  wrap.

## D32. Suspicious characters: invisible ones and ASCII look-alikes, boxed

`rustext_core::unicode::suspicious_chars` finds, on one line, the characters Monaco's
`unicodeHighlight` points out; the editor boxes those of the visible lines (a decoration, so
no state) and its hover names them (`U+0430 'а' looks like ASCII 'a'`).

- Invisible (on by default): format and bidi controls (Trojan Source), zero width and odd-width
  spaces, fillers, variation selectors, tags; not those of an emoji sequence (D43).
- Ambiguous (on by default): a table of Cyrillic, Greek and Latin letters drawn like ASCII
  ones, punctuation drawn like ASCII punctuation (the Greek question mark for `;`, `−` for
  `-`), and the fullwidth forms of ASCII. A look-alike letter is pointed out only in a word
  made of ASCII and look-alikes (`pаypal`, `ехес`): a word with other letters of its script
  (`привет`) is text in that language. Monaco uses Unicode's confusables per locale; a small
  table with this rule gives the same answers in code without the 2 MB of data.
- Smart quotes and dashes are not in the table: they are common in comments and strings and
  harmless in code (they don't compile as quotes).
- Strings and comments are checked like code, as Monaco does in an untrusted workspace.
- `non_basic_ascii` (off) points out every other character; `allowed_characters` exempts some.

## D33. Region markers fold in any language; a click on a folded line's `⋯` unfolds it

`rustext_core::fold_markers` reads `#region` / `#endregion` comments (after `//`, `/*`,
`<!--`, `--`, `;`, `%`, `'` or a bare `#`, the `#` optional: `// region: name` works too). One
rule for every language instead of Monaco's per-language `folding.markers` regexes: the
markers look the same everywhere, and a regex table per language is configuration nobody
edits.

- A marker region wins over the indentation or syntax range of the same header line, and the
  end marker's line is hidden with the region (VS Code does so: the end marker says nothing
  once folded). Nested regions match by depth; a start without an end folds nothing.
- Fold all folds marker regions too (Monaco's `foldAllMarkerRegions` is the same as fold all
  here: one command less).
- A click on the `⋯` label after a folded line unfolds it; with
  `ViewConfig::unfold_on_click_after_end_of_line` (off, as in Monaco) any click past the
  folded line's end does.

## D34. Linked editing: the edit runs with a mirrored cursor in the paired tag name

With `EditingConfig::linked_editing` (off, as in Monaco), typing name chars or deleting a char
in a tag name does the same in its pair: `EditorState::execute` adds a cursor at the same
place in the other name, runs the ordinary multi-cursor edit, and keeps only the user's cursor
in the transaction. The two names change in one undo step, and undo restores one cursor.

- `rustext_core::linked_editing::tag_pair_names` reads the tags from the text: no language
  service, so HTML, XML, JSX and Vue get it alike. Comments, `<script>` and `<style>` content
  are skipped, void elements (`<br>`) and `<x/>` have no pair, quoted attribute values may
  hold `>`. Pairs match by name and depth; a stray tag of another name doesn't break them.
- An empty name (`<>` … `</>`) pairs too, so a name deleted to retype it stays linked.
- Anything else (a space, `>`, a backspace at a name's start, several cursors) edits once:
  the name ends there, as Monaco's word pattern ends its linked ranges.
- No `LanguageServices` hook for LSP's `linkedEditingRange` yet: tags were the case to cover.

## D35. Minimap marks: find matches, selections and decorations with a minimap color

The minimap colors spans behind its text: find matches, non-empty selections, and decorations
with `Decoration::minimap` set (`with_minimap(color)`; `code_editor::diagnostic` sets it in its
severity's color, as Monaco's markers do).

- One color per decoration, painted inline over the range's columns (at least one column, so
  a one-char diagnostic shows). Monaco's `position: Gutter` (a bar left of the minimap) is
  left out: diff rows already show their color across the row.
- Only the marks on the minimap's shown lines are painted, so a thousand matches cost nothing
  off screen.

## D36. Releases: crates.io, one shared version, release-plz from conventional commits

The crates are published to crates.io (`rustext-demo` is not), so a version never changes once
out, GitCraft depends on `rustext-egui = "0.x"` rather than a git revision, and its Dependabot
opens the updates.

- One version for every crate (`[workspace.package]`, `version_group` in `release-plz.toml`) and
  one `vX.Y.Z` tag: the crates are used together, and a host pins them together.
- release-plz opens a release pull request on each push to `main`, the bump read from the
  conventional commits (`feat!` / `BREAKING CHANGE` breaking) and checked by `cargo-semver-checks`;
  it merges itself once CI passes (D53), which publishes in dependency order, tags, and creates the release with `CHANGELOG.md`'s
  entry. `playground.yml` then adds the six playground binaries to that release, after checking
  that the tag matches the workspace version.
- The `CARGO_REGISTRY_TOKEN` secret publishes to crates.io; `RELEASE_PLZ_TOKEN` replaces
  `GITHUB_TOKEN` so the release pull request runs CI and the tag starts `playground.yml`.
- The release pull request's own CI run is the release's test: `ci.yml` skips its rebased commit
  on `main` (`chore: release v…`, the same tree), and publishing skips cargo's rebuild of each crate
  (`publish_no_verify`). The cost: a package missing a file it builds from would reach crates.io.
  No published crate includes a file from outside its directory.

## D37. GitCraft's egui fork: a cargo feature, checked in CI against GitCraft's revision

GitCraft ships with storytold's egui fork, patched over egui 0.37. Where the fork's API differs
from stock egui so that no code compiles against both (its `IMEOutput` gained an owner, a context
generation and surrounding text, with no constructor stock egui has), rustext-egui uses the
fork's API behind the `storytold-egui` feature, which GitCraft enables.

- release-plz runs no semver check on rustext-egui: `cargo-semver-checks` builds every feature,
  and this one cannot build without the fork. The other crates are still checked; a breaking
  change in rustext-egui must be marked by hand (`feat!` or a `BREAKING CHANGE:` footer).
- The published crates keep stock egui: crates.io and docs.rs build without the feature, and a
  `[patch]` never reaches a dependent anyway.
- `scripts/check_egui_fork.sh` (CI's `egui-fork` job) builds and tests rustext-egui with the
  feature against the fork, patched on the command line only. Its `EGUI_FORK_REV` follows
  GitCraft's `[patch.crates-io]`: GitCraft says when the fork moves.
- The custom editor reports through the fork's `ImeContextTracker`, one per editor in egui's
  memory, with the cursor's line as surrounding text and the conservative `ImeChangeCause::Other`.

## D38. rustext-egui turns on no egui feature

The workspace depends on `egui = { version = "0.37", default-features = false }`, and rustext-egui
asks for no egui feature. The host picks them: GitCraft loads its own fonts (`fonts.rs`,
`monochrome_emoji_fonts`), and the playground gets `default_fonts` through eframe's defaults.

- Only rustext-egui's tests turn on `default_fonts`, as a dev-dependency, which never reaches a
  dependent.
- `scripts/egui_features.sh` (in `check.sh` and CI) fails when a normal dependency of
  rustext-egui enables any egui feature, `default` included. egui 0.37's `default` is empty
  today; the check keeps it so if a later egui or fork fills it.

## D39. Tree-sitter grammars are cargo features of rustext-syntax, picked by the host

Each bundled grammar is one compiled C library: GitCraft builds for three platforms with
`lto = "fat"`, and all 17 would slow its CI and grow its binary. So rustext-syntax has one feature
per grammar (`rust`, `python`, `javascript`, `typescript` (with TSX), `json`, `go`, `c`, `cpp`,
`bash`, `html`, `css`, `toml`, `yaml`, `java`, `c-sharp`, `ruby`, `lua`) plus `all`, its default.

- A language without its grammar feature is highlighted by its TextMate grammar (D13), as before
  D22, and has no tree-sitter folds, smart select or tags. `TREE_SITTER_LANGUAGES` lists only the
  enabled grammars.
- `cpp` also turns on `c`, and `typescript` turns on `javascript`: their highlight queries extend
  those grammars' queries.
- The tree-sitter runtime itself (one small C library) is always built: the tree code is not
  behind a feature, which keeps one code path.
- The other rustext crates depend on rustext-syntax with `default-features = false` (in
  `[workspace.dependencies]`), so the host's own rustext-syntax dependency decides: plain
  `rustext-syntax = "0.1"` gets every grammar, GitCraft lists the ones it wants after
  `default-features = false`. Their tests, and the playground, ask for `all`.
- The tests that parse need `all`. `scripts/grammar_features.sh` (in `check.sh` and CI) builds
  rustext-syntax without any grammar and runs its tests there, and fails when rustext-egui or
  rustext-workspace turns on a rustext-syntax feature.

## D40. A diff document can show the host's diff

GitCraft stages, stashes and reverts through Git's own hunks, so its diff view must show exactly
those hunks, or the line numbers it sends to `git apply` stop matching what the user picked.
`DiffDocument::with_diff(old, new, diff)` and `set_diff(diff)` take the host's `LineDiff`.

- While the diff is the host's (`is_diff_from_host()`), rustext computes none: not on
  `DiffOptions` changes, not after edits. The host diffs the edited text again and calls
  `set_diff`; `DiffResponse::diff_changed` stays false, and the edit shows in the sides'
  `EditorResponse`s.
- `set_texts` goes back to rustext's diff: new texts make the old host diff wrong. A host
  showing its own diff calls `set_diff` after it.
- The line ranges must fit the texts, but drawing a diff that doesn't (the file changed on disk
  before Git's diff came back, or an edit not diffed yet) doesn't panic.
- Ignore-whitespace diffs are then Git's (`-w`), not `DiffOptions::ignore_trim_whitespace`.

## D41. Git's unified diff read as a `LineDiff`

`rustext_diff::unified_diff(patch, old, new, options)` reads the `git diff` of one file into the
`LineDiff` that `DiffDocument::set_diff` shows (D40), so a host diffing with Git shows Git's hunks.

- Any context size and `-w` work: each run of removed and added lines is a rustext hunk, so a Git
  hunk with context lines between its changes gives several.
- Removed and added lines must be the texts' own lines, or it fails with `LineMismatch`: the file
  changed after Git diffed it, and the host should diff again rather than show wrong lines.
  Context lines are not checked, since with `-w` they may come from either side.
- File headers before the first `@@` are skipped. A second file's diff is an error: one call per
  file.
- Inner changes and moves are computed on top with `DiffOptions`, as `diff_lines` does;
  `ignore_trim_whitespace` doesn't apply.
- `tests/git_unified.rs` reads real `git diff` output (`-U0`, `-U1`, `-U3`, `-w`) and checks the
  hunks rebuild the new text.

## D42. Picked lines numbered in Git's hunks

`rustext_diff::git_hunk_picks(patch, selection)` numbers a `LineSelection` (rustext's form, with
lines of the old and new texts) in the Git patch `unified_diff` read: one `GitHunkPick` per Git
hunk with picked lines, holding the hunk's index and the indices of the picked lines in its body.
That is what a host building its own partial patches from Git's hunks keeps (GitCraft's
`picked: (usize, Vec<usize>, usize)`).

- A body counts every line after the `@@` header, context lines and `\ No newline at end of file`
  lines too, in Git's order: a change's removed lines before its added lines.
- It reads the patch again rather than keeping Git's hunks in `LineDiff`: rustext's hunks are one
  per run of changes (D41), and only the host that has the patch needs Git's numbering. Both
  functions walk the patch with the same code, so they agree on it.
- Unchanged lines in the selection (a cursor on a context line) pick nothing.
- `tests/git_unified.rs` checks, on real `git diff` output, that picking every changed line picks
  exactly the patch's `-` and `+` lines.

## D43. Emoji sequences are not invisible characters

An emoji's joiners (U+200D), variation selectors (U+FE0E, U+FE0F) and tags draw nothing of their
own, but they are part of what is seen: `🏳️‍🌈`, `❤️` and `🏴󠁧󠁢󠁳󠁣󠁴󠁿` show as one picture. Boxing them (D32) was noise
on every emoji. Monaco skips every character of a run it takes for emoji; rustext checks each
one against the neighbours its kind needs, from Unicode's emoji properties
(`unicode-properties`, already in egui's dependencies):

- a variation selector after an emoji or a symbol with an emoji form (`❤`, `⚠`, `↩`), or after
  `0`–`9`, `#`, `*` when a keycap `⃣` follows;
- a joiner between two emoji, the first one possibly with a selector or a skin tone;
- tags only as a subdivision flag: `🏴`, lowercase letter and digit tags, the cancel tag.

So the same characters stay boxed where they hide something: a joiner inside a word (`a‍b`, two
different identifiers that look the same), a selector after a letter, or tags after a letter
(text hidden from the reader but read by tools, "ASCII smuggling"), which a whole-run rule
would miss once the run starts with an emoji.

## D44. Hunk headers carry the host's actions

The host names its hunk actions (`DiffEditor::hunk_actions(&["Stage hunk", "Discard"])`) and
each hunk gets a header row with them, above its first row, on the new side (padding beside it
on the old side). A click comes back as `DiffResponse::hunk_action`: the action's index, the
hunk's index, and its old and new `LineRange`s, so the host builds its patch
(`LineSelection::hunk`, `build_patch`) without looking the hunk up. Monaco has no hunk headers:
gitgud added its actions to the context menu, a step away from the hunk they act on.

- A header is a code lens row (D25) on the hunk's first new line, the line after it for a
  deletion, so it is painted, hovered and clicked like the other lenses, and a moved block
  starting the hunk shares its row (D30). Without actions there is no header row.
- The header has no `@@ -12,3 +12,4 @@` text: the gutter already numbers the lines, and the
  hunks are rustext's change blocks, which a Git hunk with context lines can hold several of.
  Acting on the block under the header is the finer unit; `git_hunk_picks` (D42) numbers its
  lines in Git's hunks when the host needs them.
- `Collapsing::hunk_headers` asks the layouts for the header rows: they are part of what the
  rows were built from, as the folds are.

## D45. Per-line merge picks are a choice beside resolutions

GitCraft's merge tool resolves a conflict line by line, with a check box per line of each side
(`Pick { a: Vec<bool>, b: Vec<bool> }`). rustext keeps that as `rustext_diff::merge::LinePicks`
(one flag per line of each side), and `MergeDocument` stores either a `Resolution` or picks per
region.

- The region becomes ours' picked lines, then theirs', each in their order, as GitCraft writes
  it. A picked last line without a line break gets one when a picked line follows it.
- Nothing picked is a decision: the region becomes empty, and the conflict counts as resolved.
  `Base` puts the base back.
- `Resolution` stays `Copy` and unchanged. Picks taking whole sides are stored as that
  resolution (`Ours`, `Theirs`, `OursThenTheirs`), so the toolbar shows it chosen, and
  `line_picks` reports such a resolution as its picks: unticking one line after "Accept ours"
  keeps the other lines of ours. `Base` and `TheirsThenOurs` have no picks; a pick after them
  starts from none.
- The widget draws the check boxes in the inputs' glyph margin, over the editor (a click there
  is a `MouseTarget::GlyphMargin`), and colours picked lines as resolved. Only conflicts get
  check boxes; the API takes any region.

## D46. Copy as coloured HTML goes through the host

egui's clipboard takes plain text only (`OutputCommand::CopyText`), so the editor can't put
`text/html` there itself. With `ViewConfig::copy_with_syntax_highlighting`, a copy or cut
doesn't write egui's clipboard: the host gets the plain text in `outcome.clipboard` and the HTML
in `EditorResponse::copied_html`, and writes both (arboard's `set_html` in the playground).
Writing egui's clipboard as well would not do: egui applies its copy after the host's frame
and would replace the HTML.

- Off by default, unlike Monaco's `copyWithSyntaxHighlighting`: with it on, a host that ignores
  the response copies nothing.
- The HTML is built in rustext-core (`clipboard::styled_html`) from the styler's spans, so it
  is tested without egui: a `<div>` with the theme's foreground and background and
  `white-space: pre`, one `<div>` per line, a `<span>` per styled run. Bracket pair colors and
  decorations are left out: a paste shows the code's syntax, not the editor's marks.
- Past `copy_html_max_chars` (256K chars by default, GitCraft's 256 KB) only the plain text is
  copied: styling every line of a huge copy would stall the frame, and pastes of that size
  aren't read as formatted code.
- The HTML is built before the command runs, so a cut gets the text it deletes.

## D47. The host writes a region's text and a note on it

A host resolving conflicts with help (GitCraft asks an AI) writes a region's result itself:
`MergeDocument::set_region_text(region, text)`. It is one edit of the result, so Ctrl+Z takes it
back, and the user's selections are mapped through it rather than moved to the region (`accept`
moves the cursor because the user clicked there; the host's answer may arrive while they type
elsewhere). The region counts as decided, `RegionChoice::Text` next to
`RegionChoice::Resolution(_)` and `RegionChoice::Lines(_)` (D45): the host decided, as a click on "Accept ours" does, and the note
says how. When the replaced text ended with a line break and the new one doesn't, the line break
is added (with the region's own `\r\n` or `\n`), since a text without it would join the next
region's first line.

The note (`set_region_note`, `clear_region_note`) is the result editor's code lens above the
region's first line (D25's application lenses), not a new kind of decoration: it takes a row of
its own, follows the region through edits, and a click on it is `MergeResponse::clicked_note`
with the region's index, so the host can offer the AI's reasoning, accept or retry. Notes stay
until the host clears them: only the host knows whether a later `accept` makes its note stale.

## D48. A file with conflict markers read back as a merge

GitCraft opens its merge tool on the working-tree file when the three blobs aren't at hand.
`rustext_diff::parse_conflict_markers(text, marker_size)` reads Git's markers into the
`MergeInput` and `MergeRegion`s `MergeDocument::with_regions` takes, plus each conflict's labels.

- Lines outside conflicts are one unchanged region in all three texts; a conflict's sections go
  to their own text. Without a `|||||||` section (Git's default `merge` style) the conflict's
  base is empty, so its default resolution (`Base`) shows nothing until someone picks; with
  `diff3` / `zdiff3` it is the ancestor's lines.
- A marker is exactly `marker_size` characters (the file's `conflict-marker-size` attribute, which
  the host reads with `git check-attr`; 0 means Git's 7) then whitespace or the end of the line, as
  Git's rerere reads them, so longer runs stay text. `=======` and `|||||||` outside a conflict are
  text too (a Markdown heading underline).
- Markers out of order or a conflict without its `>>>>>>>` are an error with the line, not text:
  the marker size is wrong or the file was edited by hand, and guessing would lose lines.
- Conflicts stay conflicts even when both sides are equal: the file says so.
- `tests/git_merge_file.rs` reads real `git merge-file` output (default style, `--diff3`,
  `--zdiff3`, marker sizes 7 and 10, with a `=======` line in the texts) and checks the conflict
  count and that resolving every conflict as ours, theirs, or both gives Git's `--ours`,
  `--theirs` and `--union` text.

## D50. New lines take a line ending the host may fix

`EditingConfig::new_line_ending` says which line ending the line breaks the editor writes get:
`NewLineEnding::FromText { when_none }` (the default: the text's first line break, `when_none`
while the text has none, `Lf` by default) or `NewLineEnding::Fixed(_)` (a host preference such
as GitCraft's `editorEol`, whatever the file uses). Monaco only has the model's EOL plus
`DefaultEndOfLine` for an empty model; `FromText { when_none }` is that, and `Fixed` is the
preference Monaco lacks.

- It covers every line break a command creates: Enter, a new line above or below, copied lines,
  the final newline, and the line breaks in pasted, typed (`Command::Type`) and snippet text,
  which are rewritten to it (`LineEnding::normalized`). Normalizing pastes is new with this
  preference, and also applies by default: a CRLF paste into an LF file no longer mixes line
  endings, as in Monaco.
- Lines moved or sorted keep the text's own line ending (`Text::line_ending`): they aren't new,
  and a fixed preference must not convert an existing file's lines because they were reordered.
  Converting a file is the host's choice (it replaces the text).
- A copy joins lines with the text's own line ending: it copies the text as it is, and the paste
  normalizes anyway.
- Text the host writes (`set_text`, `MergeDocument::set_region_text`) is left as given.
- The diff and merge editors' editable sides are `EditorState`s with their own config: the host
  sets the preference on `DiffDocument::new.config` and `MergeDocument::result.config`; the
  read-only sides never write line breaks.

## D51. Ignored line endings are named once, never hidden

With Git's `core.autocrlf` a file can differ from its index version only by CRLF ↔ LF, which
marks every line as changed and drowns the real changes. `DiffOptions::ignore_line_endings`
diffs a CRLF line as its LF twin; Monaco normalizes line endings in its models, so its diff hides
the change without a word. Here the diff says it once instead:

- `LineDiff::line_ending_change` (`rustext_diff::line_ending_change`) counts the lines the diff
  calls unchanged whose line ending differs, with each text's style (LF, CRLF or mixed). The
  `DiffEditor` shows it in one row above both sides, in the code lenses' font and colour, which
  doesn't scroll away and doesn't touch the rows' alignment: "Line endings differ: CRLF → LF (12
  lines not marked as changed)". A changed line keeps its real ending but gets no inner change
  for it.
- Off by default. rustext-diff's contract is Git's: `is_identical` means Git sees no change, and
  staging every changed line gives the new text. With the option on, both stop holding for
  ending-only lines, so the host turns it on when it knows the endings are noise (`core.autocrlf`
  set, or a user's "ignore line endings" toggle).
- `ignore_trim_whitespace` already read a `\r` before `\n` as trailing whitespace (as Git's
  `--ignore-space-at-eol`); it now reports the endings it ignored the same way.
- Host diffs (D40): `unified_diff` and `DiffDocument::set_diff` (when the host's `LineDiff` has
  none) compute it from the texts, so Git's `--ignore-cr-at-eol` or autocrlf'd hunks get the
  notice too. A missing final newline stays a change in every mode.
- Patches (`build_patch`): an ending-only line is in no hunk, so no patch carries it: it stays as
  the side the patch is applied to has it, neither staged nor reverted; the lines a patch does
  carry keep their own endings. `tests/git_apply.rs` checks every selection with `git apply`.

## D52. Markdown preview: blocks that know their source lines

Monaco has no preview; VS Code renders Markdown to HTML in a webview and syncs the scroll by
guessing which line is at the top. Here the preview is a model of blocks, each knowing the source
lines it came from, drawn by an egui widget:

- A new egui-free crate, `rustext-markdown`, parses with `pulldown-cmark` (tables, task lists,
  strikethrough, footnotes) and keeps its `into_offset_iter()` byte ranges: each block (heading,
  paragraph, list item, code block, table, quote, rule) holds its `source_lines: LineRange`.
  Everything that needs no pixels (the blocks, the line ↔ block lookup, task-list toggles) is
  tested there.
- `rustext_egui::MarkdownPreview` draws the blocks with egui text layouts. Fenced code is
  coloured by `rustext-syntax` in the editor's theme, so code looks the same in both panes.
  Links and images are the host's (D6): a clicked link comes back in the response, images go
  through the host's egui image loaders.
- Beside the editor, the scroll sync follows blocks, not a pixel ratio: the source line at the
  top of the editor names the block at the top of the preview, and back. A ratio drifts as soon
  as an image or a table changes a block's height.
- Better than VS Code: a click in the preview puts the cursor on its block's source line; ticking
  a task-list box is a `Transaction` on the source (undo works); the block under the cursor is
  marked in the preview.
- The whole text is parsed again when its revision changes (about a millisecond for a large
  README, within D19's budget); laid-out blocks are cached by their content hash.
- Not `egui_commonmark`: it maps nothing back to source lines (so no block scroll sync, click to
  source or task toggles) and has to follow egui's releases, while GitCraft builds against its
  egui fork (D37).
- Math, Mermaid and inline HTML are left out; inline HTML shows as its text.

## D53. Dependency updates and releases merge themselves

Renovate opens the dependency updates and release-plz the release pull request; both merge on
their own once CI passes, so a dependency update reaches crates.io without a manual step.

- Renovate runs Monday mornings (Europe/Paris) with grouped pull requests: cargo minor and patch,
  egui, GitHub Actions. `automerge` uses GitHub's auto-merge, so a red CI leaves the pull request
  open for a fix.
- egui's types are in rustext-egui's API, so an egui minor or major update is committed as
  `feat(deps)!:` and released as a new rustext minor version (0.x). No other dependency is in the
  public API (regex 1.x aside), so their updates are patch releases.
- egui minors follow storytold's egui fork, not crates.io: gitgud patches the fork's `next` branch
  in, and a stock egui the fork isn't on yet would break it. A custom datasource reads the
  version from the fork's `Cargo.toml` on `next`; the cargo manager only proposes egui patches.
  The egui minor pull request needs code changes and a `Cargo.lock` refresh (the regex manager
  doesn't touch the lock), so it doesn't merge itself.
- `release-plz.yml` turns on auto-merge (rebase) for the release pull request it opens: every
  merge to `main` is published after one CI run, so a breaking change is marked (`feat!` /
  `BREAKING CHANGE:`) before it is merged; `cargo-semver-checks` catches most unmarked ones.
- GitHub's auto-merge only waits for required checks: `main` needs `lint`, the `test` jobs and
  `egui-fork` required (repository settings), or the pull requests would merge before CI ends.
- An update that only moves `Cargo.lock` publishes nothing: dependents resolve their own versions.
- Rejected: Dependabot next to Renovate (two bots opening the same updates).

## D54. `.editorconfig` is read by rustext-workspace, applied by the host

- `editorconfig_settings(path)` reads a file's settings with `ec4rs` (globs, `root`, nested files,
  the spec's fallbacks); `EditorconfigSettings::apply` sets `EditingConfig`'s indentation and new
  line ending. The host puts `max_line_length` in `ViewConfig::rulers` (rustext-egui's, which
  this crate doesn't depend on) and picks the folder: gitgud reads the working tree's even for a
  diff of an old commit.
- `charset`, `trim_trailing_whitespace` and `insert_final_newline` are left to the host's save.

## Inspiration (read their code, don't copy it)

| Project | Take |
|---|---|
| **Zed** (`crates/editor`, `crates/text`, gpui) | display map layers: buffer → folds → tabs → wraps → blocks (view zones) → display rows |
| **Helix** (`helix-core`) | `Transaction` / `ChangeSet` / `Selection` as values, `map_pos` with association, ropey |
| **Lapce** (`lapce-core`, floem) | rope deltas, the editor view split from the document |
| **Xi** | rope + delta as the editing primitive |
| **Kakoune** | selections first; anchor/head naming |
| **VS Code / Monaco** | the feature set and keybindings users expect; diff alignment with padding zones |
