#!/bin/sh
# Run the TypeScript-oracle adapter. The oracle checkout path is intentionally
# fixed for the vm3 support machine and the adapter itself remains read-only.
cd /Users/devin/repos/deepseek-harness
exec ./node_modules/.bin/tsx "$(cd "$(dirname "$0")" && pwd)/oracle_adapter.mts"
