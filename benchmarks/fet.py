"""bellwise against FET on the examples of FET, with FET as judge.

Usage: python benchmarks/fet.py path/to/fet-cl path/to/fet/examples [--seconds 60] [--set final]

FET stops at its first timetable, so it gets repeated tries on all workers until the time is over. Its best one counts.
The timetable of bellwise goes back into FET with every time and room fixed. If FET accepts it, FET's own count of soft
conflicts is the score. A timetable that FET refuses is no timetable.

The files of both sets have been opened. A better score on them proves nothing new.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

LIST = Path(__file__).with_name("fet_examples.json")
JUDGE_SECONDS = 20
QUIET = [
    f"--writetimetables{view}=false"
    for view in (
        "statistics",
        "dayshorizontal",
        "daysvertical",
        "timehorizontal",
        "timevertical",
        "subgroups",
        "groups",
        "years",
        "teachers",
        "teachersfreeperiods",
        "buildings",
        "rooms",
        "subjects",
        "activitytags",
        "activities",
    )
]


def run_fet(fet: Path, school: Path, seconds: int) -> float | None:
    """The soft conflicts of one timetable of FET, or None if it found none."""
    with tempfile.TemporaryDirectory() as folder:
        options = [f"--inputfile={school}", f"--outputdir={folder}", "--htmllevel=0", f"--timelimitseconds={seconds}"]
        subprocess.run([fet, *options, *QUIET], capture_output=True, check=False)
        for report in Path(folder).glob("timetables/*/*soft_conflicts.txt"):
            found = re.search(r"Total soft conflicts:\s*([\d.]+)", report.read_text(encoding="utf-8-sig"))
            if found and "highest" not in report.name:
                return float(found[1])
    return None


def best_of_fet(fet: Path, school: Path, seconds: int, workers: int) -> float | None:
    end = time.monotonic() + seconds

    def keep_trying(_: int) -> list[float]:
        scores: list[float] = []
        while (left := int(end - time.monotonic())) > 0 and 0 not in scores:
            score = run_fet(fet, school, left)
            if score is not None:
                scores.append(score)
        return scores

    with ThreadPoolExecutor(workers) as pool:
        scores = [score for found in pool.map(keep_trying, range(workers)) for score in found]
    return min(scores, default=None)


def score_of_bellwise(fet: Path, school: Path, seconds: int, workers: int) -> float | None:
    with tempfile.TemporaryDirectory() as folder:
        result = Path(folder) / "result.fet"
        command = [shutil.which("bellwise") or "bellwise", "solve", school, "-o", result]
        subprocess.run(
            [*command, "--seconds", str(seconds), "--threads", str(workers)], capture_output=True, check=False
        )
        return run_fet(fet, result, JUDGE_SECONDS) if result.exists() else None


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("fet", type=Path, help="the program fet-cl")
    parser.add_argument("examples", type=Path, help="the folder examples of FET")
    parser.add_argument("--set", choices=["development", "final"], default="final")
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--workers", type=int, default=6)
    options = parser.parse_args()

    counts = {"better": 0, "equal": 0, "worse": 0, "no timetable from either": 0}
    for name in json.loads(LIST.read_text(encoding="utf-8"))[options.set]:
        school = options.examples / name
        ours = score_of_bellwise(options.fet, school, options.seconds, options.workers)
        theirs = best_of_fet(options.fet, school, options.seconds, options.workers)
        if ours is None and theirs is None:
            result = "no timetable from either"
        elif ours == theirs:
            result = "equal"
        else:
            result = "better" if theirs is None or (ours is not None and ours < theirs) else "worse"
        counts[result] += 1
        print(f"{result:26} bellwise {ours}  FET {theirs}  {name}", flush=True)
    print(counts)


if __name__ == "__main__":
    main()
