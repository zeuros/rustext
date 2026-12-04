#!/usr/bin/env bash
# Tree-sitter grammars are cargo features of rustext-syntax, and the host picks them (D39).
# Fails when another rustext crate turns on a rustext-syntax feature in its normal dependencies, or
# when rustext-syntax stops building and passing its tests without any grammar (syntect alone).
set -euo pipefail
cd "$(dirname "$0")/.."
for crate in rustext-egui rustext-workspace; do
  enabled=$(cargo tree -p "$crate" --edges normal --edges features --invert rustext-syntax | grep 'rustext-syntax feature' || true)
  if [ -n "$enabled" ]; then
    echo "$crate enables rustext-syntax features (D39):"
    echo "$enabled"
    exit 1
  fi
done
cargo clippy -p rustext-syntax --no-default-features --all-targets -- -D warnings
cargo nextest run -p rustext-syntax --no-default-features
