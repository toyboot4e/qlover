#!/bin/sh
# `sudo` drops `LD_LIBRARY_PATH` even with `-E`, and the GUI tests need it to find `qlover-gui-dylib`.
exec sudo -E env "LD_LIBRARY_PATH=$LD_LIBRARY_PATH" "$@"
