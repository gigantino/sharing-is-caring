#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

commit=$(git rev-parse HEAD)
finished=false

wrangler() {
  node_modules/.bin/wrangler "$@"
}

live() {
  wrangler deployments status --json |
    jq -er '[.versions[] | select(.percentage == 100)][0].version_id'
}

restore() {
  local code=$?
  $finished && return
  trap '' INT TERM
  set +e
  if [[ $(live) == "$before" ]]; then
    echo "sharing.sh still runs $before."
  elif wrangler rollback "$before" --yes --message "Undo $commit"; then
    echo "::error::Put sharing.sh back to $before."
  else
    echo "::error::Could not put sharing.sh back. Run: npx wrangler rollback $before"
  fi
  exit "$((code == 0 ? 1 : code))"
}

before=$(live)
echo "sharing.sh runs $before."
trap restore EXIT
trap 'exit 130' INT TERM

echo "$commit" > assets/version.txt
output=$(mktemp)
WRANGLER_OUTPUT_FILE_PATH=$output wrangler versions upload --message "$commit"
version=$(jq -er 'select(.type == "version-upload").version_id' "$output")
wrangler versions deploy "$version@100%" --yes --message "$commit"

for attempt in 1 2 3; do
  if python3 scripts/verify.py --commit "$commit"; then
    finished=true
    break
  fi
  echo "Check $attempt of 3 failed."
  sleep 5
done
$finished
