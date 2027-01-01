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
    let mut client = connect(address);
    client.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        client,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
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
