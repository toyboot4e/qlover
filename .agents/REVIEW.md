# qlover — review rules

## Docstrings

The lints in `Cargo.toml` already require a docstring on every item, a short first paragraph, terminal punctuation,
backticks around code names, `# Errors` and `# Panics` sections on public functions, and links that resolve. Review
what they cannot check:

- The first line says what the item is or does. It never restates the name ("The `Stroke` type.").
- References go in the first line ("Translates strokes with [`crate::model::dictionary::Dictionary`]."), not in a
  trailing "See …" line.
- Details follow after a blank line. Drop details that add nothing, such as "It holds no state.".
- Call things what they are. A parameter cannot be linked, so name its type instead ("Looks up a [`Stroke`] in the
  dictionary.", not "Looks up `stroke`.").
- Link items as [`Name`]. Fields need a path, as in [`x`](Self::x), because bare field names do not resolve.
- Describe input handling so it cannot be read as mutation: "a missing flag is read as `true`", not "a missing key
  is `true`".
- Mention Plover only where qlover must match its behavior.
- Check every claim of Plover compatibility against the Plover sources in `../plover/`.
- Escape literal brackets as `\[`…`\]`, because rustdoc reads `[x]` as a link.

`scripts/list-docs.ts` prints every docstring of `qlover` and `qlover-core` with its item path, so a review does not need to read the sources.

## Comments

These rules are for the comments that are not docstrings, `//` and `/* */`:

- Say only what the code cannot: a reason, a constraint from outside, or a trap. Delete the others.
- Start with the reason, as a full sentence: "`rustfmt` does not read the edition from `Cargo.toml`.", not "The edition
  of `Cargo.toml`, which `rustfmt` does not read.".
- Put a comment next to the line it explains, not at the top of the function.
- Use plain words and short sentences, without labels, slogans or em dashes, and backticks around code.
- Say what is true now: no history, no plans, and nothing about the edit that added the comment.
- If a better name or a small function would replace a comment, suggest that in the report and leave the code.

`scripts/list-comments.ts` prints every one with the line of code below it.

## Configuration files

The rules for comments hold for the configuration files too, such as `Cargo.toml`, `Justfile` and the workflows, with
these additions:

- The comment above a recipe of a `Justfile` is its docstring, which `just --list` prints. Keep one on every public
  recipe. Its first word is a verb, as in "Builds the docs.", and only the last line of it is printed.
- Most settings need no comment. Keep one only for a surprising reason, or for a breakage that is hard to trace back to
  the setting. Never restate its name or value.
- Name the tool or platform that a workaround is for, so that a reader can tell when to remove it.
- Leave comments that tools read, such as `#:schema`, and commented text inside strings and test data.

`scripts/list-config-comments.ts` prints every one with the line below it.
