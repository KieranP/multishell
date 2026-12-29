#!/usr/bin/env python3
"""Runs the workspace's test programs side by side, each still its own threads.

Usage: scripts/run-tests.py [test name ...], through `make test`, which builds them first.
Why not cargo's own run, or nextest: docs/develop/tests/running-side-by-side.md.
"""

import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO_TEST = ["cargo", "test", "--manifest-path", str(ROOT / "Cargo.toml"), "--workspace", "--offline"]
CORES_PER_PROGRAM = 3
THREADS_PER_CORE = 2


def built_programs():
    """Each test program's name, its command and the folder cargo would run it in."""
    listing = [*CARGO_TEST, "--no-run", "--message-format=json-render-diagnostics"]
    listed = subprocess.run(listing, stdout=subprocess.PIPE, text=True)
    if listed.returncode:
        sys.exit(listed.returncode)
    programs = [("doc tests", [*CARGO_TEST, "--doc", "--"], ROOT)]
    for line in listed.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-artifact" and message["profile"]["test"] and message["executable"]:
            crate = Path(message["manifest_path"]).parent
            source = Path(message["target"]["src_path"]).relative_to(crate)
            programs.append((f"{crate.name} {source}", [message["executable"]], crate))
    return programs


def run(program, test_names, under_way):
    name, command, folder = program
    started = time.monotonic()
    with tempfile.TemporaryFile() as output:
        # Away from the terminal, which an interactive shell of a test's would take, suspending the run.
        started_program = subprocess.Popen(
            [*command, *test_names],
            cwd=folder,
            stdin=subprocess.DEVNULL,
            stdout=output,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        under_way[name] = started_program
        status = started_program.wait()
        del under_way[name]
        output.seek(0)
        said = output.read().decode(errors="replace")
    return name, status, time.monotonic() - started, said


def stop_with_what_they_started(programs):
    """A test's own children are in groups of theirs, and one killed here never stops them."""
    for program in programs:
        # Or it would start more while they are listed.
        signal_if_running(program.pid, signal.SIGSTOP)
    listed = subprocess.run(["ps", "-A", "-o", "pid=,ppid="], stdout=subprocess.PIPE, text=True)
    parents = [tuple(map(int, line.split())) for line in listed.stdout.splitlines()]
    ending = [program.pid for program in programs]
    for parent in ending:
        ending.extend(child for child, its_parent in parents if its_parent == parent)
    for process in ending:
        signal_if_running(process, signal.SIGKILL)


def signal_if_running(process, number):
    try:
        os.kill(process, number)
    except ProcessLookupError:
        pass


def times_of_the_last_run(file):
    try:
        return json.loads(file.read_text())
    except (OSError, ValueError):
        return {}


def cores_allowed():
    cores = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else os.cpu_count()
    try:
        # A container held to part of the host's time is still shown all its cores.
        quota, period = Path("/sys/fs/cgroup/cpu.max").read_text().split()
    except OSError:
        return cores
    return cores if quota == "max" else min(cores, int(quota) // int(period))


def main():
    test_names = sys.argv[1:]
    programs = built_programs()
    times_file = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "test-times.json"
    last_times = times_of_the_last_run(times_file)
    # The longest first, or it would run on alone at the end. One not timed yet may be it.
    programs.sort(key=lambda program: last_times.get(program[0], float("inf")), reverse=True)
    cores = cores_allowed()
    at_once = int(os.environ.get("TEST_PROGRAMS_AT_ONCE") or max(1, cores // CORES_PER_PROGRAM))
    # Never past a thread a core in one program, as cargo runs them.
    os.environ.setdefault("RUST_TEST_THREADS", str(max(1, min(cores, THREADS_PER_CORE * cores // at_once))))

    started = time.monotonic()
    times, failed, under_way = {}, [], {}
    for ending in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(ending, signal.default_int_handler)
    # Some tests end with a daemon still holding its scratch folder, which nothing else removes.
    scratch = tempfile.TemporaryDirectory(prefix="ms-", ignore_cleanup_errors=True)
    os.environ["TMPDIR"] = scratch.name
    pool = ThreadPoolExecutor(at_once)
    runs = [pool.submit(run, program, test_names, under_way) for program in programs]
    try:
        for ended in as_completed(runs):
            name, status, seconds, said = ended.result()
            times[name] = seconds
            if status:
                failed.append(name)
            print(f"\n     Running {name}\n{said.strip()}", flush=True)
    except KeyboardInterrupt:
        pool.shutdown(wait=False, cancel_futures=True)
        stopped = dict(under_way)
        stop_with_what_they_started(list(stopped.values()))
        print(f"\nstopped during: {', '.join(sorted(stopped))}", file=sys.stderr)
        scratch.cleanup()
        sys.exit(130)
    scratch.cleanup()
    if not test_names:
        times_file.write_text(json.dumps(times, indent=1))

    print(f"\n{len(programs)} programs, {at_once} at once, in {time.monotonic() - started:.0f} s")
    if failed:
        sys.exit("failed: " + ", ".join(sorted(failed)))


main()
