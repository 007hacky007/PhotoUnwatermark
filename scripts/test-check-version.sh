#!/usr/bin/env bash
# Tests scripts/check-version.sh on temporary copies of Cargo.toml and app/package.json.
set -u

here="$(cd "$(dirname "$0")" && pwd)"
script="$here/check-version.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fails=0

setup() { # <cargo version> <package.json version>
  rm -rf "$tmp/root"
  mkdir -p "$tmp/root/app"
  printf '[workspace]\nmembers = ["core"]\n\n[workspace.package]\nversion = "%s"\nedition = "2024"\n\n[workspace.dependencies]\nserde = { version = "1.0.200" }\n' "$1" > "$tmp/root/Cargo.toml"
  printf '{\n  "name": "photounwatermark",\n  "private": true,\n  "version": "%s",\n  "devDependencies": { "vite": "6.0.0" }\n}\n' "$2" > "$tmp/root/app/package.json"
}

expect() { # <name> <want exit> <want text> <tag>
  out="$(bash "$script" "$4" "$tmp/root" 2>&1)"
  code=$?
  if [ "$code" -ne "$2" ] || ! printf '%s' "$out" | grep -qF -- "$3"; then
    echo "FAIL: $1 (exit $code, output: $out)"
    fails=$((fails + 1))
  else
    echo "ok: $1"
  fi
}

setup 0.1.0 0.1.0
expect "matching tag passes and prints the version" 0 "0.1.0" v0.1.0
expect "other tag fails" 1 "tag v0.1.1 does not match Cargo.toml 0.1.0" v0.1.1
expect "tag without v fails" 1 "tag 0.1.0 does not start with v" 0.1.0

setup 0.1.0 0.2.0
expect "mismatching package.json fails" 1 "tag v0.1.0 does not match app/package.json 0.2.0" v0.1.0

[ "$fails" -eq 0 ] || exit 1
