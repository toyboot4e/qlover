#!/usr/bin/env bash
# Checks that `flake.lock` has the latest commit of qlover-defaults on GitHub.
set -euo pipefail

locked=$(jq -r '.nodes."qlover-defaults".locked.rev' flake.lock)
latest=$(git ls-remote https://github.com/toyboot4e/qlover-defaults HEAD | cut -f1)
if [ "$locked" != "$latest" ]; then
    echo "flake.lock has qlover-defaults ${locked::7}, not ${latest::7}: run \`just update-defaults\`" >&2
    exit 1
fi
