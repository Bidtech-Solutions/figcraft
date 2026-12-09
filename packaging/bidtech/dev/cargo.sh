#!/usr/bin/env bash
# Run cargo (or any command, with --run) in the Linux dev container, on this checkout.
#
#   packaging/bidtech/dev/cargo.sh test -p figcraft-server
#   packaging/bidtech/dev/cargo.sh --run packaging/web/package.sh
#
# Build output, the cargo registry and craft-fonts live in Docker volumes named figcraft-dev-*
# (remove them with: docker volume rm figcraft-dev-target figcraft-dev-cargo figcraft-dev-git
# figcraft-dev-fonts). Set DEV_CPUS to limit the build jobs (default 6: the Docker VM has about 6 GB).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
# Docker Desktop on Windows wants C:/... paths, Git Bash gives /c/...
if command -v cygpath >/dev/null 2>&1; then root_host="$(cygpath -m "$root")"; else root_host="$root"; fi

image=figcraft-dev-rust
if ! docker image inspect "$image" >/dev/null 2>&1; then
  docker build -q -t "$image" "$here" >/dev/null
fi

if [[ "${1:-}" == --run ]]; then
  shift
  cmd=("$@")
else
  cmd=(cargo "$@")
fi

tty=()
if [[ -t 0 && -t 1 ]]; then tty=(-it); fi

# Passed on only when set: an empty FIGCRAFT_DEFAULT_SERVER means "no default server" to the build.
envs=()
for v in FIGCRAFT_DEFAULT_SERVER CRAFT_FONTS_DIR CRAFT_FONTS_REQUIRED FIGCRAFT_VERSION FIGCRAFT_WASM_MAX_BYTES \
  CARGO_PROFILE_WEB_RELEASE_LTO CARGO_PROFILE_WEB_RELEASE_CODEGEN_UNITS; do
  if [[ -n "${!v+set}" ]]; then envs+=(-e "$v=${!v}"); fi
done

MSYS_NO_PATHCONV=1 exec docker run --rm "${tty[@]}" \
  -v "$root_host:/src" \
  -v figcraft-dev-target:/target \
  -v figcraft-dev-cargo:/usr/local/cargo/registry \
  -v figcraft-dev-git:/usr/local/cargo/git \
  -v figcraft-dev-fonts:/fonts \
  -e CARGO_BUILD_JOBS="${DEV_CPUS:-6}" \
  -e CARGO_TERM_COLOR=never \
  "${envs[@]}" \
  -w /src \
  "$image" "${cmd[@]}"
