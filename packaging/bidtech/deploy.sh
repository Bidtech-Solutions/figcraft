#!/usr/bin/env bash
# Put one image tag live on the server. The deploy workflow copies this folder's compose.yml,
# common.sh, backup.sh and this script to DEPLOY_PATH, writes .env there and runs:
#
#   deploy.sh <tag>      (a GHCR token may come on stdin, to pull private images)
#
# Steps: pull the new images, back up the data of the version running, start the new version and
# wait until it is healthy; if it isn't, start the previous tag again and fail.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
# shellcheck source=common.sh
. ./common.sh

tag="${1:-}"
[[ "$tag" =~ ^[A-Za-z0-9_.-]{1,128}$ ]] || die "usage: deploy.sh <image tag>"
[[ -f .env ]] || die ".env not found in $PWD"
prefix="$(env_value FIGCRAFT_IMAGE_PREFIX)"
[[ -n "$prefix" ]] || die "FIGCRAFT_IMAGE_PREFIX is not set in .env"
docker compose version >/dev/null 2>&1 || die "docker compose (v2) is not installed"

token=""
if [[ ! -t 0 ]]; then token="$(cat)"; fi
if [[ -n "$token" ]]; then
  user="$(env_value GHCR_PULL_USER)"
  [[ -n "$user" ]] || die "a registry token was given without GHCR_PULL_USER in .env"
  printf '%s' "$token" | docker login ghcr.io -u "$user" --password-stdin >/dev/null
  trap 'docker logout ghcr.io >/dev/null 2>&1 || true' EXIT
fi

prev="$(cat .deployed-tag 2>/dev/null || true)"
echo "deploying $tag (running: ${prev:-nothing})"
# The running release's own compose file, kept by the last deploy (or, after a release that
# predates it, by the copy step before compose.yml was replaced): compose.yml may now describe other
# services (phase 0 had two containers, the portal has one), and going back needs the old one.
prev_compose=compose.yml
if [[ -f .deployed-compose.yml ]]; then prev_compose=.deployed-compose.yml; fi

COMPOSE_FILE=compose.yml FIGCRAFT_TAG="$tag" docker compose pull --quiet

if [[ -n "$prev" ]]; then
  ./backup.sh deploy --leave-stopped
fi

if COMPOSE_FILE=compose.yml FIGCRAFT_TAG="$tag" docker compose up -d --remove-orphans --wait --wait-timeout 180; then
  printf '%s\n' "$tag" >.deployed-tag
  cp compose.yml .deployed-compose.yml
else
  echo "error: $tag did not become healthy" >&2
  COMPOSE_FILE=compose.yml FIGCRAFT_TAG="$tag" docker compose logs --tail 50 >&2 || true
  if [[ -n "$prev" ]]; then
    echo "starting $prev again" >&2
    COMPOSE_FILE="$prev_compose" FIGCRAFT_TAG="$prev" docker compose up -d --remove-orphans --wait --wait-timeout 180 ||
      echo "error: $prev did not become healthy either; check the server" >&2
  fi
  exit 1
fi

# Keep only the images of this tag and the previous one (a quick way back).
for repo in figcraft-server figcraft-web figcraft-portal; do
  docker images "$prefix/$repo" --format '{{.Tag}}' | while IFS= read -r t; do
    [[ "$t" == "$tag" || "$t" == "$prev" || "$t" == "<none>" ]] && continue
    docker rmi "$prefix/$repo:$t" >/dev/null 2>&1 || true
  done
done

COMPOSE_FILE=compose.yml FIGCRAFT_TAG="$tag" docker compose ps
echo "deployed $tag"
