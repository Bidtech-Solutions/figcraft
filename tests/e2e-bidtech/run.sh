#!/usr/bin/env bash
# Run the Bidtech end-to-end tests against the local stack (packaging/bidtech/dev/local.sh, with a
# portal release deployed) in Playwright's own image: no Node or browsers needed on this computer.
#
#   tests/e2e-bidtech/run.sh            all tests, with a restart of the portal in between
#   tests/e2e-bidtech/run.sh check      only the last test, on what the last full run left: the
#                                       data after a redeploy, a rollback or a restore
#
# npm packages stay in the Docker volume figcraft-e2e-node (docker volume rm figcraft-e2e-node).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if command -v cygpath >/dev/null 2>&1; then here_host="$(cygpath -m "$here")"; else here_host="$here"; fi
image=mcr.microsoft.com/playwright:v1.62.0-noble
network=figcraft-local-traefik
portal=figcraft-figcraft-portal-1

traefik_ip="$(docker inspect -f "{{(index .NetworkSettings.Networks \"$network\").IPAddress}}" figcraft-local-traefik-1)"
[[ -n "$traefik_ip" ]] || { echo "error: the local Traefik isn't running (packaging/bidtech/dev/local.sh up)" >&2; exit 1; }
docker inspect "$portal" >/dev/null 2>&1 || { echo "error: no $portal: deploy a portal release (local.sh deploy <tag>)" >&2; exit 1; }

# fonts.spec.ts adds a font to the library: the brand font the image build downloaded and checked
# (packaging/bidtech/fonts.lock), not one of the editor's own.
font="$here/../../dist/bidtech/portal-image/fonts/PlusJakartaSans[wght].ttf"
if [[ -f "$font" ]]; then mkdir -p "$here/state" && cp "$font" "$here/state/brand-font.ttf"; fi

e2e_run="$(date +%s)"
playwright() {
  # The lock file is made by the first run (npm install) and used as is afterwards (npm ci).
  MSYS_NO_PATHCONV=1 docker run --rm --init --ipc=host \
    --network "$network" --add-host "figcraft.localhost:$traefik_ip" \
    -e TRAEFIK_IP="$traefik_ip" -e E2E_RUN="$e2e_run" -e E2E_ADMIN_PASSWORD="${LOCAL_ADMIN_PASSWORD:-local-test-password}" \
    -v "$here_host:/e2e" -v figcraft-e2e-node:/e2e/node_modules -w /e2e \
    "$image" bash -c 'if [[ -f package-lock.json ]]; then npm ci --no-audit --no-fund --silent; else npm install --no-audit --no-fund --silent; fi && npx playwright test "$@"' _ "$@"
}

if [[ "${1:-}" == check ]]; then
  [[ -f "$here/state/run.json" ]] || { echo "error: no state/run.json: run all tests first" >&2; exit 1; }
  playwright --grep @after-restart
  exit 0
fi

playwright --grep-invert @after-restart

echo "== restarting $portal"
docker restart "$portal" >/dev/null
for _ in $(seq 1 60); do
  [[ "$(docker inspect -f '{{.State.Health.Status}}' "$portal")" == healthy ]] && break
  sleep 2
done
[[ "$(docker inspect -f '{{.State.Health.Status}}' "$portal")" == healthy ]] || { echo "error: $portal isn't healthy after the restart" >&2; exit 1; }

playwright --grep @after-restart
