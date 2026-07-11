# SQLite Viewer for Lapce

A Lapce plugin that brings SQLite-aware editing to SQL files.

## Features

- **Completions** for common SQLite keywords and functions.
- **Hover hints** for popular SQLite functions.
- **Execute on save**: run the current SQL file against a configured SQLite database and see the results in Lapce's log.

## Requirements

- [Lapce](https://lapce.dev) with WASI plugin support.
- The `sqlite3` command-line tool available on your PATH (or configure a custom path in settings).

## Configuration

Add the following to your Lapce settings:

```toml
[sqlite]
sqlite3Path = "sqlite3"      # path to the sqlite3 executable
databasePath = ""            # path to the SQLite database used for execute-on-save
executeOnSave = false        # set to true to run SQL files on save
```

## Limitations

Lapce's current WASI plugin system does not expose APIs for custom UI panels, sidebar tree views, or webviews. Because of this, the plugin cannot provide a visual table browser/editor. It focuses on language support and SQL execution instead.

## Development

```bash
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1
cp target/wasm32-wasip1/release/lapce_sqlite_viewer.wasm bin/lapce-sqlite-viewer.wasm
```

The build uses a local patch of `psp-types` to pin a compatible `lsp-types` version; see `Cargo.toml` for details.

## Publish

```bash
cargo install volts
volts publish
```

You will need an API token from https://plugins.lapce.dev.
