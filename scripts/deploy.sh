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

check() {
  for attempt in 1 2 3; do
    python3 scripts/verify.py --commit "$commit" --previews $working "$@" &
    wait $! && return
    echo "Check $attempt of 3 failed."
    sleep 20 &
    wait $!
  done
  return 1
}

restore() {
  local code=$?
  $finished && return
  trap '' INT TERM
  set +e
  if [[ $(live) == "$before" ]]; then
    echo "::error::Visitors still get $before."
  elif wrangler rollback "$before" --yes --message "Undo $commit"; then
    echo "::error::Put sharing.sh back to $before."
  else
    echo "::error::Could not put sharing.sh back. Run: npx wrangler rollback $before"
  fi
  exit "$((code == 0 ? 1 : code))"
}

before=$(live)
working=$(python3 scripts/verify.py --working)
echo "sharing.sh runs $before. Working previews: $working"
trap restore EXIT
trap 'exit 130' INT TERM

echo "$commit" > assets/version.txt
output=$(mktemp)
WRANGLER_OUTPUT_FILE_PATH=$output wrangler versions upload --message "$commit"
version=$(jq -er 'select(.type == "version-upload").version_id' "$output")

wrangler versions deploy "$before@100%" "$version@0%" --yes --message "Try $commit"
check --version "$version"

wrangler versions deploy "$version@100%" --yes --message "$commit"
check
finished=true
