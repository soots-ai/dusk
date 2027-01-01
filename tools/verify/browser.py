"""A headless Chrome with a virtual authenticator, and the HTTPS that stands in front of the
server for it. Only the standard library: the certificate is made here and Chrome is driven over
its DevTools pipe."""

import base64
import contextlib
import hashlib
import http.client
import json
import os
import secrets
import select
import shutil
import ssl
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from services import Failed, clean_env, end, record

# The public web address of the started services. The browser resolves it to the HTTPS front.
HOST = "dusk.test"
ADDRESS = f"https://{HOST}"


def _der(tag, body):
    length = len(body)
    if length < 128:
        head = bytes([length])
    else:
        octets = length.to_bytes((length.bit_length() + 7) // 8, "big")
        head = bytes([0x80 | len(octets)]) + octets
    return bytes([tag]) + head + body


def _sequence(*parts):
    return _der(0x30, b"".join(parts))


def _integer(number):
    return _der(0x02, number.to_bytes(number.bit_length() // 8 + 1, "big"))


def _bits(body):
    return _der(0x03, b"\0" + body)


def _pem(label, der):
    text = base64.b64encode(der).decode()
    lines = "\n".join(text[at : at + 64] for at in range(0, len(text), 64))
    return f"-----BEGIN {label}-----\n{lines}\n-----END {label}-----\n"


def _is_prime(number):
    if any(number % small == 0 for small in (3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37)):
        return False
    odd, twos = number - 1, 0
    while odd % 2 == 0:
        odd, twos = odd // 2, twos + 1
    for _ in range(20):
        power = pow(secrets.randbelow(number - 3) + 2, odd, number)
        if power in (1, number - 1):
            continue
        for _ in range(twos - 1):
            power = power * power % number
            if power == number - 1:
                break
        else:
            return False
    return True


def _prime(bits):
    while True:
        number = secrets.randbits(bits) | (3 << (bits - 2)) | 1
        # The public exponent 65537 needs a number it does not divide.
        if number % 65537 != 1 and _is_prime(number):
            return number


def make_certificate(certificate_file, key_file):
    """Writes a new self signed certificate for HOST and its key. Returns what Chrome takes to
    trust it: the hash of its public key."""
    p, q = _prime(1024), _prime(1024)
    n, e = p * q, 65537
    d = pow(e, -1, (p - 1) * (q - 1))
    null = b"\x05\x00"
    signing = _sequence(bytes.fromhex("06092a864886f70d01010b"), null)  # sha256WithRSAEncryption
    rsa = _sequence(bytes.fromhex("06092a864886f70d010101"), null)  # rsaEncryption
    public = _sequence(rsa, _bits(_sequence(_integer(n), _integer(e))))
    common_name = _sequence(bytes.fromhex("0603550403"), _der(0x0C, HOST.encode()))
    name = _sequence(_der(0x31, common_name))
    moment = lambda offset: _der(
        0x17, time.strftime("%y%m%d%H%M%SZ", time.gmtime(time.time() + offset)).encode()
    )
    names = _sequence(_der(0x82, HOST.encode()))
    alternative = _sequence(bytes.fromhex("0603551d11"), _der(0x04, names))
    body = _sequence(
        _der(0xA0, _integer(2)),
        _integer(secrets.randbits(63) + 1),
        signing,
        name,
        _sequence(moment(-86400), moment(30 * 86400)),
        name,
        public,
        _der(0xA3, _sequence(alternative)),
    )
    digest = bytes.fromhex("3031300d060960864801650304020105000420") + hashlib.sha256(body).digest()
    padded = b"\x00\x01" + b"\xff" * (256 - len(digest) - 3) + b"\x00" + digest
    signature = pow(int.from_bytes(padded, "big"), d, n).to_bytes(256, "big")
    certificate_file.write_text(_pem("CERTIFICATE", _sequence(body, signing, _bits(signature))))
    parts = (0, n, e, d, p, q, d % (p - 1), d % (q - 1), pow(q, -1, p))
    key_file.touch(mode=0o600)
    key_file.write_text(_pem("RSA PRIVATE KEY", _sequence(*map(_integer, parts))))
    return base64.b64encode(hashlib.sha256(public).digest()).decode()


# Headers of one connection, which a proxy does not pass on.
_OWN = {"connection", "keep-alive", "transfer-encoding", "upgrade", "content-length"}


class _Forward(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def forward(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length)
        server = http.client.HTTPConnection("127.0.0.1", self.server.upstream, timeout=60)
        try:
            server.putrequest(self.command, self.path, skip_host=True, skip_accept_encoding=True)
            for name, value in self.headers.items():
                if name.lower() not in _OWN | {"x-forwarded-for"}:
                    server.putheader(name, value)
            # As the proxy in front of a deployment does.
            server.putheader("X-Forwarded-For", "127.0.0.1")
            if length or self.command in ("POST", "PUT", "PATCH"):
                server.putheader("Content-Length", str(len(body)))
            server.endheaders(body)
            answer = server.getresponse()
            data = answer.read()
        except (OSError, http.client.HTTPException):
            self.send_error(502)
            return
        finally:
            server.close()
        self.send_response_only(answer.status, answer.reason)
        for name, value in answer.getheaders():
            if name.lower() not in _OWN:
                self.send_header(name, value)
        if answer.status not in (204, 304):
            self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    do_GET = do_HEAD = do_POST = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = forward


class _Front(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, upstream, tls):
        super().__init__(("127.0.0.1", 0), _Forward)
        self.upstream = upstream
        self.tls = tls

    def finish_request(self, request, address):
        # In the thread of the connection, so that a slow handshake holds up no other.
        try:
            secured = self.tls.wrap_socket(request, server_side=True)
        except OSError:
            return
        with secured:
            super().finish_request(secured, address)

    def handle_error(self, request, address):
        pass  # A browser that closes a connection early is no error.


class Browser:
    """One page in a headless Chrome of its own, for as long as the `with` block runs. `state`
    is the folder of the started services."""

    def __init__(self, state, upstream, spki):
        self.state = state
        tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        tls.load_cert_chain(state / "certificate", state / "certificate-key")
        self.front = _Front(upstream, tls)
        self.spki = spki
        self.requests = {}
        self.statuses = {}
        self.changed = time.monotonic()
        self.received = b""
        self.number = 0
        self.session = None
        self.process = None

    def __enter__(self):
        try:
            self._start()
        except BaseException:
            self.__exit__(None, None, None)
            raise
        return self

    def _start(self):
        threading.Thread(target=self.front.serve_forever, daemon=True).start()
        home = self.state / "browser"
        shutil.rmtree(home, ignore_errors=True)
        home.mkdir()
        flags = [
            "--headless",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            "--no-first-run",
            "--disable-background-networking",
            "--lang=en-US",
            "--window-size=1440,900",
            f"--user-data-dir={home / 'profile'}",
            f"--ignore-certificate-errors-spki-list={self.spki}",
            f"--host-resolver-rules=MAP {HOST} 127.0.0.1:{self.front.server_address[1]}",
            "--remote-debugging-pipe",
        ]
        # Chrome reads DevTools messages from file 3 and writes them to file 4.
        shell = 'exec "$@" 3<&0 4>&1 </dev/null >/dev/null'
        with open(self.state / "logs" / "chrome.log", "ab") as log:
            self.process = subprocess.Popen(
                ["sh", "-c", shell, "sh", "chrome-headless-shell", *flags, "about:blank"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=log,
                env=clean_env(home, LANG="en_US.UTF-8"),
                start_new_session=True,
            )
        target = self.call("Target.createTarget", {"url": "about:blank"})["targetId"]
        attached = self.call("Target.attachToTarget", {"targetId": target, "flatten": True})
        self.session = attached["sessionId"]
        for domain in ("Page", "Runtime", "Network"):
            self.call(f"{domain}.enable")
        self.call("WebAuthn.enable")
        authenticator = {
            "protocol": "ctap2",
            "transport": "internal",
            "hasResidentKey": True,
            "hasUserVerification": True,
            "isUserVerified": True,
            "automaticPresenceSimulation": True,
        }
        added = self.call("WebAuthn.addVirtualAuthenticator", {"options": authenticator})
        self.authenticator = added["authenticatorId"]

    def __exit__(self, *error):
        if self.process:
            one = record(self.process)
            # A message that a Chrome which died did not take cannot be sent any more.
            with contextlib.suppress(OSError):
                self.process.stdin.close()
            end(one)
            self.process.wait()
            self.process.stdout.close()
            self.front.shutdown()
        self.front.server_close()
        shutil.rmtree(self.state / "browser", ignore_errors=True)

    def _receive(self, until):
        """The next message of Chrome, or None when none came before `until`."""
        pipe = self.process.stdout.fileno()
        while b"\0" not in self.received:
            left = until - time.monotonic()
            if left <= 0 or not select.select([pipe], [], [], left)[0]:
                return None
            more = os.read(pipe, 65536)
            if not more:
                raise Failed(f"Chrome ended: see {self.state / 'logs' / 'chrome.log'}")
            self.received += more
        message, self.received = self.received.split(b"\0", 1)
        return json.loads(message)

    def _note(self, message):
        """Keeps count of the requests of the page."""
        method, params = message.get("method", ""), message.get("params", {})
        if method == "Network.requestWillBeSent":
            self.requests[params["requestId"]] = params.get("loaderId")
        elif method in ("Network.loadingFinished", "Network.loadingFailed"):
            self.requests.pop(params["requestId"], None)
        elif method == "Network.responseReceived":
            self.statuses[params["response"]["url"]] = params["response"]["status"]
        elif method == "Page.frameNavigated" and not params["frame"].get("parentId"):
            # Requests of the page that was left can go without a word.
            current = params["frame"]["loaderId"]
            self.requests = {r: of for r, of in self.requests.items() if of == current}
        else:
            return
        self.changed = time.monotonic()

    def call(self, method, params=None):
        self.number += 1
        message = {"id": self.number, "method": method, "params": params or {}}
        if self.session:
            message["sessionId"] = self.session
        try:
            self.process.stdin.write(json.dumps(message).encode() + b"\0")
            self.process.stdin.flush()
        except OSError:
            raise Failed(f"Chrome ended: see {self.state / 'logs' / 'chrome.log'}") from None
        until = time.monotonic() + 30
        while True:
            answer = self._receive(until)
            if answer is None:
                raise Failed(f"Chrome did not answer {method}")
            if answer.get("id") == self.number:
                if "error" in answer:
                    raise Failed(f"Chrome refused {method}: {answer['error']['message']}")
                return answer["result"]
            self._note(answer)

    def pause(self, seconds):
        until = time.monotonic() + seconds
        while (message := self._receive(until)) is not None:
            self._note(message)

    def evaluate(self, script):
        """The value of `script` in the page, or None while the page is changing."""
        try:
            answer = self.call("Runtime.evaluate", {"expression": script, "returnByValue": True})
        except Failed as error:
            if "Chrome refused" in str(error):
                return None
            raise
        return None if "exceptionDetails" in answer else answer["result"].get("value")

    def wait(self, what, ready, limit=30):
        until = time.monotonic() + limit
        while True:
            value = ready()
            if value:
                return value
            if time.monotonic() > until:
                raise Failed(f"waited {limit} s for {what}\n{self.describe()}")
            self.pause(0.2)

    def settle(self, quiet=1.5):
        """Waits until the page is loaded and has made no request for `quiet` seconds."""
        self.wait(
            "the page to load",
            lambda: not self.requests
            and time.monotonic() - self.changed > quiet
            and self.evaluate("document.readyState") == "complete",
        )

    def go(self, url):
        self.changed = time.monotonic()
        answer = self.call("Page.navigate", {"url": url})
        if answer.get("errorText"):
            raise Failed(f"cannot open {url}: {answer['errorText']}")

    def click(self, label):
        """Clicks the button that reads `label`, once there is one that can be used."""
        script = f"""(() => {{
            const wanted = {json.dumps(label.lower())};
            const found = [...document.querySelectorAll('button, [role=button]')].find(
                e => e.getClientRects().length && !e.disabled &&
                    e.innerText.trim().toLowerCase() === wanted);
            if (found) found.click();
            return Boolean(found);
        }})()"""
        self.wait(f"the button {label}", lambda: self.evaluate(script))

    def type(self, selector, text):
        """Types `text` into the first visible field that matches `selector`."""
        script = f"""(() => {{
            const found = [...document.querySelectorAll({json.dumps(selector)})].find(
                e => e.getClientRects().length && !e.disabled);
            if (found) {{ found.focus(); found.select(); }}
            return Boolean(found);
        }})()"""
        self.wait(f"the field {selector}", lambda: self.evaluate(script))
        self.call("Input.insertText", {"text": text})

    def text(self):
        return self.evaluate("document.body ? document.body.innerText : ''") or ""

    def path(self):
        return self.evaluate("location.pathname + location.search") or ""

    def describe(self):
        # A link that sets up an account holds a token: the path is cut before it.
        path = self.path().split("/reset/")[0]
        return f"the page is at {path} and reads:\n{self.text()[:1000]}"

    def credentials(self):
        answer = self.call("WebAuthn.getCredentials", {"authenticatorId": self.authenticator})
        return answer["credentials"]

    def add_credentials(self, credentials):
        for credential in credentials:
            # Chrome asks for the relying party, and does not always say it.
            credential = {"rpId": HOST, **credential}
            parameters = {"authenticatorId": self.authenticator, "credential": credential}
            self.call("WebAuthn.addCredential", parameters)

    def cookies(self):
        return self.call("Network.getCookies", {"urls": [f"{ADDRESS}/"]})["cookies"]

    def add_cookies(self, cookies):
        kept = ("name", "value", "path", "secure", "httpOnly", "sameSite")
        for cookie in cookies:
            # With an address and no domain, it belongs to this host only, as __Host- asks.
            parameters = {name: cookie[name] for name in kept if name in cookie}
            parameters["url"] = f"{ADDRESS}/"
            if cookie.get("expires", -1) > 0:
                parameters["expires"] = cookie["expires"]
            self.call("Network.setCookie", parameters)

    def screenshot(self, file):
        image = self.call("Page.captureScreenshot", {"format": "png"})["data"]
        with open(file, "wb") as out:
            out.write(base64.b64decode(image))
