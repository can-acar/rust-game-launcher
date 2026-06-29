#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="Windows Game Helper"
BIN="wgh-gui"
DIST="${ROOT}/dist"
APP="${DIST}/${APP_NAME}.app"

cargo build --release -p wgh-gui --manifest-path "${ROOT}/Cargo.toml"

rm -rf "${APP}"
mkdir -p "${APP}/Contents/MacOS"
mkdir -p "${APP}/Contents/Resources"

cp "${ROOT}/target/release/${BIN}" "${APP}/Contents/MacOS/${BIN}"
cp "${ROOT}/gui/Info.plist" "${APP}/Contents/Info.plist"

if [ -f "${ROOT}/gui/icon.icns" ]; then
  cp "${ROOT}/gui/icon.icns" "${APP}/Contents/Resources/icon.icns"
fi

echo "built ${APP}"
