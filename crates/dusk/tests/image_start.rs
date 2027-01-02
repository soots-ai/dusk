//! The entry point of the image, with stand-ins for PostgreSQL and the identity provider.

mod common;

use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    net::TcpStream,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use common::Server;

const WAIT: Duration = Duration::from_secs(20);

/// Stops the image, and with it all its parts, also when the test fails.
fn stop(image: &mut Child) {
    if matches!(image.try_wait(), Ok(None)) {
        signal("TERM", &image.id().to_string());
        let _ = image.wait();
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

/// Bash writes the file: one that this process has open for writing can be held open by another
/// test's fork, and running it then fails with "Text file busy".
fn program(folder: &Path, name: &str, script: &str) {
    let path = folder.join(name);
    let written = Command::new("bash")
        .args(["-c", "printf %s \"$1\" > \"$0\""])
        .arg(&path)
        .arg(format!("#!/usr/bin/env bash\n{script}\n"))
        .status()
        .unwrap();
    assert!(written.success(), "could not write {}", path.display());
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

/// Starts the image, with parts that only run.
fn start_image(folder: &Path) -> Server {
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

    let path = std::env::var("PATH").unwrap();
    let (_, image) = common::start("0.0.0.0", WAIT, Some(stop), |address| {
        // A start on a taken port left these behind.
        for name in ["postgres.pid", "rauthy.pid"] {
            let _ = fs::remove_file(folder.join(name));
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command
            .env("PATH", format!("{}:{path}", folder.display()))
            .env("DUSK_PUBLIC_URL", "https://dusk.example.org")
            .env("DUSK_PORT", address.port().to_string())
            .env("DUSK_DATA_DIR", folder.join("data"))
            .env("DUSK_DATABASE", "bundled")
            .env("DUSK_DEFAULT_LANGUAGE", "en")
            .env_remove("DUSK_LOG_LEVEL");
        command
    });
    image
}

fn image_ends_when_a_part_ends(ending: &str, other: &str) {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let mut image = start_image(folder);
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

#[test]
fn the_bundled_database_is_created_and_started() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let _image = start_image(folder);
    let database = process_of(folder, "postgres");
    process_of(folder, "rauthy");
    assert!(signal("0", &database), "the database does not run");
    assert!(folder.join("data/postgres").is_dir());
    assert!(folder.join("data/identity").is_dir());
}

#[test]
fn the_recovery_key_has_three_rights_and_one_reader() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let _image = start_image(folder);
    process_of(folder, "rauthy");

    let identity = folder.join("data/identity");
    let file = identity.join("keys/dusk-recovery");
    for path in [&folder.join("data"), &identity.join("keys"), &file] {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "others can use {}", path.display());
    }
    let key = fs::read_to_string(file).unwrap();
    let value = key.trim_end().strip_prefix("dusk-recovery$").unwrap();
    assert!(!value.is_empty());

    // What the identity provider gets at its first start.
    let keys = fs::read_to_string(identity.join("bootstrap/api_keys.json")).unwrap();
    let keys: Vec<serde_json::Value> = serde_json::from_str(&keys).unwrap();
    let named = keys.iter().filter(|key| key["name"] == "dusk-recovery");
    let wanted = serde_json::json!({
        "name": "dusk-recovery",
        "secret": { "Plain": value },
        "access": [
            { "group": "Users", "access_rights": ["read", "delete"] },
            { "group": "Sessions", "access_rights": ["delete"] },
        ],
    });
    assert_eq!(named.collect::<Vec<_>>(), [&wanted]);
}

/// Sends one mail to the mail drop of the image, and says whether it was accepted.
fn mail_is_accepted() -> io::Result<bool> {
    let stream = TcpStream::connect("127.0.0.1:8025")?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut stream = BufReader::new(stream);
    let mut reply = String::new();
    stream.read_line(&mut reply)?;
    for (line, expected) in [
        ("HELO localhost", "250"),
        ("MAIL FROM:<dusk@example.org>", "250"),
        ("RCPT TO:<first@example.org>", "250"),
        ("DATA", "354"),
        ("Subject: hello\r\n\r\nmarker4711\r\n.", "250"),
        ("QUIT", "221"),
    ] {
        stream
            .get_mut()
            .write_all(format!("{line}\r\n").as_bytes())?;
        reply.clear();
        stream.read_line(&mut reply)?;
        if !reply.starts_with(expected) {
            return Ok(false);
        }
    }
    Ok(true)
}

#[test]
fn image_takes_the_mail_of_the_identity_provider() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let _image = start_image(folder);
    process_of(folder, "rauthy");
    // The port is fixed, so another test's image can answer first and end halfway: try again.
    until("a mail to be accepted", || {
        mail_is_accepted().ok().filter(|accepted| *accepted)
    });
}
