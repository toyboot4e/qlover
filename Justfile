alias b := build
alias t := test
alias mt := many-tests
alias m := mutants
alias mm := mutants-main
alias mf := mutants-fix
alias e := e2e
alias dt := doctest
alias d := doc
alias c := check
alias f := fix
alias r := run
alias w := watch

# Recipes of the website, as in `just website dev`.
mod website

# Recipes of the server for feedback, as in `just feedback::test`.
mod feedback

[private]
default:
    @just --list

# Serves the website and rebuilds it on change, while taking the pictures of its tour if they are missing or older than the code.
serve:
    #!/usr/bin/env bash
    set -euo pipefail
    # The server watches the folder only if it exists when it starts.
    mkdir -p website/pictures
    taken=website/pictures/.taken
    if [ ! -e "$taken" ] || [ -n "$(find qlover qlover-core qlover-gui Cargo.lock -type f -newer "$taken" -print -quit)" ]; then
        (just tour || echo "the pictures of the tour are missing or old: see website/README.md" >&2) &
    fi
    exec just website::dev

# Builds qlover and its frontends.
build *args:
    cargo build {{ args }}

# `run-without-git` passes options of cargo to `run-new` by this.
[private]
runner := ""

# The empty `PATH` hides git, and only from qlover.
[private]
without_git := "--config 'target.\"cfg(all())\".runner=[\"/usr/bin/env\", \"PATH=/nonexistent\"]'"

# Runs qlover, as in `just run tui`.
run *args:
    cargo run -p qlover-app -- {{ args }}

# Runs qlover with the plugins next to this repository, such as a checkout of qlover-defaults.
run-defaults *args:
    QLOVER_PLUGINS={{ quote(parent_directory(justfile_directory())) }} cargo run -p qlover-app -- {{ args }}

# Runs qlover with the test configuration and dictionaries.
run-test *args:
    cargo run -p qlover-app -- --config qlover/testdata/config.toml {{ args }}

# Runs qlover as if the system did not let it type.
run-denied *args:
    QLOVER_FAKE_MISSING_PERMISSION=1 cargo run -p qlover-app -- {{ args }}

# Runs the GUI with its window as on `macos`, `windows` or `linux`.
run-as os *args:
    QLOVER_FAKE_OS={{ os }} cargo run -p qlover-app -- {{ args }}

# Runs qlover as for a new user: without configuration or plugins, in folders that last for the run.
run-new *args:
    #!/usr/bin/env bash
    set -euo pipefail
    home=$(mktemp -d)
    trap 'rm -rf "$home"' EXIT
    export XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" XDG_STATE_HOME="$home/state"
    # Otherwise, qlover would use the portable folder next to the built program.
    export QLOVER_FAKE_PROGRAM_DIR="$home/program"
    mkdir "$QLOVER_FAKE_PROGRAM_DIR"
    env -u QLOVER_PLUGINS cargo run -p qlover-app {{ runner }} -- {{ args }}

# Runs qlover as for a new user without git.
run-without-git *args:
    just runner={{ quote(without_git) }} run-new {{ args }}

# Saves pictures of `all` screens of the GUI, or those that differ `by_platform`, in a language such as `ja`, without opening a window.
screenshots which="all" to="screenshots" language="en":
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p {{ quote(to) }}
    to=$(cd {{ quote(to) }} && pwd)
    # The pictures do not depend on the plugins of the computer.
    home=$(mktemp -d)
    trap 'rm -rf "$home"' EXIT
    # The portable folder takes the place of that of the user on every platform.
    mkdir -p "$home/qlover-data/plugins"
    cp -R qlover/testdata/plugins/test "$home/qlover-data/plugins/test"
    # Only a git checkout has the buttons to update it.
    mkdir "$home/qlover-data/plugins/test/.git"
    env -u QLOVER_PLUGINS QLOVER_FAKE_PROGRAM_DIR="$home" QLOVER_SCREENSHOTS="$to" QLOVER_SCREENSHOTS_LANGUAGE={{ quote(language) }} \
        cargo test --quiet -p qlover-gui --features screenshots {{ quote("screenshots::" + which) }} -- --ignored
    echo "saved to $to"

