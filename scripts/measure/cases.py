"""What is measured, in four launches a run. docs/develop/measuring.md says why each is so."""

import contextlib
import statistics
import threading
import time
import uuid
from pathlib import Path

from fixture import LONG_FILE, MUCH_CHANGED_FILE, SEARCHED_WORD, changed_file, short_file, source_file
from running_app import NoAnswer, Refused, until

PANE_PROGRAMS = Path(__file__).resolve().parent / "pane_programs"
IDLE_SECONDS = 10
FOOTPRINT_INTERVAL = 0.5
MANY_TABS = 20
# It is never at rest, so no longer than its first drawing takes.
AGENT_START_SECONDS = 3
BURST_STEPS = 60
BURST_INTERVAL = 1 / 30
# Past the 300 ms one app waits before it saves, and the system's own delay.
SAVE_PATIENCE = 1.5
SCROLL_SECONDS = 2
SCROLL_SPEED = 3_000
# A hundred and fifty rows hold no more than two seconds of this.
SIDEBAR_SCROLL_SPEED = 1_500
NO_SCROLL = "its helper has no scroll"
FRONT_TRIES = 5
TIMES_EACH = 2

PERCENT = "% of a core"
MEGABYTES = "MB"
SECONDS = "s"
MILLISECONDS = "ms"
KILOBYTES = "KB"
COUNT = "count"


class Launch:
    """A running app, the fixture it reads and where its readings go."""

    def __init__(self, app, fixture, record):
        self.app = app
        self.fixture = fixture
        self.record = record
        self.record("Launch to its first window", SECONDS, app.launch_seconds)
        # With tabs of its own only, and answers of no service: nothing reaches a network.
        app.ask("standInServices", json='{"pullRequests":[],"ciRuns":[]}')
        self.set("opensTerminalOnSelect", "false")
        self.set("defaultShell", str(app.home / "bin/tab/sh"))
        app.ask("resizeWindow", width=1280, height=800)

    def come_to_front(self):
        """An app may start behind the others; showing Settings brings it before them. macOS may
        not grant it at once, and an app behind draws less, so its figures would be too low."""
        for _ in range(FRONT_TRIES):
            self.app.ask("showView", _0="settings")
            with contextlib.suppress(TimeoutError):
                until(lambda: self.app.key_window() not in (None, "main"), 2, "Settings")
            self.app.ask("hideView", _0="settings")
            with contextlib.suppress(TimeoutError):
                until(self.app.is_in_front, 2, "the main window")
                self.record.is_in_front = self.app.is_in_front
                return
        raise TimeoutError(f"the window did not come to the front in {FRONT_TRIES} tries")

    def set(self, key, value):
        self.app.ask("writeGlobalSetting", key=key, value=value)

    def add_project(self, repository):
        self.app.ask("addProject", path=str(repository))
        return self.worktree(repository.name)

    def worktree(self, folder_name):
        def listed():
            worktrees = self.app.ask("listWorktrees")
            named = (it["id"] for it in worktrees if Path(it["path"]).name == folder_name)
            return next(named, None)

        return until(listed, 30, f"the worktree {folder_name}")

    def select(self, worktree):
        self.app.ask("selectWorktree", id=worktree)

    def open_tab(self, worktree, *command):
        order = {"worktreeID": worktree}
        if command:
            order["command"] = [str(word) for word in command]
        return self.app.ask("newTab", _0=order)

    def open_shell(self, worktree):
        opened = self.open_tab(worktree)
        self.wait_for_text(opened["pane"], "ready $")
        return opened

    def wait_for_text(self, pane, text):
        def is_shown():
            try:
                shown = self.app.ask_for_text("readPane", id=pane, includingScrollback=False)
                return text in (shown or "")
            except Refused:
                return False

        until(is_shown, 20, f"{text!r} in a pane")

    @contextlib.contextmanager
    def timed(self, action, records_cpu=False):
        """The time until the block ends, and the CPU until the app is at rest again."""
        cpu_before = self.app.usage().cpu_seconds
        started_at = time.monotonic()
        yield
        self.record(action, SECONDS, time.monotonic() - started_at)
        self.app.settle()
        if records_cpu:
            cpu = self.app.usage().cpu_seconds - cpu_before
            self.record(f"{action}, CPU", SECONDS, cpu)

    def idle(self, state):
        self.app.settle()
        self.use_over_a_while(state)

    def use_over_a_while(self, state):
        before = self.app.usage()
        started_at = time.monotonic()
        # Metal holds 114 MB for a second after any draw, so one look tells of luck.
        footprints = []
        while time.monotonic() - started_at < IDLE_SECONDS:
            time.sleep(FOOTPRINT_INTERVAL)
            after = self.app.usage()
            footprints.append(after.footprint)
        elapsed = time.monotonic() - started_at
        cpu = 100 * (after.cpu_seconds - before.cpu_seconds) / elapsed
        self.record(f"Idle CPU, {state}", PERCENT, cpu)
        self.record(f"Memory, {state}", MEGABYTES, statistics.median(footprints) / 1e6)

    def scroll(self, view, target, points_per_second):
        order = {
            "target": target,
            "pointsPerSecond": points_per_second,
            "seconds": SCROLL_SECONDS,
        }
        why, told = None, {}
        try:
            told = self.app.ask("scrollView", _0=order)
        except NoAnswer:
            why = NO_SCROLL
        frames = told.get("frameMilliseconds", {})
        for name, unit, value in (
            ("median frame", MILLISECONDS, frames.get("median")),
            ("95th percentile frame", MILLISECONDS, frames.get("percentile95")),
            ("worst frame", MILLISECONDS, frames.get("worst")),
            ("refreshes missed", COUNT, told.get("missedRefreshes")),
            ("the display's refresh", MILLISECONDS, told.get("refreshMilliseconds")),
        ):
            action = f"Scroll {view}, {name}"
            if value is None:
                self.record.unmeasured(action, unit, why or "nothing moved")
            else:
                self.record(action, unit, value)


