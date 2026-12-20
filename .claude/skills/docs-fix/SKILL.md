---
name: docs-fix
description: Review and fix the docstrings of the qlover crate against its review rules. Use when the user asks to check, review or fix the docstrings or docs of qlover, or after adding or changing items there.
---

# Fix qlover docstrings

Run every command at the repository root.

1. Read the "Docstrings" rules in `.agents/REVIEW.md`.
2. Run `scripts/list-docs.sh`. It prints every docstring with its file, line and item path, such as
   `qlover/src/model/keys.rs:89 struct Stroke`.
3. Check each docstring against the rules. Read a source file only to confirm a fix or a behavior claim.
4. Fix the violations in the sources. Leave docstrings that follow the rules unchanged.
5. Run `cargo fmt` to wrap the docstrings. Then run `cargo clippy --locked --all-targets -- -D warnings` and
   `cargo doc --locked --no-deps --document-private-items`, and fix what they report.
6. Report each changed docstring as before → after.
