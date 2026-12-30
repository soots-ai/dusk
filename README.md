# Dusk

A self hosted platform: a Rust server and a Rust web client.

```sh
cargo test --workspace --locked
```

Dependencies are declared in the workspace `Cargo.toml` and locked in `Cargo.lock`. For an offline
build, `cargo vendor` fills `vendor/`, which is not committed.