class SaveCount:
    """The times a file in the state folder was replaced, seen by its number and change time."""

    def __init__(self, folder):
        self.folder = folder
        self.count = 0
        self.has_ended = threading.Event()
        self.thread = threading.Thread(target=self.watch, daemon=True)

    def files(self):
        found = {}
        for path in self.folder.glob("*.json"):
            with contextlib.suppress(FileNotFoundError):
                status = path.stat()
                found[path] = (status.st_ino, status.st_mtime_ns)
        return found

    def watch(self):
        seen = self.files()
        while not self.has_ended.wait(0.001):
            now = self.files()
            self.count += sum(1 for path, mark in now.items() if seen.get(path) != mark)
            seen = now

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_):
        self.has_ended.set()
        self.thread.join()


def saves_over(launch, action, step):
    """`step` told each number of a burst in turn, at the pace of a drag."""
    app = launch.app
    app.settle()
    before = app.usage()
    with SaveCount(app.state_folder) as saves:
        due = time.monotonic()
        for number in range(BURST_STEPS):
            step(number)
            due += BURST_INTERVAL
            time.sleep(max(0, due - time.monotonic()))
        time.sleep(SAVE_PATIENCE)
    after = app.usage()
    launch.record(f"{action}, saves", COUNT, saves.count)
    written = after.disk_writes - before.disk_writes
    read = after.disk_reads - before.disk_reads
    launch.record(f"{action}, written", KILOBYTES, written / 1e3)
    launch.record(f"{action}, read", KILOBYTES, read / 1e3)


def memory_once_drawn(app):
    """Metal gives back what it held for a frame about a second after the last one."""
    app.settle()
    time.sleep(2)
    return app.usage().footprint


def at_rest(launch):
    app = launch.app
    before_settings = memory_once_drawn(app)
    launch.come_to_front()
    added = memory_once_drawn(app) - before_settings
    launch.record("Memory added by coming to the front", MEGABYTES, added / 1e6)
    checkout = launch.add_project(launch.fixture.quiet)
    away = launch.worktree("quiet-away")
    launch.select(checkout)
    launch.idle("no terminal")

    shell = launch.open_shell(checkout)
    launch.idle("one shell in view")
    report_state(app, shell["pane"], "running")
    app.settle(AGENT_START_SECONDS)
    launch.use_over_a_while("a quiet agent at work in view")
    report_state(app, shell["pane"], "idle")
    launch.select(away)
    launch.idle("one shell out of view")

    launch.select(checkout)
    agent = launch.open_tab(
        checkout, "/usr/bin/python3", "-I", "-B", PANE_PROGRAMS / "act_as_agent.py"
    )
    launch.wait_for_text(agent["pane"], "Working")
    app.settle(AGENT_START_SECONDS)
    with reporting(app, agent["pane"]):
        launch.use_over_a_while("an agent at work in view")
    app.settle(AGENT_START_SECONDS)
    launch.use_over_a_while("an agent printing, its state left alone")
    app.ask("closeTab", id=agent["tab"], force=True)

    tabs = [shell["tab"]] + [launch.open_shell(checkout)["tab"] for _ in range(MANY_TABS - 1)]
    launch.idle(f"{MANY_TABS} tabs of a shell")

    burst_of_changes(launch, checkout, shell, tabs)


