//! What the server passes on to the identity provider.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    sync::{mpsc, Mutex, MutexGuard, PoisonError},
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

/// Answers one request and gives back its first line and its body.
fn stub_provider() -> (SocketAddr, mpsc::Receiver<(String, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        reader
            .get_mut()
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 9\r\n\r\nfrom-stub")
            .unwrap();
        let body = String::from_utf8(body).unwrap();
        sender.send((first.trim().to_string(), body)).unwrap();
    });
    (address, receiver)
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

#[test]
fn query_and_body_reach_the_identity_provider_unchanged() {
    let _turn = turn();
    let (provider, received) = stub_provider();
    let (listen, _server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", &provider.to_string()]),
    );

    let mut client = connect(listen);
    client.set_read_timeout(Some(WAIT)).unwrap();
    client
        .write_all(
            b"POST /auth/v1/echo?token=a1&next=%2Fb HTTP/1.1\r\nHost: localhost\r\n\
              Content-Length: 5\r\nConnection: close\r\n\r\nhello",
        )
        .unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();

    let (first, body) = received.recv_timeout(WAIT).unwrap();
    assert_eq!(first, "POST /auth/v1/echo?token=a1&next=%2Fb HTTP/1.1");
    assert_eq!(body, "hello");
    assert!(answer.starts_with("HTTP/1.1 201"), "{answer}");
    assert!(answer.ends_with("from-stub"), "{answer}");
}

#[test]
fn log_never_shows_the_token_of_a_set_up_link() {
    let _turn = turn();
    let (provider, received) = stub_provider();
    let (listen, mut server) = start(
        Command::new(env!("CARGO_BIN_EXE_dusk"))
            .args(["--identity-provider", &provider.to_string()])
            .env("DUSK_LOG_LEVEL", "trace")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );

    let mut client = connect(listen);
    client.set_read_timeout(Some(WAIT)).unwrap();
    client
        .write_all(
            b"GET /auth/v1/users/person1/reset/marker4711?next=marker4712 HTTP/1.1\r\n\
              Host: localhost\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    // The link itself still works: only the log leaves the token out.
    let (first, _) = received.recv_timeout(WAIT).unwrap();
    assert!(
        first.contains("/reset/marker4711?next=marker4712"),
        "{first}"
    );

    // The line is written before the answer is sent, so it is there once the server ended.
    server.0.kill().unwrap();
    let mut log = String::new();
    let (mut out, mut err) = (server.0.stdout.take(), server.0.stderr.take());
    out.as_mut().unwrap().read_to_string(&mut log).unwrap();
    err.as_mut().unwrap().read_to_string(&mut log).unwrap();
    assert!(
        log.contains("GET /auth/v1/users/person1/reset/***"),
        "{log}"
    );
    assert!(!log.contains("marker471"), "{log}");
}
