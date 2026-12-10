#!/usr/bin/env bash
# The local stand-in for the office server: Traefik and a registry (compose.local.yml), and a
# "host" container where deploy.sh and backup.sh run from /opt/figcraft-local, as the deploy user
# would on the server. Nothing here touches the real server.
#
#   local.sh up [s3]            start Traefik and the registry (s3: also RustFS, a bucket)
#   local.sh build <tag>        build the images (dev/build-images.sh) and push them to the registry
#   local.sh install            copy compose.yml and the scripts, write .env
#   local.sh deploy <tag>       run deploy.sh <tag>
#   local.sh backup             run backup.sh nightly
#   local.sh host <command...>  run a command in /opt/figcraft-local
#   local.sh down               stop everything, keep the data
#   local.sh clean              stop everything and remove what these commands made
#
# Then open https://figcraft.localhost/ (accept the self-signed certificate) and sign in as
# admin@example.com with local-test-password (LOCAL_ADMIN_PASSWORD overrides it): a test account
# of this stand-in only, made while the local data has no accounts.
# LOCAL_ALLOWLIST overrides IP_ALLOWLIST (default: the private ranges, so this computer gets in).
# Mail goes to Mailpit (http://localhost:8025/). LOCAL_SMTP_HOST, _PORT, _SECURITY, _USER, _PASSWORD
# and LOCAL_MAIL_FROM point it at a real server instead, from this shell only: never written here.
# LOCAL_S3=1 at `install` points the portal at RustFS (start it with `up s3`, then deploy and run
# `local.sh host docker exec figcraft-figcraft-portal-1 bidtech-portal create-bucket` once).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
pkg="$(cd "$here/.." && pwd)"

path=/opt/figcraft-local
registry=localhost:5000/bidtech
host_image=figcraft-local-host
# Docker Desktop on Windows wants C:/... for files of this checkout.
if command -v cygpath >/dev/null 2>&1; then pkg_host="$(cygpath -m "$pkg")"; here_host="$(cygpath -m "$here")"; else pkg_host="$pkg"; here_host="$here"; fi

host() {
  if ! docker image inspect "$host_image" >/dev/null 2>&1; then
    docker build -q -t "$host_image" -f "$here_host/Dockerfile.host" "$here_host" >/dev/null
  fi
  # The same path inside and outside, so the paths deploy.sh hands to `docker run -v` are right.
  # These are paths in Docker's Linux VM: Git Bash must not rewrite them. No entrypoint: the
  # image's own would turn a command named like a docker one (rm, ps, cp...) into `docker <command>`.
  MSYS_NO_PATHCONV=1 docker run --rm -i --entrypoint "" -v /var/run/docker.sock:/var/run/docker.sock -v "$path:$path" -w "$path" "$host_image" "$@"
}

local_compose() {
  docker compose -f "$pkg_host/compose.local.yml" "$@"
}

cmd="${1:-}"
shift || true
case "$cmd" in
  up)
    if [[ "${1:-}" == s3 ]]; then local_compose --profile s3 up -d --wait; else local_compose up -d --wait; fi
    ;;
  build)
    tag="${1:?usage: local.sh build <tag>}"
    LOCAL_REGISTRY="$registry" PUSH=1 bash "$here/build-images.sh" "$tag" figcraft.localhost
    ;;
  install)
    # As the deploy workflow does: a release older than .deployed-compose.yml keeps its compose file.
    host sh -c 'if [ -f .deployed-tag ] && [ -f compose.yml ] && [ ! -f .deployed-compose.yml ]; then cp compose.yml .deployed-compose.yml; fi'
    tar -C "$pkg" -cf - compose.yml common.sh backup.sh deploy.sh | host tar -xf - -C "$path"
    host bash -euc "cat >.env && chmod 600 .env && chmod 700 deploy.sh backup.sh" <<EOF
FIGCRAFT_IMAGE_PREFIX=$registry
GHCR_PULL_USER=
FIGCRAFT_DOMAIN=figcraft.localhost
TRAEFIK_NETWORK=figcraft-local-traefik
TRAEFIK_ENTRYPOINT=websecure
TRAEFIK_CERTRESOLVER=none
TRUSTED_PROXY=172.31.250.0/24
IP_ALLOWLIST=${LOCAL_ALLOWLIST:-10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,127.0.0.1/32}
MAX_FILE_MB=64
BACKUP_DIR=$path/backups
BACKUP_KEEP=3
PORTAL_BOOTSTRAP_ADMIN_EMAIL=admin@example.com
PORTAL_BOOTSTRAP_ADMIN_PASSWORD=${LOCAL_ADMIN_PASSWORD:-local-test-password}
SMTP_HOST=${LOCAL_SMTP_HOST:-mailpit}
SMTP_PORT=${LOCAL_SMTP_PORT:-1025}
SMTP_SECURITY=${LOCAL_SMTP_SECURITY:-none}
SMTP_USER=${LOCAL_SMTP_USER:-}
SMTP_PASSWORD=${LOCAL_SMTP_PASSWORD:-}
MAIL_FROM=${LOCAL_MAIL_FROM:-FigCraft <noreply@example.com>}
INVITE_DOMAINS=
EOF
    if [[ "${LOCAL_S3:-}" == 1 ]]; then
      host bash -euc "cat >>.env" <<EOF
S3_ENDPOINT=http://rustfs:9000
S3_BUCKET=figcraft
S3_PATH_STYLE=true
S3_ACCESS_KEY=${LOCAL_S3_ACCESS_KEY:-local-figcraft}
S3_SECRET_KEY=${LOCAL_S3_SECRET_KEY:-local-figcraft-secret}
EOF
    fi
    echo "installed in $path"
    ;;
  deploy)
    host ./deploy.sh "${1:?usage: local.sh deploy <tag>}" </dev/null
    ;;
  backup)
    host ./backup.sh nightly
    ;;
  host)
    host "$@"
    ;;
  down)
    host bash -c 'f=compose.yml; [[ -f .deployed-compose.yml ]] && f=.deployed-compose.yml; if [[ -f $f ]]; then COMPOSE_FILE=$f FIGCRAFT_TAG="$(cat .deployed-tag 2>/dev/null || echo none)" docker compose down; fi' || true
    local_compose --profile s3 down
    ;;
  clean)
    host bash -c 'f=compose.yml; [[ -f .deployed-compose.yml ]] && f=.deployed-compose.yml; if [[ -f $f ]]; then COMPOSE_FILE=$f FIGCRAFT_TAG="$(cat .deployed-tag 2>/dev/null || echo none)" docker compose down -v; fi' || true
    host bash -c "rm -rf $path/* $path/.env $path/.deployed-tag $path/.deployed-compose.yml" || true
    MSYS_NO_PATHCONV=1 docker volume rm figcraft-local-registry >/dev/null 2>&1 || true
    local_compose --profile s3 down -v
    docker volume rm figcraft-data 2>/dev/null || true
    for repo in figcraft-server figcraft-web figcraft-portal; do
      docker images "$registry/$repo" --format '{{.Repository}}:{{.Tag}}' | xargs -r docker rmi >/dev/null 2>&1 || true
    done
    docker rmi "$host_image" >/dev/null 2>&1 || true
    echo "cleaned (the dev build volumes figcraft-dev-* stay: see dev/cargo.sh)"
    ;;
  *)
    sed -n '2,23p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
