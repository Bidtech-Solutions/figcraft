# shellcheck shell=bash
# Shared by deploy.sh and backup.sh, which run on the server from DEPLOY_PATH. Source it.

# The value of KEY in ./.env, or the default. .env is read, never sourced: a value is data, not
# shell code.
env_value() {
  local key="$1" default="${2:-}" line value
  line="$(grep -E "^${key}=" .env 2>/dev/null | tail -n 1 || true)"
  value="${line#*=}"
  # Compose allows quoted values; take the quotes off.
  value="${value%\"}"
  value="${value#\"}"
  value="${value%\'}"
  value="${value#\'}"
  if [[ -z "$line" || -z "$value" ]]; then value="$default"; fi
  printf '%s' "$value"
  return 0
}

die() {
  echo "error: $*" >&2
  exit 1
}