# Takes the pictures of the tour of the website, with the folder of an installed qlover-defaults.
tour plugin=(env("XDG_DATA_HOME", home_directory() / ".local/share") / "qlover/plugins/qlover-defaults"):
    #!/usr/bin/env bash
    set -euo pipefail
    home=$(mktemp -d)
    trap 'rm -rf "$home"' EXIT
    mkdir -p "$home/qlover-data/plugins" "$home/png"
    # Dated before the build, so that `serve` notices what changes during it.
    touch "$home/png/.taken"
    take() {
        env -u QLOVER_PLUGINS QLOVER_FAKE_PROGRAM_DIR="$home" QLOVER_SCREENSHOTS="$home/png" \
            cargo test --quiet -p qlover-gui --features screenshots "screenshots::tour_$1" -- --ignored
    }
    take welcome
    ln -s {{ quote(plugin) }} "$home/qlover-data/plugins/qlover-defaults"
    take hello
    # `just serve` watches the folder itself, so only its contents are replaced.
    mkdir -p website/pictures
    rm -rf website/pictures/{linux,macos,windows}
    cp -Rp "$home/png/." website/pictures
    echo "saved to website/pictures"

# Takes the screenshots that differ by platform on GitHub, from the pushed `main`, and downloads them.
screenshots-ci to="screenshots/ci":
    #!/usr/bin/env bash
    set -euo pipefail
    url=$(gh workflow run screenshots.yml --ref main)
    echo "$url"
    run=${url##*/}
    gh run watch "$run" --compact --exit-status
    # Pictures of an earlier run would stay next to the new ones.
    rm -rf {{ quote(to) }}/screenshots-{linux,macos,windows}
    gh run download "$run" --dir {{ quote(to) }}
    echo "saved to {{ to }}"

# Draws the icons of the GUI and the website from their SVGs.
icons:
    resvg -w 256 qlover-gui/icons/app.svg qlover-gui/icons/app.png
    resvg -w 1024 qlover-gui/icons/app-macos.svg qlover-gui/icons/app-macos.png
    mkdir -p target
    for size in 16 32 128 256 512 1024; do resvg -w $size qlover-gui/icons/app-macos.svg target/app-macos-$size.png; done
    png2icns qlover-gui/icons/app-macos.icns target/app-macos-*.png
    resvg -w 36 qlover-gui/icons/tray.svg qlover-gui/icons/tray.png
    resvg -w 640 qlover-gui/icons/mark.svg qlover-gui/icons/mark.png
    resvg -w 96 qlover-gui/icons/app.svg qlover-gui/icons/about.png
    cp qlover-gui/icons/app.svg website/public/favicon.svg
    for size in 16 24 32 48 256; do resvg -w $size -h $size qlover-gui/icons/app.svg "${TMPDIR:-/tmp}/qlover-$size.png"; done
    scripts/ico.ts qlover-app/windows/qlover.ico "${TMPDIR:-/tmp}"/qlover-{16,24,32,48,256}.png

# Runs the tests with nextest, then the doctests, which nextest cannot run.
test *args:
    cargo nextest run {{ args }}
    cargo test --doc

# Generates the JSON Schemas in `schema/` from the types of the files.
schema:
    UPDATE_SCHEMA=1 cargo nextest run -p qlover schemas_are_current

# Runs the tests with 10000 proptest cases each.
many-tests *args:
    PROPTEST_CASES=10000 cargo nextest run {{ args }}

# cargo-mutants ignores `cfg`, so these skip what this system does not compile or test. `.cargo/mutants.toml` has the other excludes.
[private]
mutants_excludes := not_updater + (if os() == "macos" { "" } else { not_macos }) + (if os() == "linux" { "" } else { not_linux }) + (if os() == "windows" { on_windows } else { "" })

# The updater needs a feature that cargo-mutants cannot pass to the other crates, so `mutants-update` checks it.
[private]
not_updater := "-e 'qlover-app/src/update.rs' -e 'qlover-app/src/update/**' "

[private]
not_macos := "-e 'qlover/src/output/macos.rs' -e 'qlover/src/output/macos/**' -e 'qlover/src/permission/macos.rs' -e 'qlover-gui/src/macos.rs' "

[private]
not_linux := "-e 'qlover/src/output/x11.rs' -E 'src/permission[.]rs.*(is_denied|serial_port)' -E 'plover_hid/device[.]rs.*&&.* in denied' -E 'output/layout[.]rs.*delete ! in is_used' "

# The tests of serial ports need pseudo terminals.
[private]
on_windows := "-e 'qlover/src/input/serial.rs' "

# Looks for untested code with cargo-mutants, skipping what the tests caught in earlier runs.
mutants *args:
    cargo mutants {{ mutants_excludes }} --iterate {{ args }}

# Looks for untested code again, with what the tests caught in earlier runs.
mutants-fresh *args:
    cargo mutants {{ mutants_excludes }} {{ args }}

# Looks for untested code of the updater.
mutants-update *args:
    cargo mutants -p qlover-app --features self-update -f 'qlover-app/src/update/**' --output target {{ args }}

# Checks mutants of `main` in what changed since the last run, in `all` code, or since a commit.
mutants-main since="":
    #!/usr/bin/env bash
    set -euo pipefail
    since={{ quote(since) }}
    # This worktree stays, so that the results do too.
    tree="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.claude/worktrees/mutants"
    [ -d "$tree" ] || git worktree add --detach "$tree" main
    git -C "$tree" switch --quiet --detach main
    cd "$tree"
    commit=$(git rev-parse HEAD)
    last=refs/mutants/last
    base=${since:-$(git rev-parse --quiet --verify "$last" || echo all)}
    options=(-j 2)
    if [ "$base" != all ]; then
        diff=$(mktemp)
        trap 'rm -f "$diff"' EXIT
        git diff "$base" "$commit" -- '*.rs' > "$diff"
        options+=(--in-diff "$diff")
    fi
    echo "mutants of $commit since $base"
    status=0
    cargo mutants {{ mutants_excludes }} "${options[@]}" || status=$?
    # Missed mutants and timeouts end with 2 and 3. Other failures leave code unchecked.
    case $status in
        0 | 2 | 3) [ -n "$since" ] && [ "$since" != all ] || git update-ref "$last" "$commit" ;;
    esac
    exit "$status"

