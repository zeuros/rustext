#!/usr/bin/env bash
# rustext-egui turns on no egui feature of its own (D38): the host picks its fonts and backends.
# Fails when a normal dependency of rustext-egui enables an egui feature, default included.
set -euo pipefail
cd "$(dirname "$0")/.."
enabled=$(cargo tree -p rustext-egui --edges normal --edges features --invert egui | grep -E '(^|[^-_[:alnum:]])egui feature' || true)
if [ -n "$enabled" ]; then
  echo "rustext-egui enables egui features (D38):"
  echo "$enabled"
  exit 1
fi
