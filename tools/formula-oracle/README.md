# Formula oracle

Checks our formula evaluator (`src-tauri/src/formula/eval`) against the original SDX formula DLL.

```
cases.tsv ──(Windows, runner.exe + original DLL)──> results.tsv ──(cargo test)──> compare with our evaluator
```

`results.tsv` is committed, so the comparison runs anywhere with `cargo test`. Windows is only needed to
refresh it. The DLL is proprietary and is never committed.

## Refresh the results

1. Generate the cases (every distinct formula and condition in `opensdx.sqlite`, three buffers each, plus the
   hand-written constructs from `production.rs`):

   ```
   cd src-tauri
   cargo +stable test write_oracle_cases -- --ignored
   ```

2. Build the runner. The DLL is 32-bit, so the runner must be too:

   ```
   cd tools/formula-oracle
   i686-w64-mingw32-gcc -O2 -Wall -o runner.exe runner.c
   ```

3. Copy `runner.exe`, `cases.tsv` and the original `WDIGT3UTIL.dll` (from an SDX install) to the Windows
   machine and run:

   ```
   runner.exe WDIGT3UTIL.dll cases.tsv results.tsv
   ```

   It prints a summary at the end (cases run, DLL crashes).

4. Copy `results.tsv` back into this folder and run the comparison:

   ```
   cd src-tauri
   cargo +stable test replay_dll_results -- --nocapture
   ```

The same `cargo test` run also checks `production_expectations_match_dll`: every hand-written case in
`production.rs` must get its expected value from the DLL, unless the DLL rejects the input (a documented extension).

## Reading the comparison

Each case lands in one class:

| Class | Meaning | Fails the test |
|---|---|---|
| `Same` | Same value, same true/false, or both reject | no |
| `OursMorePermissive` | The DLL rejects, we accept. Expected for the deliberate extensions listed in `AGENTS.md` | no |
| `OursRejects` | The DLL accepts, we reject | yes |
| `Differ` | Both accept, different value | yes |
| `NotComparable` | The DLL crashed on the input | no |
| `Garbage` | A malformed source row whose DLL answer means nothing (`GARBAGE_*` in `db_corpus.rs`) | no |

`--nocapture` prints counts and up to 15 examples per class, with the DLL's own error text. Set
`ORACLE_DUMP=<file>` to also write every non-matching case to a TSV for grouping and analysis.

## How the runner calls the DLL

- It mirrors SDX: a value case is `fnparse("f(<formula>)", buffer, decimals)`. A condition case is prefixed with
  `i(` or `f(`, split at the first `?`, and passed to `fncheck` as `"<prefix><left>)"` and the text after `?`.
- The DLL is loaded fresh for every case. It keeps state in globals (for example, a `fncheck` that sees `-`
  leaves a sign flag set that changes later reads), so cases must not influence each other.
- Strings are NUL-terminated. SDX passes .NET `byte[]` arrays of exactly the string's length, so the real
  application relies on whatever zero byte happens to follow.
- Buffers are longer than any offset a case uses, so the comparison does not depend on out-of-bounds behavior.
- A case that crashes the DLL (some long formulas overflow its fixed 512-byte buffers) is recorded as `CRASH`
  and the run continues in a new process.
- `decimals` is the database row's value. Conditions use `f` when the text contains `.`, otherwise `i`.

## Files

| File | |
|---|---|
| `runner.c` | Windows runner |
| `cases.tsv` | Generated input, gitignored |
| `results.tsv` | Recorded DLL output, committed |
| `src-tauri/src/formula/eval/suites/oracle.rs` | Case generator and comparison |
