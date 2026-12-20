# https://github.com/casey/just

alias b := build
alias t := test
alias mt := many-tests
alias e := e2e
alias dt := doctest
alias d := doc
alias c := check
alias f := fix
alias r := run
alias w := watch

# Lists the recipes.
[private]
default:
    @just --list

# Builds the crate.
build *args:
    cargo build {{ args }}

# Runs a binary crate of the workspace.
run crate="qlover" *args:
    cargo run -p {{ crate }} {{ args }}

# Runs a binary crate of the workspace with the test configuration and dictionaries.
run-test crate="qlover" *args:
    cargo run -p {{ crate }} -- --config qlover/testdata/config.toml {{ args }}

# Runs the tests with nextest, then the doctests, which nextest cannot run.
test *args:
    cargo nextest run {{ args }}
    cargo test --doc

# Runs the tests with 10000 proptest cases each.
many-tests *args:
    PROPTEST_CASES=10000 cargo nextest run {{ args }}

# Runs the end-to-end tests of the output backends, which type into the desktop.
e2e *args:
    cargo nextest run --run-ignored only {{ args }}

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
    scripts/list-docs.sh

# Formats the code and wraps the comments. Pass `--check` to only check.
fmt *args:
    cargo fmt {{ args }}

# Reviews and fixes the docstrings with Claude Code.
docs-fix:
    claude /docs-fix

# Checks formatting, lints and doc links.
check:
    just fmt --check
    cargo clippy --all-targets -- -D warnings
    just check-targets
    cargo doc --no-deps --document-private-items

# Lints the code of the other platforms, for the targets in `rust-toolchain.toml`.
check-targets:
    cargo clippy --all-targets --target x86_64-unknown-linux-gnu -- -D warnings
    cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
    cargo clippy -p qlover --lib --target wasm32-unknown-unknown -- -D warnings

# Serves the website and rebuilds it on change.
[working-directory('website')]
website-dev:
    bun install --frozen-lockfile
    bun run dev

# Builds the website into `website/dist`.
[working-directory('website')]
website-build:
    bun install --frozen-lockfile
    bun run build

# Runs the website's tests.
[working-directory('website')]
website-test *args:
    bun install --frozen-lockfile
    bun test {{ args }}

# Lints and typechecks the website.
[working-directory('website')]
website-check:
    bun install --frozen-lockfile
    bun run check

# Formats the code and applies clippy's fixes.
fix:
    just fmt
    cargo clippy --all-targets --fix --allow-dirty
