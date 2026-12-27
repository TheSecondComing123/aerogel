#!/usr/bin/env bash
# Runs every receipt. Needs `pnpm install` in web, and rustc.
set -uo pipefail
cd "$(dirname "$0")"
for dir in web-call web-ui parity scripts; do
  for receipt in "$dir"/*.mjs; do
    case $receipt in */env.mjs | */hooks.mjs | */fake-kit.mjs | */dyn.mjs) continue ;; esac
    echo "== $receipt"
    (cd "$dir" && NODE_NO_WARNINGS=1 node "$(basename "$receipt")" 2>&1 | grep -v '^    at ')
  done
done
echo "== scripts/soak.zsh"; zsh scripts/soak.zsh
out=$(mktemp -d "${TMPDIR:-/tmp}/receipts.XXXXXX")
for receipt in mac/*.rs; do
  echo "== $receipt"
  rustc --edition 2024 -A warnings "$receipt" -o "$out/receipt" && "$out/receipt" 2>&1
done
