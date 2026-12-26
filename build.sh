#!/bin/sh
set -eu
cd "$(dirname "$0")"

blood pkg fetch
mkdir -p build/browser
rm -f build/*.js build/*.wasm
BLOOD_WASM_LD="$PWD/worker/wasm-ld" \
  blood build worker --target wasm32-unknown-unknown --emit cdylib --opt z --lto full -o build/sharing.wasm
blood build browser --target wasm32-unknown-unknown --emit cdylib --opt z --lto full -o build/browser/parser.wasm
cp worker/*.js build/
sh discord/build.sh
echo "export default '$(gzip -9nc build/browser/parser.wasm | base64 -w0)'" > assets/parser.wasm.js
python3 scripts/extension.py
