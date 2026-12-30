# Build the server and the web client

One command builds both, from the root of the repository:

```sh
cargo build --release --locked --offline --package dusk
```

The server is `target/release/dusk`. The web client is compiled to WebAssembly during the build and
is part of the server, so there is nothing else to deploy.

## Needed

- The Rust target of the client: `rustup target add wasm32-unknown-unknown`
- `wasm-bindgen`, in the version that `Cargo.lock` names:
  `cargo install --locked wasm-bindgen-cli --version 0.2.131`
- The locked dependencies on the machine: `cargo fetch --locked`, or a vendor folder

These steps may download; the build itself needs no network.
