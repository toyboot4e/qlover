# Schemas

[JSON Schemas](https://json-schema.org) of the TOML files that Qlover reads. An editor with a TOML language server, such as Tombi or Taplo, completes and checks a file by them.

| Schema                       | File                                                                  |
|------------------------------|-----------------------------------------------------------------------|
| [`config.json`](config.json) | `config.toml`, the [configuration](../docs/config.md)                 |
| [`plugin.json`](plugin.json) | `plugin.toml` of a [plugin](../docs/plugins.md)                       |
| [`system.json`](system.json) | `system.toml` of a [steno system](../docs/systems.md)                 |
| [`board.json`](board.json)   | A drawn keyboard, such as [those built in](../qlover/src/model/board) |

Name the schema in the first line of a file:

```toml
#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/config.json
```

Do not edit the schemas by hand. They are generated from the types and docstrings of the `qlover` and `qlover-core` crates, and `hk check` (via `schemas_are_current`) fails if they are out of date:

```sh
just schema
```
