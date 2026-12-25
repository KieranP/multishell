"""The scratch repositories a pass reads, and the empty home each launch starts in."""

import contextlib
import os
import shutil
import subprocess
from collections import namedtuple
from pathlib import Path

Size = namedtuple(
    "Size",
    "name files changed_files changed_lines file_lines worktrees output_megabytes held_frames",
)
# The long file is just within the 1 MiB past which a file opens as a notice.
FULL = Size("full", 60_000, 400, 60, 16_000, 150, 200, 10_000)
SMALL = Size("small", 600, 20, 60, 2_000, 12, 2, 300)

FILES_IN_A_FOLDER = 100
# In one file of sixty, so a search of the full repository finds a thousand.
SEARCHED_WORD = "lighthouse"
FILES_TO_A_FIND = 60
LONG_FILE = "src/long.rs"
MUCH_CHANGED_FILE = "src/rewritten.rs"
SOURCE_FILES = 10
SOURCE_FILE_LINES = 800
FRAME_ROWS = 24
BEGIN_HELD, END_HELD = b"\x1b[?2026h", b"\x1b[?2026l"

# No repacking behind a commit, which would run on into the first readings.
GIT_CONFIG = """\
[user]
\tname = Ada Lovelace
\temail = ada@example.com
[init]
\tdefaultBranch = main
[commit]
\tgpgsign = false
[maintenance]
\tauto = false
"""

# `login` hands a shell the account's own home, so this puts the scratch one back
# and reads no startup file. Named sh, so the app gives it sh's flags.
SHELL = """\
#!/bin/bash
export HOME='{home}' HISTFILE= BASH_SILENCE_DEPRECATION_WARNING=1
export PATH=/usr/bin:/bin:/usr/sbin:/sbin PS1='ready $ '
exec /bin/bash --noprofile --norc "$@"
"""


def short_file(number):
    return f"part-{number // FILES_IN_A_FOLDER:03}/file-{number:05}.rs"


def changed_file(number):
    return f"src/changed-{number:03}.rs"


def source_file(number):
    return f"src/source-{number}.rs"


def source_line(number):
    return f"let value_{number} = compute({number}, \"text {number}\"); // step {number}\n"


class Fixture:
    def __init__(self, folder, size):
        self.folder = Path(folder)
        self.size = size
        self.home_count = 0
        self.git_home = self.folder / "git"
        self.git_home.mkdir()
        (self.git_home / ".gitconfig").write_text(GIT_CONFIG)
        self.quiet = self.quiet_repository()
        self.large = self.large_repository()
        self.changed = self.changed_repository()
        self.many = self.many_worktrees()
        self.output = self.folder / "output.txt"
        self.output.write_bytes(coloured_output(size.output_megabytes))
        self.held_output = self.folder / "held.txt"
        self.held_output.write_bytes(held_frames(size.held_frames))

    def git(self, repository, *words):
        subprocess.run(
            ["/usr/bin/git", "-C", str(repository), *words],
            env={"HOME": str(self.git_home), "PATH": "/usr/bin:/bin", "GIT_CONFIG_NOSYSTEM": "1"},
            check=True,
            stdout=subprocess.DEVNULL,
        )

    def repository(self, name, files):
        repository = self.folder / "code" / name
        repository.mkdir(parents=True)
        self.git(repository, "init", "--quiet")
        for path, text in files:
            target = repository / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(text)
        self.git(repository, "add", "--all")
        self.git(repository, "commit", "--quiet", "--message", "Start")
        return repository

    def quiet_repository(self):
        """A project at rest: a checkout for the terminals and a worktree to turn away to."""
        repository = self.repository("quiet", [("README.md", "# Quiet\n")])
        self.git(repository, "worktree", "add", "--quiet", "../quiet-away", "-b", "away")
        return repository

    def large_repository(self):
        def files():
            for number in range(self.size.files):
                lines = [source_line(number + line) for line in range(12)]
                if number % FILES_TO_A_FIND == 0:
                    lines.append(f"// the {SEARCHED_WORD} of {number}\n")
                yield short_file(number), "".join(lines)
            for number in range(SOURCE_FILES):
                lines = map(source_line, range(number, number + SOURCE_FILE_LINES))
                yield source_file(number), "".join(lines)
            yield LONG_FILE, "".join(map(source_line, range(self.size.file_lines)))

        repository = self.repository("large", files())
        self.git(repository, "repack", "-a", "-d", "--quiet")
        self.git(repository, "status")
        return repository

    def changed_repository(self):
        """Files with every third line changed since the commit, and one of them long."""
        paths = [changed_file(number) for number in range(self.size.changed_files)]
        lengths = {path: self.size.changed_lines * 3 for path in paths}
        lengths[MUCH_CHANGED_FILE] = self.size.file_lines // 4
        repository = self.repository(
            "changed",
            ((path, "".join(map(source_line, range(count)))) for path, count in lengths.items()),
        )
        for path, count in lengths.items():
            lines = map(source_line, range(count))
            changed = (
                line.replace("compute", "computed") if number % 3 == 0 else line
                for number, line in enumerate(lines)
            )
            (repository / path).write_text("".join(changed))
        return repository

    def many_worktrees(self):
        repository = self.repository("many", [("README.md", "# Many\n")])
        for number in range(self.size.worktrees):
            name = f"feature-{number:03}"
            self.git(repository, "worktree", "add", "--quiet", f"../many-{name}", "-b", name)
        return repository

    def fresh_home(self):
        """Short, as macOS allows a socket's path 104 bytes."""
        self.home_count += 1
        home = self.folder / f"h{self.home_count}"
        # The tabs' shell is the same script at another path, as an app may start the
        # account's own shell for one equal to SHELL.
        for shell in (home / "bin/sh", home / "bin/tab/sh"):
            shell.parent.mkdir(parents=True)
            shell.write_text(SHELL.format(home=home))
            shell.chmod(0o755)
        shutil.copy(self.git_home / ".gitconfig", home)
        return home


def coloured_output(megabytes):
    """Lines as a build prints them, a colour or two in each."""
    lines = b"".join(
        b"\x1b[3%dm%8d\x1b[0m compiling \x1b[1mmodule_%05d\x1b[0m in 0.%03d s, no warnings\r\n"
        % (number % 7 + 1, number, number, number % 1000)
        for number in range(20_000)
    )
    return lines * max(1, megabytes * 1_000_000 // len(lines))


def held_frames(count):
    """Whole screens drawn between mode 2026's marks, as an agent's program draws them."""
    frames = []
    for frame in range(count):
        rows = (
            b"\x1b[%d;1H\x1b[3%dm%s\x1b[0m"
            % (row + 1, row % 7 + 1, (b"frame %06d row %02d " % (frame, row)) * 4)
            for row in range(FRAME_ROWS)
        )
        frames.append(BEGIN_HELD + b"".join(rows) + END_HELD)
    return b"".join(frames)


def remove(folder):
    """The scratch folder alone; its files may have been made read-only by a run."""

    def after_making_writable(act, path, _):
        with contextlib.suppress(FileNotFoundError):
            os.chmod(os.path.dirname(path), 0o700)
            act(path)

    shutil.rmtree(folder, onerror=after_making_writable)
