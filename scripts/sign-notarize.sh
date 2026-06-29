#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${ROOT}/dist/Windows Game Helper.app"
DMG="${ROOT}/dist/WindowsGameHelper.dmg"
IDENTITY="${WGH_SIGN_IDENTITY:?set WGH_SIGN_IDENTITY to your 'Developer ID Application: NAME (TEAMID)' identity}"
NOTARY_PROFILE="${WGH_NOTARY_PROFILE:-wgh-notary}"

if [ ! -d "${APP}" ]; then
  echo "missing ${APP} — run scripts/bundle-app.sh first" >&2
  exit 1
fi

codesign --deep --force --options runtime --timestamp --sign "${IDENTITY}" "${APP}"
codesign --verify --strict --verbose=2 "${APP}"

rm -f "${DMG}"
hdiutil create -volname "Windows Game Helper" -srcfolder "${APP}" -ov -format UDZO "${DMG}"

xcrun notarytool submit "${DMG}" --keychain-profile "${NOTARY_PROFILE}" --wait

xcrun stapler staple "${APP}"
xcrun stapler staple "${DMG}"

echo "signed + notarized:"
echo "  ${APP}"
echo "  ${DMG}"
