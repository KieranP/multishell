"""The raw readings, a JSON object a line in one file that is only added to, and their tables."""

import datetime
import json
import statistics
from pathlib import Path

NOT_MEASURED = "not measured"


class Record:
    """Adds one app's readings of one launch to the file."""

    def __init__(self, path, facts):
        self.path = Path(path)
        self.facts = facts
        # Set once the window has been brought to the front, to notice its leaving.
        self.is_in_front = None

    def __call__(self, action, unit, value):
        self.add(action=action, unit=unit, value=value)

    def unmeasured(self, action, unit, why):
        self.add(action=action, unit=unit, value=None, why=why)

    def add(self, **reading):
        if self.is_in_front is not None:
            reading["in_front"] = self.is_in_front()
        reading["at"] = datetime.datetime.now().isoformat(timespec="milliseconds")
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with open(self.path, "a") as file:
            file.write(json.dumps({**self.facts, **reading}, sort_keys=True) + "\n")


def read(path):
    if not path.is_file():
        return []
    with open(path) as file:
        return [json.loads(line) for line in file if line.strip()]


def newest_passes(readings, size):
    """Each app's readings of its newest pass over that fixture, by its label, in the order the
    apps were last measured."""
    newest = {}
    for reading in readings:
        if reading["fixture"] == size:
            newest[reading["app"]] = reading["pass"]
    return {
        app: [it for it in readings if (it["app"], it["pass"]) == (app, last)]
        for app, last in newest.items()
    }


def number(value):
    """Three figures, which is more than two runs agree on."""
    if value == 0:
        return "0"
    if abs(value) >= 100:
        return f"{value:,.0f}"
    if abs(value) < 0.001:
        return f"{value:.1g}"
    return f"{float(f'{value:.3g}'):g}"


def median(readings):
    values = [it["value"] for it in readings if it["value"] is not None]
    return statistics.median(values) if values else None


def figure(readings, is_better):
    """The median, bold where it is the better, and the worst; or why there is none."""
    values = [it["value"] for it in readings if it["value"] is not None]
    if values:
        middle = number(statistics.median(values))
        return f"{f'**{middle}**' if is_better else middle} ({number(max(values))})"
    return f"{NOT_MEASURED}: {readings[0]['why']}" if readings else NOT_MEASURED


def difference(ours, other):
    if ours is None or not other:
        return ""
    percent = round(100 * (ours - other) / other)
    return f"{percent:+d}%" if percent else "0%"


def row(cells):
    return "| " + " | ".join(cells) + " |"


def table(by_app):
    """An action a row, in the order first measured. Of two apps, how far the first is from the
    second."""
    actions = {}
    for readings in by_app.values():
        for it in readings:
            actions.setdefault((it["action"], it["unit"]), None)
    compares_two = len(by_app) == 2
    heads = ["Action", "Unit", *by_app] + ["Difference"] * compares_two
    lines = [row(heads), row(["---", "---"] + ["---:"] * (len(heads) - 2))]
    for action, unit in actions:
        of_action = [
            [it for it in readings if (it["action"], it["unit"]) == (action, unit)]
            for readings in by_app.values()
        ]
        medians = [median(readings) for readings in of_action]
        is_a_contest = compares_two and None not in medians and medians[0] != medians[1]
        cells = [action, unit] + [
            figure(readings, is_a_contest and middle == min(medians))
            for readings, middle in zip(of_action, medians)
        ]
        if compares_two:
            cells.append(difference(*medians))
        lines.append(row(cells))
    return "\n".join(lines)


def header(by_app):
    """What a reader needs to know of the figures: the builds, the machine and what else ran."""
    lines = []
    for app, readings in by_app.items():
        first = readings[0]
        loads = [it["load"] for it in readings]
        behind = sum(1 for it in readings if not it.get("in_front", True))
        lines.append(
            f"- {app}: {first['version']}, measured {first['pass']} on {first['machine']}, "
            f"{first['power']}. Load average before each launch {min(loads):.1f} to "
            f"{max(loads):.1f}."
            + (f" {behind} readings with another app in front, so too low." if behind else "")
        )
    return "\n".join(lines)
