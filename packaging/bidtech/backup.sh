#!/usr/bin/env bash
# Archive the figcraft-data volume while the server is stopped (a copy of a running server can
# lose a file's latest changes: docs/server.md, "Backups"). Run from DEPLOY_PATH.
#
# Usage: backup.sh <nightly|deploy> [--leave-stopped]
#   nightly          for cron; the server starts again afterwards
#   deploy           deploy.sh, before it starts the new version
#   --leave-stopped  don't start the server again (deploy.sh starts the new one)
#
# Archives: $BACKUP_DIR/figcraft-<kind>-<UTC time>-<image tag>.tar.gz, owned by the user running
# this, readable by it only; the newest BACKUP_KEEP of each kind are kept. They hold every file:
# also copy them off this machine.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
# shellcheck source=common.sh
. ./common.sh

kind="${1:-}"
[[ "$kind" == nightly || "$kind" == deploy ]] || die "usage: backup.sh <nightly|deploy> [--leave-stopped]"
leave_stopped=0
[[ "${2:-}" == --leave-stopped ]] && leave_stopped=1

[[ -f .env ]] || die ".env not found in $PWD"
backup_dir="$(env_value BACKUP_DIR /opt/figcraft/backups)"
keep="$(env_value BACKUP_KEEP 14)"
[[ "$backup_dir" == /* ]] || die "BACKUP_DIR must be an absolute path"
[[ "$keep" =~ ^[1-9][0-9]*$ ]] || die "BACKUP_KEEP must be a whole number above 0"

if ! docker volume inspect figcraft-data >/dev/null 2>&1; then
  echo "no figcraft-data volume yet: nothing to back up"
  exit 0
fi

# Compose needs a tag to read compose.yml; the one running is the one deployed last.
deployed="$(cat .deployed-tag 2>/dev/null || true)"
export FIGCRAFT_TAG="${FIGCRAFT_TAG:-${deployed:-unknown}}"
label="${deployed:-unknown}"

mkdir -p "$backup_dir"
name="figcraft-$kind-$(date -u +%Y%m%dT%H%M%SZ)-$label.tar.gz"

was_running=0
if [[ -n "$(docker compose ps --status running -q figcraft-server 2>/dev/null)" ]]; then was_running=1; fi

start_again() {
  if [[ "$was_running" == 1 ]]; then docker compose start figcraft-server >/dev/null || true; fi
  return 0
}

if [[ "$was_running" == 1 ]]; then docker compose stop figcraft-server >/dev/null; fi

# Root inside the container reads the server's files; the archive is handed to this user.
if ! docker run --rm \
  -e NAME="$name" -e OWNER="$(id -u):$(id -g)" \
  -v figcraft-data:/data:ro -v "$backup_dir":/backup \
  alpine:3 sh -euc 'tar czf "/backup/.$NAME.part" -C /data . && chown "$OWNER" "/backup/.$NAME.part" && chmod 600 "/backup/.$NAME.part" && mv "/backup/.$NAME.part" "/backup/$NAME"'; then
  start_again
  die "the backup failed; the server was started again"
fi

if [[ "$leave_stopped" == 0 ]]; then start_again; fi

# Keep the newest $keep archives of this kind.
find "$backup_dir" -maxdepth 1 -name "figcraft-$kind-*.tar.gz" -type f -printf '%T@ %p\n' |
  sort -rn | tail -n +"$((keep + 1))" | cut -d' ' -f2- | while IFS= read -r old; do rm -f -- "$old"; done

echo "backed up to $backup_dir/$name"
