//! Builds the web client for the browser, for the server to embed. The database migrations are
//! embedded too.

use std::{
    env, fs,
    io::ErrorKind,
    path::PathBuf,
    process::{exit, Command, ExitStatus},
};

fn main() {
    if let Err(error) = build_client() {
        eprintln!("the web client was not built: {error}");
        exit(1);
    }
}

fn build_client() -> Result<(), String> {
    // A new migration file is only embedded when the crate is compiled again.
    for path in [
        "migrations",
        "../client",
        "../../Cargo.toml",
        "../../Cargo.lock",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
    let out = PathBuf::from(variable("OUT_DIR")?);
    // Its own target folder: the outer build holds the lock on the usual one.
    let target = out.join("client-target");
    let web = out.join("web");

    let mut cargo = Command::new(variable("CARGO")?);
    cargo
        .args(["build", "--locked", "--release"])
        .args(["--package", "dusk-client"])
        .args(["--target", "wasm32-unknown-unknown"])
        .arg("--target-dir")
        .arg(&target)
        // Flags and wrappers meant for the server's build, such as clippy's or coverage's.
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER");
    // The client has these features too: a build with one of the server's has the client's.
    let features = [
        ("CARGO_FEATURE_GALLERY", "gallery"),
        ("CARGO_FEATURE_TEST_ACTION", "test-action"),
    ];
    for (variable, feature) in features {
        if env::var_os(variable).is_some() {
            cargo.args(["--features", feature]);
        }
    }
    let cargo = cargo.status();
    succeeded("cargo build of dusk-client", cargo)?;

    let bindgen = |program: PathBuf| {
        Command::new(program)
            .args(["--target", "web", "--no-typescript"])
            .args(["--out-name", "client"])
            .arg("--out-dir")
            .arg(&web)
            .arg(target.join("wasm32-unknown-unknown/release/dusk-client.wasm"))
            .status()
    };
    let mut status = bindgen("wasm-bindgen".into());
    if matches!(&status, Err(error) if error.kind() == ErrorKind::NotFound) {
        let installed = PathBuf::from(variable("CARGO_HOME")?).join("bin/wasm-bindgen");
        status = bindgen(installed);
    }
    succeeded("wasm-bindgen (see docs/build.md)", status)?;

    // The glue only defines the start function. The call is added here, because the
    // content security policy allows no inline script.
    let glue = web.join("client.js");
    let mut script = fs::read_to_string(&glue).map_err(|error| format!("client.js: {error}"))?;
    script.push_str("\n__wbg_init();\n");
    fs::write(&glue, script).map_err(|error| format!("client.js: {error}"))
}

fn variable(name: &str) -> Result<String, String> {
    env::var(name).map_err(|error| format!("{name}: {error}"))
}

fn succeeded(what: &str, status: std::io::Result<ExitStatus>) -> Result<(), String> {
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{what} failed: {status}")),
        Err(error) => Err(format!("{what} did not start: {error}")),
    }
}
