"""`run` measures the bundles given, in turn, and `tables` sets the newest readings side by side."""

import argparse
import datetime
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback
from pathlib import Path

from cases import LAUNCHES, Launch
from fixture import FULL, SMALL, Fixture, remove
from readings import Record, header, newest_passes, read, table
from running_app import Bundle, NoAnswer, Refused, RunningApp

ROOT = Path(__file__).resolve().parents[2]
READINGS = ROOT / ".build/measurements/readings.jsonl"
LOAD_PATIENCE = 300
EXIT_BUSY = 75


def labelled_bundle(text):
    label, _, path = text.partition("=")
    if not label or not path:
        raise argparse.ArgumentTypeError(f"{text!r} is not LABEL=BUNDLE")
    return label, path


def arguments():
    parser = argparse.ArgumentParser(prog="scripts/measure.sh", description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    run = commands.add_parser("run", help="measure one bundle, or several in turn")
    run.add_argument("bundles", nargs="+", type=labelled_bundle, metavar="LABEL=BUNDLE")
    run.add_argument("--runs", type=int, default=5)
    run.add_argument("--launches", nargs="+", choices=LAUNCHES, default=list(LAUNCHES))
    run.add_argument("--load-limit", type=float, default=2.5)
    for command in (run, commands.add_parser("tables", help="print the newest readings")):
        command.add_argument("--small", action="store_true", help="a small fixture, as a trial")
        command.add_argument("--readings", type=Path, default=READINGS)
    return parser.parse_args()


def machine():
    def told(name):
        return subprocess.run(
            ["/usr/sbin/sysctl", "-n", name], capture_output=True, text=True, check=True
        ).stdout.strip()

    memory = int(told("hw.memsize")) // 2**30
    chip = told("machdep.cpu.brand_string")
    return f"{chip}, {memory} GB, macOS {platform.mac_ver()[0]}"


def power():
    told = subprocess.run(["/usr/bin/pmset", "-g"], capture_output=True, text=True).stdout
    source = subprocess.run(
        ["/usr/bin/pmset", "-g", "batt"], capture_output=True, text=True
    ).stdout
    is_low = any(line.split()[:2] == ["lowpowermode", "1"] for line in told.splitlines())
    return ("on battery" if "Battery Power" in source else "on mains power") + (
        ", in Low Power Mode" if is_low else ""
    )


def wait_for_quiet(limit):
    """The load average of the last minute, once it is within `limit`."""
    deadline = time.monotonic() + LOAD_PATIENCE
    while True:
        load = os.getloadavg()[0]
        if load <= limit:
            return load
        if time.monotonic() > deadline:
            print(
                f"the load average is {load:.1f}, over {limit}: something else is at work, and "
                "would be in the figures",
                file=sys.stderr,
            )
            raise SystemExit(EXIT_BUSY)
        time.sleep(2)


def measure(options):
    bundles = [Bundle(label, path) for label, path in options.bundles]
    size = SMALL if options.small else FULL
    facts = {
        "pass": datetime.datetime.now().isoformat(sep=" ", timespec="seconds"),
        "fixture": size.name,
        "machine": machine(),
        "power": power(),
    }
    scratch = Path(tempfile.mkdtemp(prefix="ms", dir="/tmp"))
    # A display that slept would have no frames to give; this ends with the script.
    awake = subprocess.Popen(["/usr/bin/caffeinate", "-di", "-w", str(os.getpid())])
    failures = 0
    try:
        fixture = Fixture(scratch, size)
        for number in range(1, options.runs + 1):
            for bundle in bundles:
                for name in options.launches:
                    load = wait_for_quiet(options.load_limit)
                    print(f"run {number} of {bundle.label}: {name}", file=sys.stderr)
                    record = Record(
                        options.readings,
                        {
                            **facts,
                            "app": bundle.label,
                            "version": bundle.version,
                            "run": number,
                            "load": round(load, 2),
                        },
                    )
                    try:
                        launch_and_measure(bundle, fixture, LAUNCHES[name], record)
                    except (NoAnswer, OSError, Refused, TimeoutError):
                        failures += 1
                        traceback.print_exc()
                        keep_log(scratch, options.readings.parent)
    finally:
        awake.terminate()
        awake.wait()
        remove(scratch)
    return failures


def launch_and_measure(bundle, fixture, case, record):
    home = fixture.fresh_home()
    app = RunningApp(bundle, home, fixture.folder / "app.log")
    try:
        case(Launch(app, fixture, record))
    finally:
        app.stop()
        remove(home)


def keep_log(scratch, folder):
    log = scratch / "app.log"
    if log.is_file() and log.stat().st_size:
        folder.mkdir(parents=True, exist_ok=True)
        kept = shutil.copy(log, folder / "last-failure.log")
        print(f"the app's log is kept at {kept}", file=sys.stderr)


def print_tables(options):
    size = SMALL if options.small else FULL
    by_app = newest_passes(read(options.readings), size.name)
    if not by_app:
        raise SystemExit(f"{options.readings} has no readings of the {size.name} fixture")
    if options.small:
        print("A trial over the small fixture, not for the record.\n")
    print(f"{header(by_app)}\n\n{table(by_app)}")


def main():
    # So that a closed terminal, too, quits the app and clears the scratch folder.
    for ending in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(ending, lambda number, _: sys.exit(128 + number))
    options = arguments()
    failures = measure(options) if options.command == "run" else 0
    print_tables(options)
    if failures:
        raise SystemExit(f"{failures} launches did not get through what they measure; see above")


main()