# Adds tests for missed mutants with Claude Code. The argument is that of `mutants-main`.
mutants-fix since="":
    claude "/mutants-fix {{ since }}"

# Runs the end-to-end tests of the keyboard and the output backends, which type into the desktop.
e2e *args:
    cargo nextest run --run-ignored only {{ args }}

# Runs the end-to-end tests of the output on Linux in Docker, as the `e2e` check of Nix does in a virtual machine.
e2e-linux:
    docker run --rm --privileged --network=host \
        --volume {{ quote(justfile_directory()) }}:/src:ro --volume qlover-nix:/nix \
        nixos/nix:2.36.1 sh -c ' \
            git config --global --add safe.directory "*" \
            && nix --extra-experimental-features "nix-command flakes" run "git+file:///src#e2e"'

# Types into xterm by several keyboard layouts on this X11 display, which takes the focus for some seconds.
e2e-x11-terminal *args:
    cargo nextest run -p qlover --lib --run-ignored only --ignore-default-filter -E 'test(/^output::x11::terminal::/)' {{ args }}

# Types into the Japanese input method of Windows, which takes the focus for some seconds.
e2e-windows-ime *args:
    cargo nextest run -p qlover --lib --run-ignored only --ignore-default-filter -E 'test(/^output::windows::e2e::ime_/)' {{ args }}

# Tests a plugged-in Uni v4 with the Javelin firmware, without touching it. Quit qlover first.
test-uni-v4-javelin *args:
    cargo nextest run -p qlover --test device --run-ignored only --ignore-default-filter -j 1 -E 'not test(by_hand)' {{ args }}

# Tells you which keys of a Uni v4 with the Javelin firmware to press, and when to unplug it. Quit qlover first.
test-uni-v4-javelin-by-hand *args:
    cargo nextest run -p qlover --test device --run-ignored only --ignore-default-filter --no-capture -E 'test(by_hand)' {{ args }}

# Runs the doctests.
doctest *args:
    cargo test --doc {{ args }}

# Removes the build output in `target/`.
clean *args:
    cargo clean {{ args }}

# Builds the docs. Pass `--open` to view them in the browser.
doc *args:
    cargo doc --no-deps --document-private-items {{ args }}

# Rebuilds the docs on every change (needs `cargo-watch`).
watch *args:
    cargo watch -x 'doc --no-deps --document-private-items' {{ args }}

# Prints every docstring with its item path.
docs-list:
    scripts/list-docs.ts

# Prints every comment that is not a docstring, in all files or the given ones.
comments-list *paths:
    scripts/list-comments.ts {{ paths }}

# Prints every comment of the configuration files, in all of them or the given ones.
config-comments-list *paths:
    scripts/list-config-comments.ts {{ paths }}

# Formats all files that `treefmt.toml` lists, or the given ones.
fmt *paths:
    treefmt {{ paths }}

