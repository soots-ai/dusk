//! What the server answers for the page of the web client.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Child, Command},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(10);

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The turn of one test, to hold from its first line: tests that run at the same time can get
/// the same free port, and a program that one is starting holds a copy of another's listener for
/// a moment.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the server on a free port. Only for the test that has its [`turn`].
fn start(command: &mut Command) -> (SocketAddr, Server) {
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = free.local_addr().unwrap();
    drop(free);
    let server = command.args(["--listen", &listen.to_string()]).spawn();
    (listen, Server(server.unwrap()))
}

fn connect(address: SocketAddr) -> TcpStream {
    let start = Instant::now();
    loop {
        match TcpStream::connect(address) {
            Ok(stream) => return stream,
            Err(error) if start.elapsed() > WAIT => panic!("no server on {address}: {error}"),
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// The head and the body of the page, from a server without a configured default language.
fn page() -> (String, String) {
    let _turn = turn();
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", "127.0.0.1:9"])
            .env_remove("DUSK_DEFAULT_LANGUAGE"),
    );
    let mut client = connect(listen);
    client.set_read_timeout(Some(WAIT)).unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (head.to_ascii_lowercase(), body.to_string())
}

#[test]
fn the_page_is_english_without_a_configured_language() {
    let (_, body) = page();
    assert!(body.contains("<html lang=\"en\""), "{body}");
    assert!(body.contains(">Loading Dusk. "), "{body}");
}

#[test]
fn the_page_loads_only_from_its_own_server() {
    let (head, body) = page();
    let policy = head
        .lines()
        .find_map(|line| line.strip_prefix("content-security-policy:"))
        .expect("the page has a content security policy");
    for directive in policy.split(';').map(str::trim) {
        let mut words = directive.split_whitespace();
        let name = words.next().unwrap_or_default();
        for source in words {
            let own = ["'self'", "'none'", "'wasm-unsafe-eval'"].contains(&source);
            assert!(own, "{name} allows {source}");
        }
    }
    assert!(policy.contains("default-src 'self'"), "{policy}");

    let addresses: Vec<&str> = [" src=\"", " href=\""]
        .iter()
        .flat_map(|attribute| body.split(attribute).skip(1))
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert!(!addresses.is_empty(), "{body}");
    for address in addresses {
        let own = address.starts_with('/') && !address.starts_with("//");
        assert!(own, "the page loads {address}");
    }
}

/// The answer to `GET <path>`.
fn get(address: SocketAddr, path: &str) -> String {
    request(address, "GET", path)
}

/// The answer to a request without a body.
fn request(address: SocketAddr, method: &str, path: &str) -> String {
    let mut client = connect(address);
    client.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        client,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn the_page_is_served_and_ready_names_a_database_that_does_not_answer() {
    let _turn = turn();
    // It takes connections and never answers one.
    let database = TcpListener::bind("127.0.0.1:0").unwrap();
    let database = (database.local_addr().unwrap(), database);
    let log = tempfile::NamedTempFile::new().unwrap();
    // One open file for both, so that neither writes over the other.
    let output = log.reopen().unwrap();
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", "127.0.0.1:9"])
            .arg("--database")
            .arg(format!("postgres://someone:kept-out@{}/dusk", database.0))
            .stdout(output.try_clone().unwrap())
            .stderr(output),
    );
    let page = get(listen, "/");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");

    let ready = get(listen, "/ready");
    assert!(ready.starts_with("HTTP/1.1 503"), "{ready}");
    let body = ready.split_once("\r\n\r\n").unwrap().1;
    assert_eq!(body, "not ready: database, identity provider\n");

    let page = get(listen, "/");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    let log = std::fs::read_to_string(log.path()).unwrap();
    assert!(log.contains("GET /ready 503"), "{log}");
    assert!(!log.contains("kept-out"), "the password is in the log");
}

#[test]
fn without_a_database_the_session_is_neither_confirmed_nor_denied() {
    let _turn = turn();
    // Nothing answers on port 1.
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", "127.0.0.1:9"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"]),
    );
    // 401 and 403 would send the person to the sign in page.
    let answer = get(listen, "/api/session");
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    assert_eq!(answer.split_once("\r\n\r\n").unwrap().1, "");
}

#[test]
fn an_unknown_address_under_api_is_not_found() {
    let _turn = turn();
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk")).args(["--identity-provider", "127.0.0.1:9"]),
    );
    // Not the page, which every other unknown address gets.
    for path in ["/api", "/api/", "/api/no-such-address", "/api/no/such"] {
        let answer = get(listen, path);
        assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        let body = answer.split_once("\r\n\r\n").unwrap().1;
        assert_eq!(body, "Not found.\n", "{path}");
    }
}