@contextlib.contextmanager
def reporting(app, pane):
    """The pane's agent saying once a second that it works, or rests."""
    has_ended = threading.Event()

    def report():
        number = 0
        while not has_ended.wait(1):
            report_state(app, pane, state_in_turn(number))
            number += 1

    reporter = threading.Thread(target=report, daemon=True)
    reporter.start()
    try:
        yield
    finally:
        has_ended.set()
        reporter.join()


def state_in_turn(number):
    """Neither state is one an app may post a banner for."""
    return "running" if number % 2 == 0 else "idle"


def report_state(app, pane, state):
    app.ask("reportPaneState", _0={"v": 1, "session": pane, "state": state, "agent": "claude"})


def burst_of_changes(launch, checkout, shell, tabs):
    app = launch.app
    app.ask("selectTab", id=shell["tab"])
    app.ask("splitPane", _0={"axis": "horizontal", "tabID": shell["tab"]})
    saves_over(
        launch,
        "Resize a split in 60 steps",
        lambda number: app.ask(
            "resizeSplit", tab=shell["tab"], path=[], shares=[100 + number, 100]
        ),
    )
    saves_over(
        launch,
        "Resize the sidebar in 60 steps",
        lambda number: app.ask("setPanelWidth", _0="sidebar", width=240 + number),
    )

    def open_or_select(number):
        if number % 12 == 0:
            tabs.append(launch.open_tab(checkout)["tab"])
        else:
            app.ask("selectTab", id=tabs[number % len(tabs)])

    saves_over(launch, "Open 5 tabs and select 55", open_or_select)
    saves_over(
        launch,
        "An agent's state changed 60 times",
        lambda number: report_state(app, shell["pane"], state_in_turn(number)),
    )


def repositories(launch):
    app, fixture = launch.app, launch.fixture
    launch.come_to_front()
    files = f"{fixture.size.files:,} files"
    with launch.timed(f"Add a repository of {files} and read its git status", records_cpu=True):
        large = launch.add_project(fixture.large)
        app.ask("describeWorktree", id=large)
    launch.select(large)
    app.settle()
    list_its_files(launch)
    with launch.timed("Search it for a word", records_cpu=True):
        app.ask(
            "searchFiles",
            _0={
                "text": SEARCHED_WORD,
                "matchesCase": False,
                "matchesWholeWord": False,
                "isRegularExpression": False,
                "paths": "",
            },
        )

    type_into_switcher(launch, "its files", "files", ["file-00", "file-005"])

    lines = f"{fixture.size.file_lines:,} lines"
    with launch.timed(f"Open a file of {lines}", records_cpu=True):
        long_file = app.ask("openFileTab", worktree=large, path=LONG_FILE)["tab"]
        find_in(app, long_file, "value_1")
    app.ask("findInFileTab", id=long_file, action={"close": {}})
    launch.scroll("a file", {"tab": {"id": long_file}}, SCROLL_SPEED)

    changed = launch.add_project(fixture.changed)
    launch.select(changed)
    app.settle()
    with launch.timed("Open a diff of a third of a file's lines", records_cpu=True):
        diff = app.ask("openFileTab", worktree=changed, path=MUCH_CHANGED_FILE)["tab"]
        app.ask_once_ready("stepToChange", tab=diff, direction={"next": {}})
    with launch.timed(f"Open All changes over {fixture.size.changed_files} files", records_cpu=True):
        all_changes = app.ask("openAllChangesTab", worktree=changed)["tab"]
        app.ask_once_ready("stepToChange", tab=all_changes, direction={"next": {}})
    launch.record("Memory, All changes open", MEGABYTES, app.usage().footprint / 1e6)
    launch.scroll("All changes", {"tab": {"id": all_changes}}, SCROLL_SPEED)


