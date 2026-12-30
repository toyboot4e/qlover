#!/usr/bin/env -S bash -euEo pipefail
# Prints every documented item of the crates `qlover` and `qlover-core` with its full docstring, read from rustdoc's JSON output.

cd "$(dirname "$0")/.."
for crate in qlover qlover-core; do
    cargo rustdoc -p "$crate" --lib --quiet -- -Z unstable-options --output-format json --document-private-items
done

jq --raw-output '
  .index as $index
  # Maps the IDs of fields, variants and inherent methods to the name of their type.
  | ([$index[] | select(.crate_id == 0) as $parent
      | ((($parent.inner.struct.kind | objects | .plain.fields?) // []),
         ($parent.inner.enum.variants? // []),
         (if $parent.inner.impl.trait? == null then $parent.inner.impl.items? // [] else [] end))
      | .[] | {key: tostring, value: ($parent.name // $parent.inner.impl.for.resolved_path.path)}]
     | from_entries) as $parents
  | [$index | to_entries[] | .value as $item
      | select($item.crate_id == 0 and $item.docs != null and $item.span != null)
      | {
          file: $item.span.filename,
          line: $item.span.begin[0],
          kind: ($item.inner | keys[0]),
          path: (if $item.inner.impl then
                   "\($item.inner.impl.trait.path) for \($item.inner.impl.for.resolved_path.path)"
                 else
                   [$parents[.key], $item.name] | map(select(. != null)) | join("::")
                 end),
          docs: $item.docs,
        }]
  | sort_by(.file, .line)[]
  | "\(.file):\(.line) \(.kind) \(.path)\n\(.docs | split("\n") | map("    " + .) | join("\n"))\n"
' target/doc/qlover.json target/doc/qlover_core.json