#[test]
fn every_address_has_its_status_and_body_and_a_line_in_the_log() {
    const NOT_FOUND: &str = "Not found.\n";
    const NO_PROVIDER: &str = "The identity provider is not reachable.\n";
    const PAGE: &str = "<!doctype html>\n";
    let _turn = turn();
    let log = tempfile::NamedTempFile::new().unwrap();
    // Nothing answers on port 1.
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", "127.0.0.1:1"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"])
            .env_remove("DUSK_PUBLIC_URL")
            .env_remove("DUSK_LOG_LEVEL")
            .stdout(log.reopen().unwrap()),
    );
    let mut lines = vec![format!("INFO listening on {listen}")];
    for (method, path, status, start_of_body, event) in [
        ("GET", "/", 200, PAGE, ""),
        ("GET", "/procedures", 200, PAGE, ""),
        ("GET", "/signin", 200, PAGE, ""),
        ("GET", "/signed-out", 200, PAGE, ""),
        ("GET", "/nowhere", 200, PAGE, ""),
        (
            "GET",
            "/ready",
            503,
            "not ready: database, identity provider\n",
            "",
        ),
        (
            "GET",
            "/api/session",
            503,
            "",
            "WARN a session could not be checked: the database could not be used",
        ),
        (
            "GET",
            "/api/sign-in",
            503,
            "Dusk cannot sign you in right now. Try again later.\n",
            "WARN sign in: DUSK_PUBLIC_URL is not set",
        ),
        (
            "GET",
            "/api/sign-in/callback",
            303,
            "",
            "WARN sign in: the state does not match a sign in of this browser",
        ),
        ("GET", "/api", 404, NOT_FOUND, ""),
        ("GET", "/api/nothing", 404, NOT_FOUND, ""),
        ("GET", "/assets", 404, NOT_FOUND, ""),
        ("GET", "/assets/nothing", 404, NOT_FOUND, ""),
        (
            "GET",
            "/auth/v1/nothing",
            502,
            NO_PROVIDER,
            "ERROR the identity provider did not answer: client error (Connect)",
        ),
        ("POST", "/", 405, "", ""),
        ("POST", "/ready", 405, "", ""),
        ("POST", "/api/session", 405, "", ""),
        ("POST", "/api/nothing", 404, NOT_FOUND, ""),
    ] {
        let answer = request(listen, method, path);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let wanted = format!("HTTP/1.1 {status} ");
        assert!(head.starts_with(&wanted), "{method} {path}: {answer}");
        let same = match start_of_body {
            PAGE => body.starts_with(PAGE),
            whole => body == whole,
        };
        assert!(same, "{method} {path}: {answer}");
        if path == "/api/sign-in/callback" {
            let head = head.to_ascii_lowercase();
            assert!(head.contains("\r\nlocation: /signin"), "{answer}");
        }
        if !event.is_empty() {
            lines.push(event.to_string());
        }
        lines.push(format!("INFO {method} {path} {status}"));
    }

    let log = std::fs::read_to_string(log.path()).unwrap();
    let logged: Vec<&str> = log
        .lines()
        .map(|line| {
            // `dusk: <time> <level> <message>`, and for a request the milliseconds at the end.
            let line = line.strip_prefix("dusk: ").expect("the line names dusk");
            let line = line.split_once(' ').expect("a time").1;
            line.rsplit_once(' ')
                .filter(|(_, last)| last.ends_with("ms"))
                .map_or(line, |(line, _)| line)
        })
        .collect();
    assert_eq!(logged, lines);
}

/// The routes that only try out refusals are in test builds alone.
#[test]
fn an_ordinary_build_has_no_test_routes() {
    let _turn = turn();
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", "127.0.0.1:1"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"])
            .env_remove("DUSK_PUBLIC_URL")
            .env_remove("DUSK_LOG_LEVEL")
            .stdout(std::process::Stdio::null()),
    );
    let record = "/api/test/records/00000000-0000-0000-0000-000000000001";
    for path in [
        "/api/test/invite",
        "/api/test/engine-error",
        record,
        &format!("{record}/edit"),
    ] {
        for method in ["GET", "POST"] {
            let answer = request(listen, method, path);
            let (head, body) = answer.split_once("\r\n\r\n").unwrap();
            assert!(
                head.starts_with("HTTP/1.1 404 "),
                "{method} {path}: {answer}"
            );
            assert_eq!(body, "Not found.\n", "{method} {path}");
        }
    }
}
