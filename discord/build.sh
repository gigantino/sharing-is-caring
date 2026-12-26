#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

mkdir -p build/discord
blood build discord --target wasm32-unknown-unknown --emit cdylib --opt z --lto full -o build/discord/bot.wasm
