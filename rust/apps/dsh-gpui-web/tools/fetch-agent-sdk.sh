#!/bin/bash
# Puts Anthropic's Agent SDK into a folder of the app, where Claude chats load
# it: fetch-agent-sdk.sh <folder>. The SDK is not part of this repository, whose
# license does not cover it. Nothing of the package is run. It starts the
# person's own Claude Code, so none is packaged.
set -euo pipefail
folder="${1:?usage: fetch-agent-sdk.sh <folder>}"
version=0.3.358
sha512=rvQrBEsWvsh0fBhu0v9gUTtub2UPiw6cJxkrclM8MZrSc9Xzh+7yd9aI1+330vPDDdxZpk65GYoGyCnWIMnKJQ==
if [ "$(cat "$folder/version" 2>/dev/null)" = "$version" ] && [ -s "$folder/sdk.mjs" ]; then
  exit 0
fi
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT
curl -fsSL --proto '=https' -o "$work/sdk.tgz" \
  "https://registry.npmjs.org/@anthropic-ai/claude-agent-sdk/-/claude-agent-sdk-$version.tgz"
found="$(openssl dgst -sha512 -binary "$work/sdk.tgz" | base64 | tr -d '\n')"
if [ "$found" != "$sha512" ]; then
  echo "the Agent SDK $version is not the expected file: sha512-$found" >&2
  exit 1
fi
tar -xzf "$work/sdk.tgz" -C "$work" package/sdk.mjs package/LICENSE.md
mkdir -p "$folder"
cp "$work/package/sdk.mjs" "$work/package/LICENSE.md" "$folder/"
printf '%s\n' "$version" > "$folder/version"
