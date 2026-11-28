#!/bin/sh
# Mirror the Magisk/KernelSU module update channel onto this server, so phones
# in regions where GitHub is unreachable can still one-tap update.
#
#   https://status.catsuki.cc/module/update.json   (module.prop → updateJson)
#   https://status.catsuki.cc/module/<zip>
#   https://status.catsuki.cc/module/changelog.md
#
# Runs from nekostatus-module-mirror.timer. The local update.json is only
# replaced after the new zip has been downloaded and checksum-verified, so a
# phone never sees a version whose zip is missing.
set -eu
REPO=${REPO:-acnekot/NekoStatus}
OUT=${OUT:-/var/www/nekostatus-module}
BASE=${BASE:-https://status.catsuki.cc/module}
RAW="https://raw.githubusercontent.com/$REPO/main/apps/android-module"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
get() { curl -fsSL --retry 3 --max-time "${2:-60}" "$1"; }

get "$RAW/update.json" >"$tmp/update.json"
zip_url=$(sed -n 's/.*"zipUrl": *"\([^"]*\)".*/\1/p' "$tmp/update.json")
zip=${zip_url##*/}
tag=${zip_url%/*}
tag=${tag##*/}
case "$zip" in
  nekostatus-magisk-*.zip) ;;
  *) echo "unexpected zipUrl: $zip_url" >&2; exit 1 ;;
esac

mkdir -p "$OUT"
if [ ! -s "$OUT/$zip" ]; then
  get "https://github.com/$REPO/releases/download/$tag/SHA256SUMS" >"$tmp/SHA256SUMS"
  get "$zip_url" 600 >"$tmp/$zip"
  (cd "$tmp" && grep "  $zip\$" SHA256SUMS | sha256sum -c - >/dev/null)
  chmod 644 "$tmp/$zip"
  mv "$tmp/$zip" "$OUT/$zip"
  echo "mirrored $zip"
fi

if get "$RAW/changelog.md" >"$tmp/changelog.md"; then
  chmod 644 "$tmp/changelog.md"
  mv "$tmp/changelog.md" "$OUT/changelog.md"
fi

sed -e "s#\"zipUrl\": *\"[^\"]*\"#\"zipUrl\": \"$BASE/$zip\"#" \
    -e "s#\"changelog\": *\"[^\"]*\"#\"changelog\": \"$BASE/changelog.md\"#" \
    "$tmp/update.json" >"$OUT/.update.json"
chmod 644 "$OUT/.update.json"
mv "$OUT/.update.json" "$OUT/update.json"

# Keep the three newest zips.
ls -1t "$OUT"/nekostatus-magisk-*.zip 2>/dev/null | tail -n +4 | xargs -r rm -f
