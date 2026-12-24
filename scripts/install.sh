#!/bin/zsh
# Builds Crewisle and puts it into Applications, in place of an older one.
set -eu
cd "$(dirname "$0")/.."

folder=${CREWISLE_INSTALL_FOLDER:-/Applications}
app="$folder/Crewisle.app"
identifier=ge.crewisle.desktop

if [[ -e "$app" ]]; then
  found=$(/usr/bin/defaults read "$app/Contents/Info" CFBundleIdentifier 2>/dev/null || true)
  if [[ "$found" != "$identifier" ]]; then
    print -u2 "$app is another app, so nothing was changed."
    exit 1
  fi
fi

npm run tauri build -- --bundles app
built=src-tauri/target/release/bundle/macos/Crewisle.app
/usr/bin/codesign --verify --strict "$built"

# The new one is complete before the old one goes. An open app goes on with what it has loaded.
new="$folder/.Crewisle-new.app"
old="$folder/.Crewisle-old.app"
rm -rf "$new" "$old"
/bin/mv "$built" "$new" # Moved, since Spotlight would list a second one.
[[ ! -e "$app" ]] || mv "$app" "$old"
mv "$new" "$app"
rm -rf "$old"

print "\nInstalled $app"
if /usr/bin/pgrep -qf "$app/Contents/MacOS/"; then
  print "Crewisle is open. Quit it and open it again to use the new version."
fi
