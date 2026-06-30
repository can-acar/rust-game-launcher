#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${ROOT}/dist/Windows Game Helper.app"
DMG="${ROOT}/dist/WindowsGameHelper.dmg"

if [ ! -d "${APP}" ]; then
  echo "missing ${APP} — run scripts/bundle-app.sh and scripts/sign-notarize.sh first" >&2
  exit 1
fi

echo "== codesign --verify =="
codesign --verify --deep --strict --verbose=2 "${APP}"

echo "== spctl --assess (expect: accepted, source=Notarized Developer ID) =="
spctl --assess --type exec --verbose=4 "${APP}"

echo "== stapler validate (app) =="
xcrun stapler validate "${APP}"

if [ -f "${DMG}" ]; then
  echo "== stapler validate (dmg) =="
  xcrun stapler validate "${DMG}"
fi

echo "verification passed: ${APP}"
