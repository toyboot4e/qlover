#!/usr/bin/env bash
# Updates and commits `flake.lock` unless its last commit has the latest qlover-defaults on GitHub, and then fails.
set -euo pipefail

locked=$(git show HEAD:flake.lock | jq -r '.nodes."qlover-defaults".locked.rev')
latest=$(git ls-remote https://github.com/toyboot4e/qlover-defaults HEAD | cut -f1)
if [ "$locked" != "$latest" ]; then
    just update-defaults
    echo "updated qlover-defaults from ${locked::7} to ${latest::7}: push again to include it" >&2
    exit 1
fi
