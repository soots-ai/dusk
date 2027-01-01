//! Starts a program that listens on a free port.
//!
//! A port that was free can be taken before the program has it, by another test too, and the
//! other holder would answer in its place. So no port is used before the program's own log says
//! that it listens there, and when it says that it cannot, another port is tried.

use std::{
    fs,
    net::{SocketAddr, TcpListener},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use tempfile::NamedTempFile;

/// The most ports to try. A further one is tried only when the last one was taken.
const ATTEMPTS: u32 = 5;

/// A running program and its log. The program is stopped when this is dropped, and a failing
/// test shows the log.
pub struct Server(pub Child, NamedTempFile, fn(&mut Child));

impl Server {
    /// What it wrote to standard output and standard error.
    pub fn log(&self) -> String {
        String::from_utf8_lossy(&fs::read(self.1.path()).unwrap()).into_owned()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        (self.2)(&mut self.0);
        if thread::panicking() {
            eprintln!("{}", self.log());
        }
    }
}

/// Starts the server on a free port of 127.0.0.1. `command` gives it without `--listen`.
#[allow(dead_code)]
pub fn serve(wait: Duration, mut command: impl FnMut() -> Command) -> (SocketAddr, Server) {
    let kill = |server: &mut Child| {
        let _ = server.kill();
        let _ = server.wait();
    };
    start("127.0.0.1", wait, kill, |address| {
        let mut command = command();
        command.args(["--listen", &address.to_string()]);
        command
    })
}

/// Runs what `command` gives for a free port, and returns once it listens on `host` and that
/// port, with the port's address on 127.0.0.1.
pub fn start(
    host: &str,
    wait: Duration,
    stop: fn(&mut Child),
    mut command: impl FnMut(SocketAddr) -> Command,
) -> (SocketAddr, Server) {
    for _ in 0..ATTEMPTS {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = free.local_addr().unwrap();
        drop(free);
        let listen = format!("{host}:{}", address.port());

        let mut command = command(address);
        // The line that says it listens is at this level.
        if !command.get_envs().any(|(name, _)| name == "DUSK_LOG_LEVEL") {
            command.env("DUSK_LOG_LEVEL", "info");
        }
        let log = NamedTempFile::new().unwrap();
        // One open file for both, so that neither writes over the other.
        let output = log.reopen().unwrap();
        command.stdout(output.try_clone().unwrap()).stderr(output);
        let mut server = Server(command.spawn().unwrap(), log, stop);

        let started = Instant::now();
        loop {
            if server.log().contains(&format!("listening on {listen}\n")) {
                return (address, server);
            }
            if let Some(status) = server.0.try_wait().unwrap() {
                if server
                    .log()
                    .contains(&format!("cannot listen on {listen}: "))
                {
                    break;
                }
                panic!("no server answered on {listen}: it ended with {status}");
            }
            assert!(
                started.elapsed() < wait,
                "no server answered on {listen} within {wait:?}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
    panic!("no server answered: each of {ATTEMPTS} free ports was taken");
}
