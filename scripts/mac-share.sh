#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Builds the Mac's share extension (ADR-0064 rule 9) without an Xcode project:
# target/mac-share/SchnipsleShare.appex, which Tauri copies into the app
# (`bundle.macOS.files` in tauri.conf.json). Tauri runs this before it bundles
# (`beforeBundleCommand`), and signs the app around the extension, but not the
# extension itself, so this does.
#
# APPLE_SIGNING_IDENTITY, as for Tauri, names the certificate. Without it the
# signature is ad hoc: good enough to see that it builds, but macOS does not
# let such an extension use the app group.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname)" == Darwin ]] || exit 0

ios=src-tauri/gen/apple/SchnipsleShare
mac=src-tauri/macos/SchnipsleShare
appex=target/mac-share/SchnipsleShare.appex

rm -rf "$appex"
mkdir -p "$appex/Contents/MacOS" "$appex/Contents/Resources"

# The oldest macOS is the app's (tauri.conf.json, ADR-0057).
minimum=$(plutil -extract bundle.macOS.minimumSystemVersion raw src-tauri/tauri.conf.json)
version=$(plutil -extract version raw src-tauri/tauri.conf.json)

xcrun --sdk macosx swiftc -O -whole-module-optimization -parse-as-library -swift-version 5 \
  -application-extension -warnings-as-errors \
  -target "arm64-apple-macosx$minimum" -module-name SchnipsleShare \
  -Xlinker -e -Xlinker _NSExtensionMain \
  -o "$appex/Contents/MacOS/SchnipsleShare" \
  "$ios/SharedEntry.swift" "$ios/SharedItems.swift" "$ios/ShareForm.swift" \
  "$ios/TagNames.swift" "$mac/ShareViewController.swift"

cp "$mac/Info.plist" "$appex/Contents/Info.plist"
for key in CFBundleShortVersionString CFBundleVersion; do
  plutil -replace "$key" -string "$version" "$appex/Contents/Info.plist"
done
plutil -replace LSMinimumSystemVersion -string "$minimum" "$appex/Contents/Info.plist"
cp "$ios/SharePage.js" src-tauri/icons/icon.icns "$appex/Contents/Resources/"

sign=(--force --options runtime --entitlements "$mac/SchnipsleShare.entitlements")
if [[ -n "${APPLE_SIGNING_IDENTITY:-}" && "$APPLE_SIGNING_IDENTITY" != "-" ]]; then
  codesign "${sign[@]}" --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$appex"
else
  codesign "${sign[@]}" --sign - "$appex"
fi
codesign --verify --strict "$appex"
echo "Built $appex $version"
