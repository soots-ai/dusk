"""Free ports, processes and PostgreSQL for the tools in this folder."""

import os
import secrets
import signal
import socket
import subprocess
import time


class Failed(Exception):
    """Something the person running the tool should read, without a traceback."""


def on_signals():
    """Makes SIGTERM and SIGHUP end the program the way SIGINT does, so that it cleans up."""

    def interrupt(number, frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)


def free_ports(count):
    """Ports of 127.0.0.1 that nothing holds now, all different."""
    held = [socket.socket() for _ in range(count)]
    try:
        for one in held:
            one.bind(("127.0.0.1", 0))
        return [one.getsockname()[1] for one in held]
    finally:
        for one in held:
            one.close()


def listening(port):
    try:
        socket.create_connection(("127.0.0.1", port), timeout=1).close()
        return True
    except OSError:
        return False


def clean_env(home, **extra):
    """All that a program gets from the environment: nothing that changes how it runs."""
    env = {"PATH": os.environ.get("PATH", os.defpath), "HOME": str(home), "TMPDIR": str(home)}
    env.update(extra)
    return env


def spawn(argv, env, log, cwd=None):
    """Starts a program in a process group of its own, with its output in the file `log`."""
    try:
        with open(log, "ab") as out:
            return subprocess.Popen(
                [str(part) for part in argv],
                env=env,
                cwd=cwd,
                stdin=subprocess.DEVNULL,
                stdout=out,
                stderr=out,
                start_new_session=True,
            )
    except OSError as error:
        raise Failed(f"cannot run {argv[0]}: {error.strerror}") from None


def started_at(pid):
    """When the process `pid` started, or None once it has ended."""
    try:
        with open(f"/proc/{pid}/stat", "rb") as stat:
            fields = stat.read().rpartition(b")")[2].split()
    except OSError:
        return None
    # A process that ended and only waits to be collected has ended.
    return None if fields[0] in (b"Z", b"X") else int(fields[19])


def record(process, stop_with=signal.SIGTERM):
    """What it takes to stop `process` later, also from another program."""
    return {"pid": process.pid, "started": started_at(process.pid), "signal": int(stop_with)}


def end(one, patience=8):
    """Stops a recorded process and its group: first kindly, then with SIGKILL."""
    pid, started = one["pid"], one["started"]
    for number in (one["signal"], signal.SIGKILL):
        # The start time tells the process from a later one with the same number.
        if started is None or started_at(pid) != started:
            break
        try:
            os.killpg(pid, number)
        except ProcessLookupError:
            break
        until = time.monotonic() + patience
        while started_at(pid) == started and time.monotonic() < until:
            time.sleep(0.05)
    try:
        os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        pass


def tail(log, lines=20):
    try:
        with open(log, errors="replace") as text:
            return "".join(text.readlines()[-lines:]).rstrip()
    except OSError:
        return ""


def wait_until(what, ready, alive=(), limit=60):
    """Waits until `ready()` is true. `alive` holds (name, process, log) of what must keep
    running meanwhile."""
    until = time.monotonic() + limit
    while True:
        for name, process, log in alive:
            if process.poll() is not None:
                raise Failed(f"{name} ended with code {process.returncode}\n{tail(log)}".rstrip())
        if ready():
            return
        if time.monotonic() > until:
            logs = "\n".join(f"{name}:\n{tail(log)}" for name, _, log in alive)
            raise Failed(f"waited {limit} s for {what}\n{logs}")
        time.sleep(0.1)


def run(argv, env=None):
    """Runs a program to its end and returns what it printed."""
    try:
        done = subprocess.run(
            [str(part) for part in argv],
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=60,
        )
    except OSError as error:
        raise Failed(f"cannot run {argv[0]}: {error.strerror}") from None
    except subprocess.TimeoutExpired:
        raise Failed(f"{argv[0]} did not end within 60 s") from None
    if done.returncode != 0:
        raise Failed(f"{argv[0]} failed:\n{done.stdout}{done.stderr}".rstrip())
    return done.stdout


def start_postgres(folder, log):
    """Makes an empty PostgreSQL in `folder` and starts it on a free port of 127.0.0.1, without
    a Unix socket. Returns the process and its address with the password."""
    data = folder / "postgres"
    password = secrets.token_hex(24)
    password_file = folder / "postgres-password"
    password_file.write_text(password + "\n")
    env = clean_env(folder)
    run(
        [
            "initdb",
            "-D",
            data,
            "--username=postgres",
            "--encoding=UTF8",
            "--locale=C",
            "--auth-host=scram-sha-256",
            f"--pwfile={password_file}",
            "--no-instructions",
            "--no-sync",
        ],
        env,
    )
    password_file.unlink()
    (port,) = free_ports(1)
    settings = ["listen_addresses=127.0.0.1", "unix_socket_directories=", f"port={port}", "fsync=off"]
    options = [part for setting in settings for part in ("-c", setting)]
    process = spawn(["postgres", "-D", data, *options], env, log)
    ready = ["pg_isready", "-q", "-h", "127.0.0.1", "-p", str(port)]
    try:
        wait_until(
            "PostgreSQL",
            lambda: subprocess.run(ready, env=env, capture_output=True).returncode == 0,
            [("PostgreSQL", process, log)],
        )
    except BaseException:
        end(record(process, signal.SIGINT))
        raise
    return process, f"postgres://postgres:{password}@127.0.0.1:{port}/postgres"
