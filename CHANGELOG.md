# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.5](https://github.com/zeuros/rustext/compare/v0.4.4...v0.4.5) - 2026-12-21

### Fixed

- *(deps)* update rust crate tree-sitter-c-sharp to 0.25.0

## [0.4.4](https://github.com/zeuros/rustext/compare/v0.4.3...v0.4.4) - 2026-12-14

### Added

- *(diff)* going to a change off screen centers it

## [0.4.3](https://github.com/zeuros/rustext/compare/v0.4.2...v0.4.3) - 2026-12-11

### Added

- *(workspace)* .editorconfig settings of a file

## [0.4.2](https://github.com/zeuros/rustext/compare/v0.4.1...v0.4.2) - 2026-12-11

### Added

- *(egui)* minimap in the diff and merge editors

## [0.4.1](https://github.com/zeuros/rustext/compare/v0.4.0...v0.4.1) - 2026-12-11

### Added

- *(egui)* minimap in the diff and merge editors

### Other

- update Cargo.lock dependencies

## [0.4.0](https://github.com/zeuros/rustext/compare/v0.2.2...v0.4.0) - 2026-12-09

Follows 0.2.2: the 0.3.x releases, built on stock egui only, are yanked.

### Changed

- the `storytold-egui` feature and the `gitgud_dark` / `gitgud_light` themes of 0.2.x are back
- CI checks rustext-egui against the latest commit of storytold's egui fork

## [0.2.2](https://github.com/zeuros/rustext/compare/v0.2.1...v0.2.2) - 2026-12-09

### Fixed

- *(egui)* panes that scroll together share the widest line

## [0.2.1](https://github.com/zeuros/rustext/compare/v0.2.0...v0.2.1) - 2026-12-04

### Other

- contributing guide, editorconfig and README wording
- *(egui)* one way to show an editor pane in the diff and merge editors
- *(egui)* painting functions take the line row they paint
- *(core)* Transaction::new for transactions without auto-closed chars
- *(diff)* one DiffRow for side-by-side and inline rows

## [0.2.0](https://github.com/zeuros/rustext/compare/v0.1.2...v0.2.0) - 2026-12-04

### Added

- *(diff)* [**breaking**] DiffOptions::ignore_line_endings, named once above the diff
- *(egui)* [**breaking**] a font family in ViewConfig
- *(egui)* open_find for a host's toolbar
- *(diff)* parse_conflict_markers reads a file with Git's conflict markers into a merge
- *(egui)* MergeDocument::set_region_text and a note on a region
- *(egui)* MergeDocument::revision changes with the result or a chosen resolution
- *(egui)* [**breaking**] copy as coloured HTML
- *(egui)* per-line merge picks
- *(egui)* Keymap::handles tells a host whether the focused editor takes a key
- *(egui)* [**breaking**] hunk headers carry the host's actions
- *(diff)* git_hunk_picks numbers picked lines in Git's hunks
- *(egui)* DiffDocument::with_diff and set_diff show the host's diff
- *(syntax)* tree-sitter grammars behind cargo features, picked by the host
- *(core)* [**breaking**] a line ending preference for new lines
- *(diff)* unified_diff reads Git's unified diff of a file as a LineDiff

### Fixed

- *(core)* emoji sequences are not invisible characters
- *(diff)* DiffOptions holds independent on/off options, past clippy's bool count

### Other

- *(egui)* the integration guide's conflict-marker snippet compiles and runs

## [0.1.2](https://github.com/zeuros/rustext/compare/v0.1.1...v0.1.2) - 2026-12-04

### Added

- *(egui)* storytold-egui feature builds against GitCraft's egui fork, whose IMEOutput names its owner

## [0.1.1](https://github.com/zeuros/rustext/compare/v0.1.0...v0.1.1) - 2026-12-04

### Added

- *(services)* code lenses from the language services
- *(services)* format on type and format on paste
- *(services)* format selection (Ctrl+K Ctrl+F)
- *(services)* code actions (Ctrl+.), references and actions share one list
- *(services)* format document (Shift+Alt+F)
- go to symbol (Ctrl+Shift+O) from LSP or tree-sitter tags
- *(services)* definitions and references in other documents, open requests
- *(services)* find references (Shift+F12)
- *(services)* document highlights
- *(services)* inlay hints
- *(services)* rename and signature help
- *(services)* diagnostics from language services
- *(lsp)* language server client as LanguageServices

### Other

- crates publishable to crates.io (internal dependency versions, readme, keywords, categories)
- build the playground for six targets, archives on main and on v* releases
- pin the complexity lint violations that predate the lints
- *(lsp)* typed messages with lsp-types, tested against rust-analyzer
- *(lsp)* incremental document sync
- README
# Changelog

All notable changes to the rustext crates, which share one version. Written by
[release-plz](https://release-plz.dev) from the conventional commits on `main`.
