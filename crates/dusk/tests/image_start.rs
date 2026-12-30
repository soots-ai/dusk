//! The entry point of the image, with stand-ins for PostgreSQL and the identity provider.

use std::{
    fs,
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(20);

/// Stops the image, and with it all its parts, also when the test fails.
struct Image(Child);

impl Drop for Image {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            signal("TERM", &self.0.id().to_string());
            let _ = self.0.wait();
        }
    }
}

/// Bash has `kill` built in.
fn signal(name: &str, process: &str) -> bool {
    Command::new("bash")
        .args(["-c", "kill -s \"$0\" \"$1\"", name, process])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(start.elapsed() < WAIT, "waited too long for {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn program(folder: &Path, name: &str, script: &str) {
    let path = folder.join(name);
    fs::write(&path, format!("#!/usr/bin/env bash\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A part that only runs. It writes its process ID to `<name>.pid`.
fn runs(folder: &Path, name: &str) -> String {
    let file = folder.join(name).display().to_string();
    format!("echo $$ > '{file}.new'; mv '{file}.new' '{file}.pid'; exec sleep 600")
}

fn process_of(folder: &Path, name: &str) -> String {
    until(name, || {
        fs::read_to_string(folder.join(format!("{name}.pid"))).ok()
    })
    .trim()
    .to_string()
}

fn image_ends_when_a_part_ends(ending: &str, other: &str) {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    program(folder, "initdb", "mkdir -p \"$2\"");
    program(folder, "postgres", &runs(folder, "postgres"));
    let secrets = "generate-secrets) printf \"secret_raft = 'a'\\nsecret_api = 'abcdefgh'\\n\" ;;";
    let key = "generate-enc-key) echo \"$3/AAAA\" ;;";
    let serve = runs(folder, "rauthy");
    program(
        folder,
        "rauthy",
        &format!("case \"$1\" in\n{secrets}\n{key}\nserve) {serve} ;;\nesac"),
    );

    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let path = std::env::var("PATH").unwrap();
    let mut image = Image(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .env("PATH", format!("{}:{path}", folder.display()))
            .env("DUSK_PUBLIC_URL", "https://dusk.example.org")
            .env("DUSK_PORT", port.to_string())
            .env("DUSK_DATA_DIR", folder.join("data"))
            .env("DUSK_DATABASE", "bundled")
            .env("DUSK_DEFAULT_LANGUAGE", "en")
            .env_remove("DUSK_LOG_LEVEL")
            .spawn()
            .unwrap(),
    );
    let (ending, other) = (process_of(folder, ending), process_of(folder, other));
    // All three run for longer than the start script takes to look at them again.
    thread::sleep(Duration::from_secs(3));
    assert!(image.0.try_wait().unwrap().is_none(), "ended by itself");

    assert!(signal("KILL", &ending));
    let status = until("the image to end", || image.0.try_wait().unwrap());
    assert_eq!(status.code(), Some(1));
    assert!(!signal("0", &other), "the other part still runs");
}

#[test]
fn image_ends_when_the_identity_provider_ends() {
    image_ends_when_a_part_ends("rauthy", "postgres");
}

#[test]
fn image_ends_when_the_database_ends() {
    image_ends_when_a_part_ends("postgres", "rauthy");
}
