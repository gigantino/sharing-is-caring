#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

discord() {
  local method=$1 path=$2
  shift 2
  printf 'header = "Authorization: Bot %s"\n' "$DISCORD_TOKEN" |
    curl -sS --fail-with-body --config - -A 'DiscordBot (https://sharing.sh, 1.0)' -X "$method" "https://discord.com/api/v10/$path" "$@"
}

id=$(discord GET applications/@me | jq -er .id)
discord PATCH applications/@me --json '{
  "interactions_endpoint_url": "https://sharing.sh/discord",
  "integration_types_config": {
    "0": { "oauth2_install_params": { "scopes": ["applications.commands"], "permissions": "0" } },
    "1": { "oauth2_install_params": { "scopes": ["applications.commands"], "permissions": "0" } }
  }
}' | jq -r '.message // "\(.name) answers at \(.interactions_endpoint_url)"'
discord PUT "applications/$id/commands" --json @discord.json | jq -r '.[].name'
