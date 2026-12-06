# OpenSDX

[![CI](https://github.com/szechyjs/opensdx/actions/workflows/ci.yml/badge.svg)](https://github.com/szechyjs/opensdx/actions/workflows/ci.yml)

Open-source diagnostic tool for Ferrari and Maserati vehicles. It talks to ECUs over K-Line and CAN using commodity serial and CAN adapters, and uses the SDX diagnostic data as its data source.

Supported today: KWP2000 over K-Line (FTDI serial cable) and over CAN (CANable/SLCAN adapter). J2534 adapter support is work in progress.

## Disclaimer

**Use at your own risk.** OpenSDX sends diagnostic commands, including routines like self-calibration, to real vehicle ECUs. Incorrect use can damage modules, leave a vehicle in an unusable state, or void warranties. The software is provided as-is, without warranty of any kind (see [LICENSE](LICENSE)).

OpenSDX is an independent project. It is not affiliated with, endorsed by, or sponsored by Ferrari, Maserati, Stellantis, or Waycon. All product names and trademarks belong to their respective owners.

## Prerequisites

| Tool | Version | Install |
|---|---|---|
| Rust | 1.100+ | [rustup.rs](https://rustup.rs) (`rustup update stable`) |
| Node.js | 20.19+ or 22.12+ | [nodejs.org](https://nodejs.org) |
| Tauri CLI | 2.x | `cargo install tauri-cli --locked` |

[mise](https://mise.jdx.dev) can install all three at the pinned versions: `mise install`. `mise run ci` then runs the same checks as CI.

On macOS you also need Xcode Command Line Tools:
```
xcode-select --install
```

## Running in development

```
npm install
cargo tauri dev
```

This starts the Vite dev server and the Tauri app together. The app window opens automatically. Changes to `src/` are hot-reloaded; changes to `src-tauri/` trigger a Rust recompile.

## Building a release

```
cargo tauri build
```

The installer is written to `src-tauri/target/release/bundle/`.

## Updating the database

`src-tauri/opensdx.sqlite` is compiled from the YAML files in `data/` by `src-tauri/build.rs`. Edit the YAML and run `cargo tauri dev` (or `cargo build`); the database is rebuilt only when `data/` or the schema migration changes.

## Project structure

```
opensdx/
├── data/
│   ├── ecus/           # 213 ECU definitions (one YAML per ECU)
│   ├── vehicles/       # 26 vehicle definitions
│   ├── shared/         # Reference tables (protocols, NAK responses, etc.)
│   └── schema/         # JSON Schema files for YAML validation
├── src/                # React + TypeScript frontend
│   ├── api/            # Tauri command wrappers
│   ├── pages/          # VehicleList, EcuList, EcuDetail
│   └── types/          # Shared TypeScript types
└── src-tauri/
    ├── build.rs        # Compiles data/ into opensdx.sqlite at build time
    ├── build/          # Build-script code (YAML models, DB compiler)
    ├── migrations/     # SQL schema (001_initial.sql)
    └── src/
        ├── commands/   # Tauri command handlers
        ├── entities/   # SeaORM entities
        ├── formula/    # Formula evaluator for parameter values
        ├── kline.rs    # K-Line transport
        ├── slcan.rs    # CAN transport (SLCAN)
        ├── isotp.rs    # ISO-TP framing
        └── kwp.rs      # KWP2000 service layer
```

`src-tauri/opensdx.sqlite` is generated and gitignored.

## Contributing ECU data

ECU definitions live in `data/ecus/` as human-readable YAML files. Each file corresponds to one ECU and contains its connection parameters, live data parameters, fault codes, and diagnostic procedures. The JSON Schema at `data/schema/ecu.schema.json` documents the format.

To add or correct an ECU definition, edit or create the relevant YAML file and test with `cargo tauri dev`; the database is rebuilt automatically. Run `cargo test --test data_schemas` (from `src-tauri/`) to validate your file against the schema; editors with the YAML language server also validate as you type.

## License

[AGPL-3.0-or-later](LICENSE)
