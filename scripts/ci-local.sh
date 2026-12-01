#!/usr/bin/env bash
# Runs the CI checks on this machine before a push: the workflow lint and the steps of the
# `check` job in .github/workflows/ci.yml, in the same order. Stops at the first failure.
#
#   scripts/ci-local.sh           everything
#   scripts/ci-local.sh --quick   skip the slow `cargo test --workspace --release`
#
# What it cannot run: the Windows-only steps (Windows tests, the planted DLL check, the ORT
# source build, the release exe gates). Those need a Windows runner.
set -euo pipefail

quick=0
for arg in "$@"; do
  case "$arg" in
    --quick) quick=1 ;;
    *) echo "usage: $0 [--quick]" >&2; exit 2 ;;
  esac
done

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

step() { printf '\n==> %s\n' "$*"; }

step "actionlint (workflow syntax, expressions, shell in run: steps)"
if command -v actionlint >/dev/null; then
  actionlint
elif command -v docker >/dev/null && docker info >/dev/null 2>&1; then
  docker run --rm -v "$root:/repo" -w /repo rhysd/actionlint:latest -color
else
  echo "skipped: install actionlint or start Docker" >&2
fi

step "pnpm install"
pnpm -C app install --frozen-lockfile
step "pnpm check"
pnpm -C app check
step "pnpm test"
pnpm -C app test
step "pnpm build"
pnpm -C app build

step "cargo fmt"
cargo fmt --all --check
step "cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings
if [ "$quick" -eq 0 ]; then
  step "cargo test"
  cargo test --workspace --release
fi

step "release version check"
bash scripts/test-check-version.sh

printf '\nAll local CI checks passed.\n'
