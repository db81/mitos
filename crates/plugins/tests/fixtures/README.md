# Plugin test components

The editor tests install `text-tools.wasm` through the archive installer.
Its source is `text-tools.rs`. To rebuild it, use the source as `src/lib.rs`
in a standalone Rust `cdylib` with `wit-bindgen`. Copy the editor's
`crates/plugins/wit/plugin.wit` into its `wit/` directory and append this
world to the copy.

```wit
world fixture {
    export command-catalog;
    export commands;
    export buffer-commands;
    export tool-results;
}
```

Build for `wasm32-unknown-unknown` in release mode. From the Mitos checkout,
run `cargo xtask plugin-pack <core.wasm> crates/plugins/tests/fixtures/text-tools.wasm`.

The motion integration test installs `flash.wasm`. Build the standalone Flash
example for `wasm32-unknown-unknown` and package its core module with the same
command, using `crates/plugins/tests/fixtures/flash.wasm` as the output.