# Reviews and fixes the docstrings with Claude Code.
docs-fix:
    claude /docs-fix

# Reviews and fixes the other comments with Claude Code, in all files or the given ones.
docs-fix-comments *paths:
    claude "/docs-fix comments {{ paths }}"

# Reviews and fixes the comments of the configuration files with Claude Code, in all of them or the given ones.
docs-fix-config *paths:
    claude "/docs-fix config {{ paths }}"

# Runs every linter of the commit hook on all files, then lints for the other platforms. `just fix` formats.
check:
    hk check --all
    just check-targets

# Checks the dependencies for security advisories.
advisories:
    cargo deny check advisories

# Checks that the links of the Markdown files, the source and the website are alive, those to this repository as of the checkout. The commit hook checks the relative ones. The wiki of Plover and the shop of Yusha Kobo refuse programs.
links *args:
    git ls-files -z '*.md' '*.rs' 'website/src/*.ts' 'website/src/*.tsx' | xargs -0 lychee --no-progress --scheme http --scheme https --scheme file \
        --include-fragments --exclude-loopback --root-dir "$PWD" \
        --remap "https://github.com/toyboot4e/qlover/blob/main/ file://$PWD/" \
        --remap "https://raw.githubusercontent.com/toyboot4e/qlover/main/(schema(/[a-z0-9-]+[.]json)?).* file://$PWD/"'$1' \
        --exclude "^file://$PWD/(docs/[a-z-]+|download)/?$" \
        --exclude '^file:///%7B' --exclude '^https://plover[.]wiki/' --exclude '^https://shop[.]yushakobo[.]jp/' {{ args }}

# Lints the code of the other platforms, for the targets in `rust-toolchain.toml`.
check-targets:
    cargo clippy --all-targets --target x86_64-unknown-linux-gnu -- -D warnings
    cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
    cargo clippy -p qlover --lib --target wasm32-unknown-unknown -- -D warnings
    cargo clippy -p qlover-firmware --lib --target thumbv6m-none-eabi -- -D warnings

# Builds the steno engine for the firmware of keyboards, as for `thumbv6m-none-eabi`.
firmware target:
    cargo build -p qlover-firmware --profile firmware --target {{ target }}

# Runs the engine with a table of `qlover export` in QEMU, and compares it with this computer.
emulate table target="thumbv7em-none-eabihf":
    qlover-firmware/emulator/run.ts {{ quote(table) }} {{ target }}

# Puts the engine on a plugged-in Uni v4 through QMK, tests it there, and restores the keyboard. Quit qlover first.
test-uni-v4-qmk command="all" *table:
    qlover-firmware/uni-v4-test/run.ts {{ command }} {{ table }}

# Prints the size, dependencies, build time and loading speed of the release build as JSON.
metrics:
    @bun .github/metrics.ts measure

# Reports outdated crates, flake inputs, GitHub Actions and npm packages, without changing anything.
outdated:
    @scripts/update.ts report

# Updates crates, flake inputs, GitHub Actions and npm packages in the working tree, and reports what is left. Breaking updates are included, so the code may need fixes.
update:
    @scripts/update.ts update
    git diff --stat

# Updates qlover-defaults in `flake.lock` to its latest commit on GitHub, and commits that.
update-defaults:
    nix flake update qlover-defaults
    git diff --quiet flake.lock || git commit -m "build: update qlover-defaults" flake.lock

# Creates the keys that releases are signed by, once, and gives them to the workflow on GitHub.
release-keys *args:
    @scripts/release-keys.ts {{ args }}

# Commits and tags a version, as in `just release 0.2.0`. Once pushed, the tag makes GitHub draft the release.
release version:
    #!/usr/bin/env bash
    set -euo pipefail
    version={{ quote(version) }}
    [ "$(git branch --show-current)" = main ] || { echo "not on main" >&2; exit 1; }
    git diff --quiet HEAD || { echo "commit or stash your changes first" >&2; exit 1; }
    if [ "$(scripts/release.ts version)" != "$version" ]; then
        cargo set-version --workspace "$version"
        git commit -m "chore: release $version" Cargo.toml Cargo.lock '*/Cargo.toml'
    fi
    git tag --annotate "v$version" --message "Qlover $version"
    echo "now: git push origin main v$version, then publish the draft on the releases page"

# Applies the formatters and lint fixes of the commit hook to all files.
fix:
    hk fix --all
