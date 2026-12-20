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
- Check every claim of Plover compatibility against the Plover sources in `plover/`.
- Escape literal brackets as `\[`…`\]`, because rustdoc reads `[x]` as a link.

`scripts/list-docs.sh` prints every docstring with its item path, so a review does not need to read the sources.
