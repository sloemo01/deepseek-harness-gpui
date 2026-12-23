#!/bin/sh
# Write the driver's tool names, parameter types, enumerations and required
# parameters to the test fixture of dsh-experimental-computer-use-cua-driver-native.
set -eu
cd "$(dirname "$0")"
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
echo '{"id":1,"method":"tools"}' |
  { cat; sleep 2; } |
  CUA_DRIVER_RS_HOME="$home" target/release/dsh-computer-use serve |
  /usr/bin/python3 -c '
import json, sys
tools = json.load(sys.stdin)["result"]["tools"]
def brief(tool):
    schema = tool["inputSchema"]
    return {
        "properties": {name: {key: value[key] for key in ("type", "enum") if key in value}
                       for name, value in schema.get("properties", {}).items()},
        "required": schema.get("required", []),
    }
json.dump({tool["name"]: brief(tool) for tool in tools}, sys.stdout, indent=1, sort_keys=True)
print()
' > ../crates/experimental/computer-use-cua-driver-native/tests/driver-catalog.json
