//! What the server answers for the page of the web client.

mod common;

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(10);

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
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command
            .args(["--identity-provider", "127.0.0.1:9"])
            .env_remove("DUSK_DEFAULT_LANGUAGE");
        command
    });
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
    // It takes connections and never answers one.
    let database = TcpListener::bind("127.0.0.1:0").unwrap();
    let database = (database.local_addr().unwrap(), database);
    let (listen, server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command
            .args(["--identity-provider", "127.0.0.1:9"])
            .arg("--database")
            .arg(format!("postgres://someone:kept-out@{}/dusk", database.0));
        command
    });
    let page = get(listen, "/");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");

    let ready = get(listen, "/ready");
    assert!(ready.starts_with("HTTP/1.1 503"), "{ready}");
    let body = ready.split_once("\r\n\r\n").unwrap().1;
    assert_eq!(body, "not ready: database, identity provider\n");

    let page = get(listen, "/");
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    let log = server.log();
    assert!(log.contains("GET /ready 503"), "{log}");
    assert!(!log.contains("kept-out"), "the password is in the log");
}

#[test]
fn the_configured_language_counts_while_the_database_does_not_answer() {
    // It takes connections and never answers one.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent = (silent.local_addr().unwrap().to_string(), silent);
    // Nothing answers on port 1.
    let closed = "127.0.0.1:1";
    for (database, configured, code, loading) in [
        (silent.0.as_str(), "nl", "nl", ">Dusk wordt geladen. "),
        (closed, "nl", "nl", ">Dusk wordt geladen. "),
        (closed, "en", "en", ">Loading Dusk. "),
        // An empty value counts as not set.
        (closed, "", "en", ">Loading Dusk. "),
    ] {
        let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
            command.args(["--listen", &listen.to_string()]);
            command
                .args(["--identity-provider", "127.0.0.1:1", "--database"])
                .arg(format!("postgres://someone:kept-out@{database}/dusk"))
                .env("DUSK_DEFAULT_LANGUAGE", configured);
            command
        });
        // The client reads the second attribute. The text shows until it has started.
        let root = format!("<html lang=\"{code}\" data-default-language=\"{configured}\"");
        for path in ["/", "/signin", "/signed-out?reason=expired"] {
            let page = get(listen, path);
            assert!(page.starts_with("HTTP/1.1 200"), "{path}: {page}");
            for part in [root.as_str(), loading] {
                assert!(page.contains(part), "{path} lacks {part}: {page}");
            }
        }
    }
}

#[test]
fn a_configured_language_without_a_file_stops_the_start() {
    let output = Command::new(env!("CARGO_BIN_EXE_dusk"))
        // An address that no server can listen on, so that none keeps running.
        .args(["--listen", "192.0.2.1:1"])
        .args(["--identity-provider", "127.0.0.1:1"])
        .env("DUSK_DEFAULT_LANGUAGE", "fr")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "dusk: DUSK_DEFAULT_LANGUAGE must be en or nl\n");
}

#[test]
fn without_a_database_the_session_is_neither_confirmed_nor_denied() {
    // Nothing answers on port 1.
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command
            .args(["--identity-provider", "127.0.0.1:9"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"]);
        command
    });
    // 401 and 403 would send the person to the sign in page.
    let answer = get(listen, "/api/session");
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    assert_eq!(answer.split_once("\r\n\r\n").unwrap().1, "");
}

#[test]
fn an_unknown_address_under_api_is_not_found() {
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command.args(["--identity-provider", "127.0.0.1:9"]);
        command
    });
    // Not the page, which every other unknown address gets.
    for path in ["/api", "/api/", "/api/no-such-address", "/api/no/such"] {
        let answer = get(listen, path);
        assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        let body = answer.split_once("\r\n\r\n").unwrap().1;
        assert_eq!(body, "Not found.\n", "{path}");
    }
}

#[test]
fn recovery_has_no_address() {
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command.args(["--identity-provider", "127.0.0.1:9"]);
        command
    });
    // `dusk recover` takes access to the host.
    for path in ["/api/recover", "/api/recovery"] {
        for method in ["GET", "POST"] {
            let answer = request(listen, method, path);
            assert!(
                answer.starts_with("HTTP/1.1 404"),
                "{method} {path}: {answer}"
            );
        }
    }
}

#[test]
fn every_address_has_its_status_and_body_and_a_line_in_the_log() {
    const NOT_FOUND: &str = "Not found.\n";
    const NO_PROVIDER: &str = "The identity provider is not reachable.\n";
    const PAGE: &str = "<!doctype html>\n";
    // Nothing answers on port 1.
    let (listen, server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command
            .args(["--identity-provider", "127.0.0.1:1"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"])
            .env_remove("DUSK_PUBLIC_URL")
            .env_remove("DUSK_LOG_LEVEL");
        command
    });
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

    let log = server.log();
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
    let (listen, _server) = common::start("127.0.0.1", WAIT, None, |listen| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command.args(["--listen", &listen.to_string()]);
        command
            .args(["--identity-provider", "127.0.0.1:1"])
            .args(["--database", "postgres://someone:kept-out@127.0.0.1:1/dusk"])
            .env_remove("DUSK_PUBLIC_URL")
            .env_remove("DUSK_LOG_LEVEL");
        command
    });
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
