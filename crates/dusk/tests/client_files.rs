//! What the server allows the web client to load, and the licences of the files it ships.

use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Child, Command},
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

/// The status line and the headers of the answer to a GET.
fn head(address: SocketAddr, path: &str) -> String {
    let mut stream = connect(address);
    stream.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let answer = String::from_utf8_lossy(&answer);
    answer.split("\r\n\r\n").next().unwrap().to_string()
}

#[test]
fn security_policy_allows_only_the_servers_own_origin() {
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = free.local_addr().unwrap();
    drop(free);
    let _server = Server(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--listen", &listen.to_string()])
            .args(["--identity-provider", "127.0.0.1:9"])
            .spawn()
            .unwrap(),
    );

    for path in [
        "/",
        "/tasks",
        "/assets/client.js",
        "/assets/style.css",
        "/assets/favicon.svg",
    ] {
        let head = head(listen, path);
        assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}");
        let policies: Vec<_> = head
            .lines()
            .filter_map(|line| line.split_once(": "))
            .filter(|(name, _)| name.eq_ignore_ascii_case("content-security-policy"))
            .map(|(_, policy)| policy)
            .collect();
        assert_eq!(policies.len(), 1, "{path}: {head}");
        let directives: Vec<_> = policies[0]
            .split(';')
            .map(|directive| directive.split_whitespace().collect::<Vec<_>>())
            .filter(|directive| !directive.is_empty())
            .collect();
        assert!(
            directives.contains(&vec!["default-src", "'self'"]),
            "{path}: {policies:?}"
        );
        for source in directives.iter().flat_map(|directive| &directive[1..]) {
            assert!(
                ["'self'", "'none'", "'wasm-unsafe-eval'"].contains(source),
                "{path} allows {source}"
            );
        }
    }
}

#[test]
fn every_font_family_has_its_licence_beside_it() {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/assets/fonts");
    let mut checked = 0;
    for entry in fs::read_dir(&fonts).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.ends_with(".woff2") {
            continue;
        }
        // `geist-mono-400-latin.woff2` is of the family `geistmono`.
        let family = name.split(|c: char| c.is_ascii_digit()).next().unwrap();
        let licence = format!("OFL-{}.txt", family.replace('-', ""));
        let text = fs::read_to_string(fonts.join(&licence))
            .unwrap_or_else(|error| panic!("{name} needs {licence}: {error}"));
        assert!(
            text.contains("SIL OPEN FONT LICENSE Version 1.1"),
            "{licence}"
        );
        checked += 1;
    }
    assert!(checked > 0, "no font file was checked");
}
