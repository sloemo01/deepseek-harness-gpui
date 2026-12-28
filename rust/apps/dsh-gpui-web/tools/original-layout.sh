#!/bin/sh
# Give the resources of DSH.app the places in which plugins look for the
# original application's packages, its command line and its package manager.
#
#   original-layout.sh <Resources> <pnpm package>
#
# <Resources> already holds node_modules and runtime/bin. The original keeps its
# packages in app.asar/dsh/node_modules. Here that is a directory of links, so
# each package stays at the one place where Node finds it. Only the desktop
# host is a copy: its cli.js locates the package manager from its own path.
set -eu

resources="${1:?Resources directory}"
pnpm="${2:?pnpm package}"
host="@deepseek-ai/dsh-desktop-host"
packages="$resources/app.asar/dsh/node_modules"

[ -f "$resources/node_modules/$host/lib/cli.js" ] || { echo "missing $host in $resources/node_modules" >&2; exit 1; }
[ -f "$pnpm/bin/pnpm.mjs" ] || { echo "no pnpm package: $pnpm" >&2; exit 1; }

rm -rf "$resources/app.asar" "$resources/runtime/Resources" "$resources/runtime/cli" "$resources/runtime/primary-runtime/dependencies/pnpm"
mkdir -p "$packages/@deepseek-ai" "$resources/runtime/Resources" "$resources/runtime/cli/bin" "$resources/runtime/primary-runtime/dependencies"
for package in "$resources/node_modules/"*; do
  name="$(basename "$package")"
  [ "$name" = "@deepseek-ai" ] || ln -s "../../../node_modules/$name" "$packages/$name"
done
for package in "$resources/node_modules/@deepseek-ai/"*; do
  name="$(basename "$package")"
  [ "@deepseek-ai/$name" = "$host" ] || ln -s "../../../../node_modules/@deepseek-ai/$name" "$packages/@deepseek-ai/$name"
done
cp -c -R "$resources/node_modules/$host" "$packages/$host"

# The other two programs in it are for Windows.
cp -c -R "$pnpm" "$resources/runtime/primary-runtime/dependencies/pnpm"
rm -f "$resources/runtime/primary-runtime/dependencies/pnpm/dist/vendor/"*.exe

# Some plugins start from the program that runs them, and expect the
# application's Resources beside its directory.
ln -s "../../app.asar" "$resources/runtime/Resources/app.asar"

cat > "$resources/runtime/cli/bin/dsh" <<'SCRIPT'
#!/bin/sh
# The dsh command line of this application, for its own profiles.
file="$0"
while [ -L "$file" ]; do
  link="$(readlink "$file")"
  case "$link" in /*) file="$link" ;; *) file="$(dirname "$file")/$link" ;; esac
done
here="$(cd "$(dirname "$file")" && pwd -P)"
export DSH_HOME="${DSH_HOME:-$HOME/Library/Application Support/DeepSeek Harness GPUI/profile/home}"
exec "$here/../../bin/node" --expose-internals "$here/../../../app.asar/dsh/node_modules/@deepseek-ai/dsh-desktop-host/lib/cli.js" "$@"
SCRIPT
chmod 755 "$resources/runtime/cli/bin/dsh"
