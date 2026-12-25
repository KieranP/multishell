"""One launch of a bundle in a scratch home, driven over the helper's own socket."""

import json
import os
import plistlib
import signal
import socket
import subprocess
import time
from pathlib import Path

from process_usage import descendants_of, still_running, usage_of

INSTALLED_IDENTIFIER = "io.multishell.app"
CLEAN_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"
LAUNCH_TIMEOUT = 60
QUIT_TIMEOUT = 10
ANSWER_TIMEOUT = 60
POLL_INTERVAL = 0.001


class Refused(Exception):
    """The app's refusal of a request, by its name on the wire."""

    def __init__(self, refusal):
        super().__init__(json.dumps(refusal))
        self.name = next(iter(refusal))


class NoAnswer(Exception):
    """The app closed the connection, as it does on a request it does not know."""


class Bundle:
    def __init__(self, label, path):
        self.label = label
        self.path = Path(path).resolve()
        self.binary = self.path / "Contents/MacOS/Multishell"
        plist = self.path / "Contents/Info.plist"
        if not self.binary.is_file() or not plist.is_file():
            raise SystemExit(f"{path} is not a Multishell bundle")
        facts = plistlib.loads(plist.read_bytes())
        self.version = f"{facts['CFBundleShortVersionString']}, {facts.get('MultishellCommit')}"
        if facts["CFBundleIdentifier"] == INSTALLED_IDENTIFIER:
            raise SystemExit(
                f"{path} has the installed app's id, so it would share its preferences and\n"
                "permissions. Copy it, and give the copy an id of its own:\n"
                f"  plutil -replace CFBundleIdentifier -string {INSTALLED_IDENTIFIER}.measure "
                "COPY/Contents/Info.plist\n"
                "  codesign --force --deep --sign - COPY"
            )


def until(ready, timeout, what):
    """The first answer of `ready` that is neither None nor False."""
    deadline = time.monotonic() + timeout
    while True:
        answer = ready()
        if answer is not None and answer is not False:
            return answer
        if time.monotonic() > deadline:
            raise TimeoutError(f"{what} did not come within {timeout} s")
        time.sleep(POLL_INTERVAL)


class RunningApp:
    def __init__(self, bundle, home, log_path):
        self.home = home
        self.state_folder = home / "Library/Application Support/Multishell"
        self.socket_path = None
        temporary = home / "tmp"
        temporary.mkdir()
        environment = {
            "HOME": str(home),
            "CFFIXED_USER_HOME": str(home),
            "TMPDIR": str(temporary),
            "SHELL": str(home / "bin/sh"),
            "PATH": CLEAN_PATH,
            "HISTFILE": "",
            "LANG": "en_US.UTF-8",
            "TZ": "UTC",
        }
        with open(log_path, "ab") as log:
            started_at = time.monotonic()
            self.process = subprocess.Popen(
                [str(bundle.binary)],
                env=environment,
                cwd=home,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=log,
                start_new_session=True,
            )
        self.pid = self.process.pid
        try:
            until(self.has_window, LAUNCH_TIMEOUT, "the app's window")
        except BaseException:
            self.stop()
            raise
        self.launch_seconds = time.monotonic() - started_at

    def has_window(self):
        if self.process.poll() is not None:
            raise ChildProcessError(f"the app ended with status {self.process.returncode}")
        if self.socket_path is None:
            self.socket_path = next(iter(self.state_folder.glob("*.sock")), None)
            return False
        try:
            return any(window["identifier"] == "main" for window in self.ask("info")["windows"])
        except (OSError, NoAnswer, Refused):
            return False

    def key_window(self):
        """The window with the keyboard, None where another app has it."""
        windows = self.ask("info")["windows"]
        return next((window["identifier"] for window in windows if window["isKey"]), None)

    def is_in_front(self):
        return self.key_window() == "main"

    def ask(self, request, timeout=ANSWER_TIMEOUT, **fields):
        """What the app answers, read as JSON; None for a plain done."""
        output = self.ask_for_text(request, timeout, **fields)
        return json.loads(output) if output else None

    def ask_for_text(self, request, timeout=ANSWER_TIMEOUT, **fields):
        line = json.dumps({"request": {request: fields}, "v": 1}) + "\n"
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(timeout)
            connection.connect(str(self.socket_path))
            connection.sendall(line.encode())
            connection.shutdown(socket.SHUT_WR)
            answer = b""
            while not answer.endswith(b"\n"):
                part = connection.recv(1 << 20)
                if not part:
                    break
                answer += part
        if not answer:
            raise NoAnswer(request)
        reply = json.loads(answer)
        if reply.get("refusal"):
            raise Refused(reply["refusal"])
        return reply.get("output")

    def ask_once_ready(self, request, timeout=ANSWER_TIMEOUT, **fields):
        """As `ask`, again and again while a tab's rows are still being read."""

        def answer():
            try:
                return (self.ask(request, **fields),)
            except Refused as refusal:
                if refusal.name == "fileTabNotRead":
                    return None
                raise

        return until(answer, timeout, request)[0]

    def usage(self):
        return usage_of(self.pid)

    def settle(self, timeout=20):
        """Waits until a launch, a read or a draw has died down: half a second twice over in
        which the app took under 3% of a core. Gives up quietly, the reading then telling."""
        deadline = time.monotonic() + timeout
        quiet = 0
        while quiet < 2 and time.monotonic() < deadline:
            before = self.usage().cpu_seconds
            time.sleep(0.5)
            quiet = quiet + 1 if self.usage().cpu_seconds - before < 0.015 else 0

    def stop(self):
        """Quits the app, then ends what is left of the processes under it, no others."""
        under_it = descendants_of(self.pid)
        if self.process.poll() is None:
            try:
                self.ask("quit", timeout=QUIT_TIMEOUT, force=True)
            except (OSError, NoAnswer, Refused):
                pass
            try:
                self.process.wait(QUIT_TIMEOUT)
            except subprocess.TimeoutExpired:
                self.process.terminate()
                try:
                    self.process.wait(QUIT_TIMEOUT)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait()
        deadline = time.monotonic() + 2
        while still_running(under_it) and time.monotonic() < deadline:
            time.sleep(0.1)
        for pid in still_running(under_it):
            try:
                os.kill(pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                # Gone meanwhile, or `login`, which is root's and ends with its terminal.
                pass