def list_its_files(launch):
    app = launch.app
    first_list = "Files panel's first list of it"
    added_file = "A new file there listed on the Changes page"
    launch.set("filesPanelMode", "files")
    with launch.timed(first_list, records_cpu=True):
        app.ask("performMenuItem", path=["View", "Files Pane"])
        until(lambda: is_file_list_read(app), 60, "the Files panel's list")
    launch.scroll("the Files panel", {"panel": {"_0": "files-panel"}}, SCROLL_SPEED)

    launch.set("filesPanelMode", "git")
    app.settle()
    added = launch.fixture.large / "added.txt"
    try:
        with launch.timed(added_file):
            added.write_text("new\n")
            until(lambda: lists(app, added.name), 60, "the added file")
    finally:
        added.unlink()
    app.ask("performMenuItem", path=["View", "Files Pane"])
    app.settle()


def type_into_switcher(launch, rows, scope, texts):
    """The first text is typed as the switcher opens, the second over the first's finds."""
    app = launch.app
    listed = []

    def lists_other_rows():
        sections = app.ask("quickSwitcher", _0={"choosesSelected": False})["sections"]
        now = [row for section in sections for row in section["rows"]]
        return now if now and now != listed else None

    for text, when in zip(texts, ("opened and typed in", "a letter more")):
        with launch.timed(f"Quick switcher over {rows}, {when}"):
            order = {"scope": scope, "text": text, "choosesSelected": False}
            app.ask("quickSwitcher", _0=order)
            listed = until(lists_other_rows, 30, "the switcher's finds")
    app.ask("dismissPresentation")


def is_file_list_read(app):
    listed = app.ask("listFiles")
    return bool(listed["rows"]) and not listed["isReading"]


def lists(app, name):
    return any(row["name"] == name for row in app.ask("listFiles")["rows"])


def find_in(app, tab, text):
    return app.ask_once_ready("findInFileTab", id=tab, action={"open": {"_0": text}})


def output_and_rows(launch):
    app, fixture = launch.app, launch.fixture
    launch.come_to_front()
    checkout = launch.add_project(fixture.quiet)
    launch.select(checkout)
    size = fixture.size
    scrolled_pane = print_through_a_pane(
        launch, checkout, f"Print {size.output_megabytes} MB of coloured lines", fixture.output
    )
    launch.scroll("a terminal", {"pane": {"id": scrolled_pane}}, -SCROLL_SPEED)
    print_through_a_pane(
        launch, checkout, f"Print {size.held_frames:,} held frames", fixture.held_output
    )

    with launch.timed(f"Add a project of {size.worktrees} worktrees", records_cpu=True):
        launch.add_project(fixture.many)
        until(
            lambda: len(app.ask("listWorktrees")) > size.worktrees,
            60,
            "the project's worktrees",
        )
    type_into_switcher(launch, "its worktrees", "worktrees", ["feature-0", "feature-01"])
    launch.scroll("the sidebar", {"panel": {"_0": "sidebar"}}, SIDEBAR_SCROLL_SPEED)


def print_through_a_pane(launch, worktree, action, output):
    """Gives the pane it printed in."""
    app = launch.app
    go = app.home / f"go-{uuid.uuid4().hex}"
    answer = go.with_suffix(".answer")
    opened = launch.open_tab(
        worktree,
        "/usr/bin/python3",
        "-I",
        "-B",
        PANE_PROGRAMS / "print_and_time.py",
        output,
        go,
        answer,
    )
    until(Path(f"{answer}.ready").exists, 30, "the printing program")
    app.settle()
    before = app.usage().cpu_seconds
    go.touch()
    until(answer.exists, 120, "the terminal's answer")
    launch.record(action, SECONDS, float(answer.read_text()))
    app.settle()
    launch.record(f"{action}, CPU", SECONDS, app.usage().cpu_seconds - before)
    return opened["pane"]


