# https://github.com/casey/just

alias b := build
alias t := test
alias mt := many-tests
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

# Runs the executable.
run *args:
    cargo run {{ args }}

# Runs the unit tests and doctests.
test *args:
    cargo test {{ args }}

# Runs the tests with 10000 proptest cases each.
many-tests *args:
    PROPTEST_CASES=10000 cargo test {{ args }}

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

# Prints every docstring with its item path (nightly only).
docs-list:
    scripts/list-docs.sh

# Formats the code and wraps the comments with `rustfmt.nightly.toml` (nightly only). Pass `--check` to only check.
fmt *args:
    cargo +nightly fmt {{ args }} -- --config-path rustfmt.nightly.toml

# Reviews and fixes the docstrings with Claude Code.
docs-fix:
    claude /docs-fix

# Checks formatting, lints and doc links.
check:
    just fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo doc --no-deps --document-private-items

# Formats the code and applies clippy's fixes.
fix:
    just fmt
    cargo clippy --all-targets --fix --allow-dirty
