#!/usr/bin/env bash
# Build the Bidtech images on this computer the way .github/workflows/deploy-bidtech.yml does, in
# the dev container (no Rust needed here), for the local stack (dev/local.sh).
#
#   packaging/bidtech/dev/build-images.sh <tag> [domain]     domain defaults to figcraft.localhost
#
# Images: $LOCAL_REGISTRY/figcraft-server:<tag> and .../figcraft-web:<tag> (LOCAL_REGISTRY defaults
# to localhost:5000/bidtech, the registry dev/local.sh starts). Pushed when PUSH=1.
# Image build contexts go to dist/bidtech/ (ignored by git).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
pkg="$(cd "$here/.." && pwd)"
root="$(cd "$pkg/../.." && pwd)"
cargo_sh="$here/cargo.sh"

tag="${1:?usage: build-images.sh <tag> [domain]}"
domain="${2:-figcraft.localhost}"
registry="${LOCAL_REGISTRY:-localhost:5000/bidtech}"
fonts_ref=37827adc41fd165f9a9234ac40f94dbad353aa69
ws="wss://$domain/ws/"

[[ "$tag" =~ ^[A-Za-z0-9_.-]{1,128}$ ]] || { echo "error: bad tag '$tag'" >&2; exit 1; }

echo "== figcraft-server"
"$cargo_sh" build --release --locked -p figcraft-server

echo "== craft-fonts $fonts_ref"
"$cargo_sh" --run bash -euc "
  if [[ \"\$(git -C /fonts rev-parse HEAD 2>/dev/null || true)\" != $fonts_ref ]]; then
    rm -rf /fonts/* /fonts/.[!.]* 2>/dev/null || true
    git clone -q https://github.com/storytold/craft-fonts /fonts
    git -C /fonts checkout -q $fonts_ref
  fi
  git -C /fonts rev-parse HEAD"

echo "== web site"
# The site goes to dist/web in this checkout; trunk caches its tools in the target volume.
# A Windows checkout has CRLF in Cargo.toml, which packaging/env.sh cannot read the version from.
version="$(tr -d '\r' <"$root/Cargo.toml" | awk '/^\[/ { p = ($0 == "[workspace.package]"); next } p && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }')"
[[ -n "$version" ]] || { echo "error: no [workspace.package] version in Cargo.toml" >&2; exit 1; }
# The wasm's release build (fat LTO) takes much more memory per job than a native build: with the
# usual 6 jobs it filled Docker Desktop's ~6 GB VM and the daemon stopped answering, and even with 3
# its final link was killed. For these local images the wasm is built with thin LTO and several
# codegen units (bigger, so the size gate is raised); WEB_FULL=1 builds it as CI does, given the
# memory. The deploy workflow always builds the real profile.
web_env=(DEV_CPUS="${WEB_CPUS:-3}")
if [[ "${WEB_FULL:-0}" != 1 ]]; then
  web_env+=(CARGO_PROFILE_WEB_RELEASE_LTO=thin CARGO_PROFILE_WEB_RELEASE_CODEGEN_UNITS=8 FIGCRAFT_WASM_MAX_BYTES=62914560)
fi
env "${web_env[@]}" FIGCRAFT_VERSION="$version" FIGCRAFT_DEFAULT_SERVER="$ws" CRAFT_FONTS_DIR=/fonts CRAFT_FONTS_REQUIRED=1 \
  "$cargo_sh" --run bash -euc 'export XDG_CACHE_HOME=/target/.cache; git config --global --add safe.directory /src; packaging/web/package.sh'

out="$root/dist/bidtech"
rm -rf "$out/server-image" "$out/web-image"
mkdir -p "$out/server-image/data" "$out/web-image"

# The binary is in the target volume: copy it out through the container.
"$cargo_sh" --run cp /target/release/figcraft-server /src/dist/bidtech/server-image/figcraft-server
cp "$pkg/server.toml" "$out/server-image/"
cp -R "$root/dist/web" "$out/web-image/site"
cp "$pkg/nginx.conf" "$out/web-image/"
bash "$pkg/inject-meta.sh" "$out/web-image/site" "$ws"

echo "== images"
docker build -q -f "$pkg/Dockerfile.server" -t "$registry/figcraft-server:$tag" "$out/server-image"
docker build -q -f "$pkg/Dockerfile.web" -t "$registry/figcraft-web:$tag" "$out/web-image"
if [[ "${PUSH:-0}" == 1 ]]; then
  docker push -q "$registry/figcraft-server:$tag"
  docker push -q "$registry/figcraft-web:$tag"
fi
echo "built $registry/figcraft-server:$tag and $registry/figcraft-web:$tag"
