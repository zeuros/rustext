# Contributing

- Run `scripts/check.sh` before every commit; `cargo fmt --all` fixes formatting.
- Write conventional commits, small and focused; mark breaking API changes with `feat!:`.
- Names say what the value is, with its kind or unit (`char_offset`, `scroll_offset_px`); no abbreviations.
- One behaviour per test, named after it (`backspace_in_indentation_goes_back_a_tab_stop`).
- Read `docs/PLAN.md` and `docs/DECISIONS.md` first, and record a new design choice as a `D<n>` in `docs/DECISIONS.md`.
