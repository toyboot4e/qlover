# Survey of steno systems and extension options

What Qlover would need to run the systems that Plover runs through plugins, and the options for the logic that
data cannot express. It informs [systems.md](systems.md). Surveyed in December 2026.

## Systems

| System                               | What its Plover plugin contains                                                                                                                                                 | Expressible as rules?                                                                                                                         |
|--------------------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-----------------------------------------------------------------------------------------------------------------------------------------------|
| English Stenotype                    | Keys, JSON dictionaries, regex orthography rules                                                                                                                                | Yes, already done                                                                                                                             |
| Lapwing ([plover-lapwing-aio] 1.5.0) | English Stenotype keys, JSON dictionaries, Python dictionaries (Jeff's phrasing, Emily's symbols and modifiers, Abby's left-hand modifiers), `.modal` dictionaries              | Yes, already done. The Python dictionaries take one stroke, or two for Abby's, so they are tabulated. `.modal` dictionaries need a mode rule. |
| StenoBee ([plover-stenobee] 0.8.24)  | Own 25 keys, JSON dictionaries, a single-stroke Python numbers dictionary, a `pluralize` meta built on Python's `inflect` library                                               | Mostly. `pluralize` needs code.                                                                                                               |
| Pinchord ([plover-pinchord] 31.4)    | Own 24 keys, JSON dictionaries, a single-stroke Python dictionary that spells initials, vowels and finals from per-bank tables, an extension that wraps lookups with affix keys | Yes, already done for Beta 31, with a bank rule and an affix rule                                                                             |
| Mejiro ([Plover_Mejiro])             | Japanese: verb conjugation, grammar, its own formatting and IME handling, a Rust engine of its own                                                                              | No. It needs code, and its Rust engine fits the library route.                                                                                |

### Converting programs into rules

A single-stroke Python dictionary is a function of one stroke, so a converter can run it over every stroke of the
keys it reads and write a table. The table runs anywhere, but it loses the structure of the program: Jeff's
phrasing becomes a long list instead of readable logic. Pinchord's banks would enumerate to too many strokes, so
they need a bank rule instead.

## Extension options

For logic that data cannot express.

|                                      | Rules (TOML)     | Embedded JS/TS                                                 | Embedded Rhai         | External Go               | External Python             | Library (Rust)                  |
|--------------------------------------|------------------|----------------------------------------------------------------|-----------------------|---------------------------|-----------------------------|---------------------------------|
| User installs                        | Nothing          | Nothing                                                        | Nothing               | Go toolchain              | Python                      | Rust toolchain and an own build |
| Compatibility checked before running | Fully            | API version and exports, from parsing the module               | Declared version only | By the compiler           | Weakly                      | By the compiler                 |
| Static checks                        | Full             | Syntax and undefined names; types only with the author's `tsc` | Syntax only           | Full types                | Optional hints              | Full types                      |
| Sandbox                              | Inherent         | Yes                                                            | Yes                   | Only through a wasm build | No                          | No                              |
| Website demo                         | Yes              | Native in the browser                                          | Yes                   | Through a wasm build      | Needs a bundled interpreter | Through a wasm build            |
| Binary size added                    | None             | About 1.1 MB, plus a linter                                    | About 3.9 MB          | None                      | None                        | None                            |
| Expressiveness                       | Fixed rule kinds | Any logic                                                      | Any logic             | Any logic                 | Any logic                   | Any logic                       |
| Plover compatibility                 | No               | No                                                             | No                    | No                        | Runs Python dictionaries    | No                              |

Measured on macOS, in release builds, with a Pinchord-style lookup of three tables:

| Engine                      | Binary size added | Load   | Per call |
|-----------------------------|-------------------|--------|----------|
| Rhai 1.27, default features | 3.9 MB            | 3 ms   | 3 µs     |
| QuickJS through `rquickjs`  | 1.1 MB            | 1.7 ms | 0.8 µs   |

### Notes

- Deno was dropped: its team joined Cloudflare, and the standalone runtime has about a year of fixes left.
- Python in the user's environment moves Plover's interpreter version mismatches to the user's machine.
- Committing built `.wasm` files to system repositories was rejected.
- Embedded JS can declare Qlover's types with `import type` or JSDoc for the author's tools, but Qlover cannot check
  them at load.
- [Pkl] could be the typed source of rules: typed, with constraints and versioned packages imported from https URLs,
  evaluating to plain data. It needs the `pkl` binary at load or a generated output, and it does not run in the
  website demo.

[plover-lapwing-aio]: https://pypi.org/project/plover-lapwing-aio/
[plover-stenobee]: https://pypi.org/project/plover-stenobee/
[plover-pinchord]: https://pypi.org/project/plover-pinchord/
[Plover_Mejiro]: https://github.com/JEEBIS27/Plover_Mejiro
[Pkl]: https://pkl-lang.org/
