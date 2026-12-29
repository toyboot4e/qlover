---
name: docs-fix
description: Review and fix the docstrings of the qlover crate against its review rules, or the other comments of the workspace when the argument is `comments`. Use when the user asks to check, review or fix the docstrings, docs or comments of qlover, or after adding or changing items there.
argument-hint: "[comments [path...]]"
---

# Fix qlover docstrings or comments

Run every command at the repository root. Arguments: `$ARGUMENTS`

With `comments`, follow "Comments" below. Otherwise follow "Docstrings".

## Docstrings

1. Read the "Docstrings" rules in `.agents/REVIEW.md`.
2. Run `scripts/list-docs.sh`. It prints every docstring with its file, line and item path, such as
   `qlover/src/model/keys.rs:89 struct Stroke`.
3. Check each docstring against the rules. Read a source file only to confirm a fix or a behavior claim.
4. Fix the violations in the sources. Leave docstrings that follow the rules unchanged.
5. Run `cargo fmt` to wrap the docstrings. Then run `cargo clippy --locked --all-targets -- -D warnings` and
   `cargo doc --locked --no-deps --document-private-items`, and fix what they report.
6. Report each changed docstring as before → after.

## Comments

Handle only `//` and `/* */`, not docstrings. Paths limit the work to those files.

1. Read the "Comments" rules in `.agents/REVIEW.md`.
2. Run `scripts/list-comments.ts [path...]`. It prints every comment with its file, its line and the line of code below.
3. Check each comment against the rules. Read the code before changing what a comment claims. When they disagree, find
   out which is right, and report a bug in the code instead of documenting it.
4. Fix the violations. Leave the other comments unchanged, and change nothing but comments.
5. Run `cargo fmt`, then `cargo clippy --locked --all-targets -- -D warnings`, and fix what they report.
6. Report each changed comment as before → after, and the claims that you could not confirm.
