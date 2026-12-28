#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Always upload from the workspace root so the remote build can compile metac.
if command -v vercel >/dev/null; then
    exec vercel deploy "$@"
fi
exec npx vercel deploy "$@"
