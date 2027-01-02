---
name: mutants-fix
description: Run cargo-mutants on qlover and add tests for the mutants that no test catches, then commit them. Use when the user asks to run or fix mutants, or to look for untested code. Without an argument, it looks at what changed on main since the last run. `all` looks at all code, and a commit at what changed since it.
argument-hint: "[all | commit]"
---

# Fix missed mutants

Argument: `$ARGUMENTS`

1. Work in the current checkout, up to date with `main`.
2. Run `just mutants-main $ARGUMENTS` in the background, so that you are told when it ends. Do not start it while
   another one runs.
   - It checks the commit of `main` in the worktree `.claude/worktrees/mutants` of the main checkout, which stays for
     later runs. Never edit files there or remove it.
   - `refs/mutants/last` is the commit that the last run checked. Later runs do not show its missed mutants again, so
     handle all of them.
   - A run with `all` can take long. Suggest one once in a while, as other runs do not notice when changes to tests
     leave old code untested.
3. Tell the user how many mutants there are, and print the progress while the run goes on, such as
   `70/247 checked, 2 missed`.
   - Watch it with one `Monitor` that reads only the `.txt` files of `mutants.out` in the worktree of the run, every 30
     seconds. It should report new lines of `missed.txt` and `timeout.txt` at once, and the counts at each quarter of
     the mutants.
   - Never add load for it: no builds, no tests and no other `cargo mutants`.
   - Write tests in your own checkout for the entries of `missed.txt` in the meantime.
4. Add tests by the rules below.
5. When it ends, run `just mutants-fresh -j 2 --re <regex>` in your own checkout for the mutants that you handled and
   for those in `timeout.txt` that look like false alarms of a busy computer. Fix what is still missed. `--re` adds every
   mutant that deletes a field, whatever the regex is, so name the files too with `-f <path>`. Quote each regex twice,
   as in `--re "'a|b'"`, or `just` splits it and all mutants run. Check that `Found ... mutants` is the number that you
   expect.
6. Run `just test` and `just check`, then commit the tests on `main` as `test: ...`.
7. Report how many were missed and are caught now, and list the rest with the reason for each.

## Tests

- Check behavior that a user or a caller can see. Avoid restating the code's logic or constants, unless
  they are a fixed contract.
- Prefer property tests with `#[proptest]`. Use examples for what must match Plover.
- Put tests in the `test.rs` of the module, never inline.
- Never type into the desktop or open devices outside of the ignored `e2e` tests.
- Never write to the real configuration directory or to the repository.
- Do not depend on timing where the order of events can tell the same.
- A mutant can reveal a bug. Fix the bug in its own commit.

## What to leave

- Mutants that change nothing visible, or only speed, are not worth a test. Neither is a change to the code just to
  make them testable.
- Mutants in `timeout.txt` are noticed, as they hang the tests.
- `.cargo/mutants.toml` excludes the code that starts the frontends, which no test runs, and the code that only the
  `e2e` tests run. `mutants_excludes` in the `Justfile` adds the code that only other systems than this one compile, so
  run cargo-mutants through `just`.
