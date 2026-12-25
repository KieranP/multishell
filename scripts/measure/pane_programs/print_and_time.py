"""Run as a pane's command: once GO exists, prints FILE and times it until the terminal answers
a question put after it, so it has read every byte. Writes the seconds to ANSWER."""

import os
import sys
import termios
import time
import tty

CURSOR_POSITION_QUESTION = b"\x1b[6n"

file, go, answer = sys.argv[1:]
with open(file, "rb") as handle:
    output = handle.read()

terminal = sys.stdin.fileno()
before = termios.tcgetattr(terminal)
tty.setcbreak(terminal)
try:
    open(answer + ".ready", "w").close()
    while not os.path.exists(go):
        time.sleep(0.01)
    started_at = time.monotonic()
    left = memoryview(output)
    while left:
        left = left[os.write(sys.stdout.fileno(), left) :]
    os.write(sys.stdout.fileno(), CURSOR_POSITION_QUESTION)
    reply = b""
    while not reply.endswith(b"R"):
        reply += os.read(terminal, 32)
    seconds = time.monotonic() - started_at
finally:
    termios.tcsetattr(terminal, termios.TCSANOW, before)

with open(answer + ".partial", "w") as handle:
    handle.write(str(seconds))
os.rename(answer + ".partial", answer)
# Held open, so the shell that takes over draws nothing into the next reading.
while True:
    time.sleep(3600)
