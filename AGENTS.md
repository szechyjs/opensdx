# OpenSDX

Open-source diagnostic tool for Ferrari and Maserati ECUs, using commodity adapters
instead of the proprietary Waycon SDX VCI. Tauri v2 desktop app: Rust backend
(`src-tauri/`), React + TypeScript frontend (`src/`). Licensed AGPL-3.0-or-later.

## Commands

Tool versions (Rust, Node, tauri-cli) are pinned in `mise.toml`; run `mise install` once.

```
npm install
cargo tauri dev                     # run app (starts Vite on :5173)
mise run ci                         # lint + test + clippy + app build, same as CI
mise run test                       # or: lint, clippy, build individually
cargo tauri build                   # release bundle
```

## Layout

```
data/                 # Source of truth for diagnostic data (YAML)
  ecus/               # one YAML per ECU (connection params, parameters, faults, procedures)
  vehicles/           # one YAML per vehicle
  shared/             # protocols, NAK responses, module functions, step request types
  schema/             # JSON Schema for the YAML
src/                  # React frontend
  api/index.ts        # Tauri command wrappers (all invoke() calls live here)
  pages/              # VehicleList, EcuList, EcuDetail
  types/index.ts      # shared TS types mirroring Rust structs
  lib/favorites.ts
src-tauri/
  build.rs, build/            # compiles data/ YAML -> opensdx.sqlite at build time
  migrations/001_initial.sql  # SQLite schema
  opensdx.sqlite              # compiled DB; generated, gitignored, bundled as a Tauri resource
  src/
    lib.rs            # app setup + command registration
    db.rs             # opens bundled opensdx.sqlite read-only via SeaORM
    entities/         # SeaORM entities for the tables the app reads
    commands/         # Tauri commands: vehicles, ecus, diagnostics, hardware, reads, procedures
    connection.rs     # per-ECU connection lifecycle, keyed by ecu_id, held in Tauri state
    transport.rs      # KwpTransport trait: KWP2000 over K-Line or CAN/ISO-TP
    kline.rs          # K-Line transport (serial/FTDI, KWP2000 ISO 14230 framing, 5-baud/fast init)
    slcan.rs          # SLCAN (CANable) CAN driver
    isotp.rs          # ISO-TP framing
    kwp.rs            # KWP2000 service layer
    formula/
      mod.rs          # DB-aware glue: turns Parameter/Info rows + ECU bytes into values
      eval/           # pure formula-language evaluator (eval_value / eval_check)
        FORMAT.md     # formula syntax reference
        suites/       # integration tests, production constructs with expected values,
                      # db_corpus (every formula/condition in opensdx.sqlite must evaluate),
                      # and oracle (comparison with the original DLL's recorded results)
tools/formula-oracle/ # Windows runner + recorded DLL results; see its README
```

## Data flow

`data/*.yaml` → `src-tauri/build.rs` (code in `src-tauri/build/`) → `src-tauri/opensdx.sqlite`
→ read-only SeaORM queries in `commands/` → frontend via `src/api/index.ts`.

- Edit YAML; the next build regenerates the DB. `models.rs` in `src-tauri/build/` defines the
  YAML structs.
- Never hand-edit the sqlite file. Schema changes must update `migrations/001_initial.sql`,
  the YAML schema, and the SeaORM entities together.
- `tests/data_schemas.rs` validates every ECU and vehicle YAML against `data/schema/*.json`; keep the
  schemas in step with `build/models.rs` (the serde structs ignore unknown keys, the schemas do not).
  Each YAML file starts with a `# yaml-language-server: $schema=...` line so editors validate too.
- `build.rs` rewrites `src-tauri/opensdx.sqlite` only if its bytes changed. Tauri tracks it
  as a resource, so an unconditional write makes every build rerun the script. Keep the
  inserts in one transaction (otherwise ~15x slower).
- Data rebuilds take ~11s. A commented-out `[profile.dev.build-override]` in `Cargo.toml`
  cuts that to ~5s at the cost of ~30s on a clean build.

## Domain facts

- Protocol support today: KWP2000 only (K-Line, CAN-B, CAN-C). UDS is not implemented.
- `ecus.bus`: `k_line_iso1`, `k_line_iso2`, `can_b` (50 kbps), `can_c` (500 kbps).
- Adapters in use: FTDI serial K-Line cable and CANable (SLCAN). J2534 is the long-term
  goal but is not wired up here yet.
- Electronic-code / security-access seed/key is a genuine on-wire mechanism; PROXI-style
  password gates in the original SDX app are software protection and not needed.
- Formula semantics (`ID_TYPE`-driven output: lookup / float / ascii / int / hex / binary /
  string-table) come from SDX's formula language; syntax is `b0`, `b0*256+b1`,
  `& $0F`, `>> 4`. See `src-tauri/src/formula/eval/FORMAT.md`.
- The evaluator reproduces the original formula DLL (VC++ 2010 C runtime): 32-bit integer wraparound,
  6-decimal float intermediates, `printf` rounding. `tools/formula-oracle` records the DLL's answers for
  every formula and condition in the data; `replay_dll_results` must show no differences. See
  `eval/FORMAT.md` ("Numeric Behavior").
- It also accepts more than the DLL did, because the data relies on it: bitwise ops and `$hex` inside
  float (`f(...)`) formulas, `&&` / `&` between conditions, a buffer expression on the right of `?op`, and
  plain `?>` / `?<`. A lookup condition that fails to evaluate is skipped (not matched), as SDX does;
  `db_corpus.rs` keeps the short list of malformed source rows that are expected to fail.
- macOS limitation: FTDI BREAK-driven fast init and true 5-baud init are unreliable via the
  Apple USB-serial driver. Don't assume K-Line init works on macOS without hardware proof.
- Everything hardware-facing is derived from the SDX database; only verify-on-hardware
  results should be treated as confirmed.

## Conventions

- Keep it simple: no new libraries or build tooling without a clear need.
- Security is non-negotiable: validate all frontend→backend inputs in Tauri commands, and
  never write to the ECU without explicit user action.
- Lint and test after changes (`mise run ci`). CI treats Rust warnings as errors.
- Commit messages follow conventional commits. Only commit when asked; stage specific
  files, never `git add -A`.
- Use a temp directory inside the project for test artifacts, not system `/tmp`.
- Only add comments where code isn't self-documenting.
