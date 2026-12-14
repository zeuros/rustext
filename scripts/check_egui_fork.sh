#!/usr/bin/env bash
# rustext-egui with the `storytold-egui` feature, built against storytold's egui fork at a
# revision of its `next` branch, the one gitgud patches in.
# The patch only lives on this command line: Cargo.lock and the published crates keep stock egui.
set -euo pipefail
cd "$(dirname "$0")/.."

EGUI_FORK_URL=https://github.com/storytold/egui.git
EGUI_FORK_REV=2bb73d8a200c75634e547460124e6ed1b280547f

patches=()
for crate in ecolor emath epaint epaint_default_fonts egui; do
    patches+=(--config "patch.crates-io.$crate.git=\"$EGUI_FORK_URL\"")
    patches+=(--config "patch.crates-io.$crate.rev=\"$EGUI_FORK_REV\"")
done

lock_backup=$(mktemp)
cp Cargo.lock "$lock_backup"
trap 'cp "$lock_backup" Cargo.lock; rm -f "$lock_backup"' EXIT

CARGO_TARGET_DIR=target/egui-fork cargo clippy -p rustext-egui --features storytold-egui --all-targets \
    "${patches[@]}" -- -D warnings
CARGO_TARGET_DIR=target/egui-fork cargo nextest run -p rustext-egui --features storytold-egui "${patches[@]}"
echo "rustext-egui builds and passes its tests against the egui fork"
