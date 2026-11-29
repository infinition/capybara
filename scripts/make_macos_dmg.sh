ROOT="$PWD"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
STAGE=$(mktemp -d "$ROOT/target/dmg-stage.XXXXXX")

ditto target/macos/Capybara.app "$STAGE/Capybara.app"
ln -s /Applications "$STAGE/Applications"

hdiutil create \
  -volname "Capybara" \
  -srcfolder "$STAGE" \
  -ov \
  -format UDZO \
  "target/macos/Capybara-${VERSION}-macOS-arm64.dmg"

rm -rf "$STAGE"
