# rustext

[![CI](https://github.com/zeuros/rustext/actions/workflows/ci.yml/badge.svg)](https://github.com/zeuros/rustext/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rustext-egui.svg)](https://crates.io/crates/rustext-egui)
[![docs.rs](https://img.shields.io/docsrs/rustext-egui)](https://docs.rs/rustext-egui)
[![MSRV](https://img.shields.io/badge/rustc-1.90+-blue.svg)](Cargo.toml)
[![License: GPL-3.0-or-later](https://img.shields.io/crates/l/rustext-egui.svg)](LICENSE)

A code editor and diff editor in Rust, with Monaco's feature set and without its design
mistakes. Built to replace Monaco in [gitgud](https://github.com/zeuros/gitgud) when it moves
to full Rust.

```
cargo run -p rustext-demo --release                 # the playground
cargo run -p rustext-demo --release -- some/file.rs # open a file
cargo run -p rustext-demo --release -- --diff old.rs new.rs
```

Builds of the playground for Linux, Windows and macOS (x64 and arm64) are the artifacts of the
[Playground workflow](.github/workflows/playground.yml), and are attached to `v*` releases.

## What works

**Editing**: multi-cursor (Ctrl+D, Ctrl+Shift+L, Alt+click, Ctrl+Alt+↑/↓, Shift+Alt+drag box
selection), word / word-part / smart-Home motions over grapheme clusters, auto-closing and
overtyping brackets and quotes, surround, auto-indent, Tab / Shift+Tab, line moves and copies,
delete / join / sort / reverse / dedupe lines, comments (line and block), case transforms,
undo / redo with typing groups and cursor restore, whole-line copy / paste, paste spread over
cursors, IME, find / replace (regex, groups, case, whole word, preserve case), go to line,
indentation folding, bracket matching, occurrence highlights, indent guides, whitespace
rendering, VS Code keybindings including chords (Ctrl+K Ctrl+…).

**Viewing**: syntax highlighting for ~200 languages (bat's grammars through syntect), with
tree-sitter for the 18 most common (17 grammars, each a cargo feature of `rustext-syntax`, all
on by default), VS Code-like Dark / Light Modern themes and gitgud's, decorations (backgrounds,
borders, squiggles, gutter glyphs, line-number colors, overview marks) that follow edits.

**Diffs**: side-by-side and inline diff editor with aligned rows, word-level changes, collapsed
unchanged regions, F7 navigation, CRLF and missing-newline changes made visible, and patches
of selected lines for `git apply` (stage, unstage, discard), checked against real git.

## Layout

| Crate | |
|---|---|
| `rustext-core` | text model, selections, edits, history, commands — no UI |
| `rustext-syntax` | languages, token themes, incremental highlighting |
| `rustext-diff` | line diff, inner changes, row layouts, patches |
| `rustext-egui` | `CodeEditor` and `DiffEditor` widgets |
| `rustext-demo` | the playground |

## Docs

- [docs/PLAN.md](docs/PLAN.md): milestones and where work resumes
- [docs/DECISIONS.md](docs/DECISIONS.md): design choices, and the Monaco designs avoided
- [docs/MONACO_FEATURES.md](docs/MONACO_FEATURES.md): every Monaco feature, its API and status
- [CLAUDE.md](CLAUDE.md): conventions and commands for contributors (human or not)

License: GPL-3.0-or-later.
