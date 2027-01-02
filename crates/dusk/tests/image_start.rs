//! The entry point of the image, with stand-ins for PostgreSQL and the identity provider.

mod common;

use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use common::Server;
use serde_json::json;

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

/// The keys that the identity provider gets at its first start.
#[test]
fn a_key_that_stays_has_only_the_rights_of_its_daily_work() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let _image = start_image(folder);
    process_of(folder, "rauthy");

    let keys = folder.join("data/identity/bootstrap/api_keys.json");
    let keys: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(keys).unwrap()).unwrap();
    let tomorrow = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 86400;
    let (passing, staying): (Vec<_>, Vec<_>) =
        keys.iter().partition(|key| key.get("exp").is_some());
    assert!(!passing.is_empty(), "no key for the first start");
    for key in passing {
        let expires = key["exp"].as_u64().unwrap();
        assert!(expires <= tomorrow, "{} lives too long", key["name"]);
    }
    let staying: BTreeMap<_, _> = staying
        .iter()
        .map(|key| (key["name"].as_str().unwrap(), key["access"].clone()))
        .collect();
    let wanted = BTreeMap::from([
        (
            "dusk",
            json!([
                { "group": "Users", "access_rights": ["read", "create", "update", "delete"] },
                { "group": "Sessions", "access_rights": ["read", "delete"] },
            ]),
        ),
        (
            "dusk-mfa",
            json!([{ "group": "Clients", "access_rights": ["read", "update"] }]),
        ),
        (
            "dusk-password-policy",
            json!([{ "group": "Secrets", "access_rights": ["update"] }]),
        ),
        (
            "dusk-recovery",
            json!([
                { "group": "Users", "access_rights": ["read", "delete"] },
                { "group": "Sessions", "access_rights": ["delete"] },
            ]),
        ),
    ]);
    assert_eq!(staying, wanted);
}

/// An identity provider that is healthy and refuses every key.
fn provider_that_refuses_keys() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || refuse_keys(stream));
        }
    });
    address
}

fn refuse_keys(stream: TcpStream) -> io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    io::copy(&mut reader.by_ref().take(length), &mut io::sink())?;
    let status = if first.starts_with("GET /auth/v1/health ") {
        "200 OK"
    } else {
        "403 Forbidden"
    };
    let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
    reader.get_mut().write_all(answer.as_bytes())
}

/// The body of `/ready`.
fn readiness(server: SocketAddr) -> String {
    let mut stream = TcpStream::connect(server).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream
        .write_all(b"GET /ready HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.split_once("\r\n\r\n").unwrap().1.to_string()
}

/// An installation made by an earlier version: its first start is done, and none of its keys can
/// do what a later version does at a first start.
#[test]
fn an_earlier_installation_is_ready_when_its_keys_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let identity = data.path().join("identity");
    fs::create_dir_all(identity.join("keys")).unwrap();
    for name in [
        "dusk",
        "dusk-client",
        "dusk-password-policy",
        "dusk-recovery",
    ] {
        fs::write(identity.join("keys").join(name), format!("{name}$value\n")).unwrap();
    }
    let provider = provider_that_refuses_keys();
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command
            .env("DUSK_DATA_DIR", data.path())
            .env("DUSK_PUBLIC_URL", "https://dusk.example.org")
            .args(["--listen", &listen.to_string()])
            .args(["--identity-provider", &provider.to_string()])
            .args(["--database", "postgres://nobody@127.0.0.1:9/none"])
            .arg("--bundled-identity")
            .arg(&identity);
        command
    });

    // There is no database here. The identity provider is not named, and stays that way.
    let only_the_database = "not ready: database\n";
    until("the identity provider to be ready", || {
        (readiness(listen) == only_the_database).then_some(())
    });
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(2) {
        assert_eq!(readiness(listen), only_the_database);
        thread::sleep(Duration::from_millis(100));
    }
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
