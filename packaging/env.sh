#!/usr/bin/env bash
# Shared package identity and version; package builders share the native desktop binary and artwork.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID=com.github.achyuth_c21.drawcraft
VERSION="$(cargo metadata --manifest-path "$ROOT/Cargo.toml" --locked --no-deps --format-version 1 | python3 -c 'import sys,json; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="drawcraft_app"))')"
DIST="${DRAWCRAFT_DIST:-$ROOT/target/packages}"
ICONS="$ROOT/assets/logo/packaging"
mkdir -p "$DIST"
DIST="$(cd "$DIST" && pwd)"