def everyday(launch):
    """What a hand does all day, one of each at a time, each once the last is at rest."""
    launch.come_to_front()
    # The system's Trash is the account's own, whatever HOME says.
    launch.set("trashesRemovedWorktrees", "false")
    large = launch.add_project(launch.fixture.large)
    changed = launch.add_project(launch.fixture.changed)
    quiet = launch.add_project(launch.fixture.quiet)
    for number in range(TIMES_EACH):
        launch.select(large)
        open_and_close_files(launch, large, changed, number)
        search_files(launch, number)
        launch.select(quiet)
        use_a_shell(launch, quiet, number)
        turn_between_worktrees(launch, quiet, large)
        make_and_remove_a_worktree(launch, number)
        show_other_views(launch)


def open_and_close_files(launch, large, changed, number):
    app = launch.app

    def open_file(worktree, path, text):
        tab = app.ask("openFileTab", worktree=worktree, path=path)["tab"]
        find_in(app, tab, text)
        return tab

    with launch.timed("Open a file of 12 lines", records_cpu=True):
        first = open_file(large, short_file(number), f"value_{number}")
    long_file = open_file(large, LONG_FILE, "value_1")
    app.settle()
    with launch.timed("Open a source file of 800 lines", records_cpu=True):
        open_file(large, source_file(number), f"value_{number}")
    with launch.timed("Turn to a file's tab already open", records_cpu=True):
        app.ask("selectTab", id=first)
        app.ask_once_ready("findInFileTab", id=first, action={"next": {}})
    app.ask("selectTab", id=long_file)
    app.settle()
    with launch.timed("Find another text in a long file"):
        find_in(app, long_file, f"value_{number + 10}")
    launch.select(changed)
    app.settle()
    with launch.timed("Open a changed file of 180 lines", records_cpu=True):
        open_file(changed, changed_file(number), "computed")
    launch.select(large)
    app.settle()
    with launch.timed("Close a file's tab"):
        app.ask("closeTab", id=long_file, force=True)


def search_files(launch, number):
    query = {"matchesCase": False, "matchesWholeWord": False, "paths": ""}
    for kind, text, is_pattern in (
        ("a rare text", f"text {number + 7}\\\"", False),
        ("a pattern", f"value_{number}[0-9] = compute", True),
    ):
        with launch.timed(f"Search files for {kind}", records_cpu=True):
            launch.app.ask(
                "searchFiles", _0={**query, "text": text, "isRegularExpression": is_pattern}
            )


def use_a_shell(launch, checkout, number):
    app = launch.app
    app.settle()
    with launch.timed("Open a tab, to its shell's prompt", records_cpu=True):
        opened = launch.open_shell(checkout)
    # The sum is in the pane only once the shell has worked it out.
    command = f"echo $(({number} + 6990 + 10))"
    with launch.timed("Run a command in it, to its output"):
        app.ask("typeIntoPane", id=opened["pane"], text=command, pressingReturn=True)
        launch.wait_for_text(opened["pane"], str(number + 7000))
    with launch.timed("Split it, to the new pane's prompt", records_cpu=True):
        split = app.ask("splitPane", _0={"axis": "horizontal", "tabID": opened["tab"]})
        launch.wait_for_text(split["pane"], "ready $")
    with launch.timed("Close a tab of two panes"):
        app.ask("closeTab", id=opened["tab"], force=True)


def turn_between_worktrees(launch, here, there):
    for worktree in (there, here):
        with launch.timed("Turn to another worktree", records_cpu=True):
            launch.select(worktree)


def make_and_remove_a_worktree(launch, number):
    app = launch.app
    project = next(it["id"] for it in app.ask("listProjects") if it["name"] == "quiet")
    order = {
        "branch": f"made-{number}",
        "project": {"id": {"_0": project}},
        "createsBranch": True,
        "selectsWorktree": True,
    }
    with launch.timed("Make a worktree", records_cpu=True):
        made = app.ask("newWorktree", _0=order)["id"]
    removal = {
        "worktreeID": made,
        "deletesBranch": True,
        "forcesBranchDeletion": True,
        "force": True,
    }
    with launch.timed("Remove a worktree and its branch"):
        app.ask("removeWorktree", _0=removal)


def show_other_views(launch):
    app = launch.app
    for view, name in (("board", "the Agents Dashboard"), ("settings", "Settings")):
        with launch.timed(f"Show {name}", records_cpu=True):
            app.ask("showView", _0=view)
        app.ask("hideView", _0=view)
        app.settle()


LAUNCHES = {
    "rest": at_rest,
    "repositories": repositories,
    "output": output_and_rows,
    "everyday": everyday,
}
