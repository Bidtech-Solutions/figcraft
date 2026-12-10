#!/usr/bin/env bash
# Assemble the build context of Dockerfile.portal: the portal binary, the browser editor's site with
# gzip copies of its scripts and wasm (served to browsers that take gzip), an empty data/, and the
# brand fonts fonts.lock lists (fetched and checked; FONT_CACHE, a folder, keeps them between runs).
#
#   packaging/bidtech/portal-context.sh <bidtech-portal binary> <site folder> <out folder>
#
# Used by .github/workflows/deploy-bidtech.yml and dev/build-images.sh. The site is the output of
# packaging/web/package.sh (dist/web), as built: the portal adds the page's meta tags itself.
set -euo pipefail
bin="${1:?usage: portal-context.sh <binary> <site> <out>}"
site="${2:?usage: portal-context.sh <binary> <site> <out>}"
out="${3:?usage: portal-context.sh <binary> <site> <out>}"
[[ -x "$bin" || -f "$bin" ]] || { echo "error: no binary at $bin" >&2; exit 1; }
[[ -f "$site/index.html" ]] || { echo "error: $site/index.html missing" >&2; exit 1; }
grep -q '</head>' "$site/index.html" || { echo "error: $site/index.html has no </head> for the portal's meta tags" >&2; exit 1; }

rm -rf "$out"
mkdir -p "$out/data"
cp "$bin" "$out/bidtech-portal"
chmod 755 "$out/bidtech-portal"
cp -R "$site" "$out/site"
# -n: no name or time in the header, so the same file gives the same bytes.
find "$out/site" -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.css' \) -exec gzip -k -9 -n {} \;

lock="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/fonts.lock"
cache="${FONT_CACHE:-$out/.font-cache}"
mkdir -p "$out/fonts" "$cache"
while read -r sum name url; do
  [[ -z "$sum" || "$sum" == \#* ]] && continue
  kept="$cache/$sum"
  if [[ ! -f "$kept" ]] || ! echo "$sum  $kept" | sha256sum -c --status -; then
    curl --proto '=https' -fsSL --retry 3 -o "$kept.part" "$url"
    echo "$sum  $kept.part" | sha256sum -c --status - || { echo "error: $name doesn't match fonts.lock" >&2; rm -f "$kept.part"; exit 1; }
    mv "$kept.part" "$kept"
  fi
  cp "$kept" "$out/fonts/$name"
done < <(tr -d '\r' <"$lock")
rm -rf "$out/.font-cache"
echo "context in $out"
