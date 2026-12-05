#!/usr/bin/env bash
# Platform-layer lint: web_sys, js_sys and wasm_bindgen are browser APIs and
# may only appear inside a platform/ module. Any other Rust file in the GPUI
# app or the client crates that names them fails, with the file and line.
#
#   check-rust-platform-layer.sh [files...]
#
# With file arguments, only those files are checked (the lefthook use);
# without arguments the whole tree is scanned (the pre-handover use). A file
# is exempt when its path contains a /platform/ segment or it is the
# web-sys-native stand-in crate, which phase 7 deletes.
set -euo pipefail

root=$(git rev-parse --show-toplevel)

is_exempt() {
  case "$1" in
    */platform/*) return 0 ;;
    *web-sys-native/*) return 0 ;;
  esac
  return 1
}

in_scope() {
  case "$1" in
    rust/apps/dsh-gpui-web/src/*|rust/crates/*) return 0 ;;
  esac
  return 1
}

if [ $# -gt 0 ]; then
  candidates="$@"
else
  candidates=$(cd "$root" && grep -rlE 'web_sys|js_sys|wasm_bindgen' \
    rust/apps/dsh-gpui-web/src rust/crates 2>/dev/null | grep '\.rs$' || true)
fi

violations=0
for file in $candidates; do
  case "$file" in
    *.rs) ;;
    *) continue ;;
  esac
  in_scope "$file" || continue
  is_exempt "$file" && continue
  path="$root/$file"
  [ -f "$path" ] || path="$file"
  [ -f "$path" ] || continue
  hits=$(grep -nE 'web_sys|js_sys|wasm_bindgen' "$path" || true)
  if [ -n "$hits" ]; then
    violations=1
    echo "platform layer lint: $file names a browser API outside platform/:"
    echo "$hits" | head -5 | sed 's/^/  /'
  fi
done

if [ "$violations" -ne 0 ]; then
  echo "Move browser API use behind the platform layer (src/platform/)."
  exit 1
fi
