#!/usr/bin/env bash
# Name the Bidtech server in the built page, so the browser editor uses it with no setup and
# works as a team workspace (packaging/web/README.md, "Live sessions").
#
# Usage: packaging/bidtech/inject-meta.sh <site dir> <wss url>
#   e.g. packaging/bidtech/inject-meta.sh dist/web wss://figcraft.bidtech.co.id/ws/
set -euo pipefail

site="${1:?usage: inject-meta.sh <site dir> <wss url>}"
url="${2:?usage: inject-meta.sh <site dir> <wss url>}"
page="$site/index.html"

[[ -f "$page" ]] || { echo "error: $page not found; build the site first" >&2; exit 1; }
# A plain wss:// address: no query (no keys in public HTML), nothing sed would read as syntax.
if ! [[ "$url" =~ ^wss://[A-Za-z0-9.-]+(:[0-9]+)?/([A-Za-z0-9._-]+/)*$ ]]; then
  echo "error: '$url' is not a wss:// address ending in / without a query" >&2
  exit 1
fi
if grep -q 'name="figcraft-server"' "$page"; then
  echo "error: $page already names a server" >&2
  exit 1
fi

meta="<meta name=\"figcraft-server\" content=\"$url\"><meta name=\"figcraft-workspace\" content=\"on\">"
sed -i "s|</head>|  $meta\n</head>|" "$page"

grep -q "content=\"$url\"" "$page" || { echo "error: the meta tags did not go into $page" >&2; exit 1; }
echo "named $url in $page"
