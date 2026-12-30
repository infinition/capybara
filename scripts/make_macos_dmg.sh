#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
STAGE=$(mktemp -d "$ROOT/target/dmg-stage.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT HUP INT TERM

ditto target/macos/Capybara.app "$STAGE/Capybara.app"
ln -s /Applications "$STAGE/Applications"

hdiutil create \
  -volname "Capybara" \
  -srcfolder "$STAGE" \
  -ov \
  -format UDZO \
  "target/macos/Capybara-${VERSION}-macOS.dmg"
