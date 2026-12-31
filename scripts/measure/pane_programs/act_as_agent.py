"""Run as a pane's command: redraws a status line ten times a second, each inside mode 2026's
marks, as a working agent's program does."""

import itertools
import sys
import time

FRAMES_A_SECOND = 10
SPINNER = "|/-\\"

print("A stand-in for an agent at work.\n", flush=True)
for frame in itertools.count():
    seconds = frame // FRAMES_A_SECOND
    sys.stdout.write(
        f"\x1b[?2026h\r\x1b[2K\x1b[35m{SPINNER[frame % 4]}\x1b[0m Working ({seconds}s, "
        f"{frame * 7} tokens)\x1b[?2026l"
    )
    sys.stdout.flush()
    time.sleep(1 / FRAMES_A_SECOND)
