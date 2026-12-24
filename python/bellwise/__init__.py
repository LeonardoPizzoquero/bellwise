"""School timetables in about a minute, from FET and XHSTT files."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path

from bellwise._bellwise import ProblemFile, __version__

__all__ = ["Cost", "Lesson", "Problem", "Timetable", "__version__", "read", "solve"]


@dataclass(frozen=True)
class Cost:
    """What a timetable breaks. Smaller is better, and the mandatory part decides first."""

    mandatory: int
    """Broken mandatory rules. With zero, the timetable is valid."""
    optional: float
    """Broken optional rules, by weight: the number that FET calls soft conflicts."""


@dataclass(frozen=True)
class Lesson:
    """One lesson."""

    event: str
    """The activity of FET or the event of XHSTT, by its name in the file."""
    time: str | None
    """When it begins: the day and the hour in FET."""
    duration: int
    """How many times it takes."""
    resources: tuple[str, ...]
    """What the search chose for it, such as its room. What the file already fixes is not here."""


@dataclass(frozen=True)
class Timetable:
    """The result of a search."""

    lessons: tuple[Lesson, ...]
    cost: Cost
    broken: dict[str, Cost]
    """The cost of each kind of rule that is broken."""
    unknown_rules: tuple[str, ...]
    """Kinds of rules in the file that bellwise does not know: it did not check them."""
    text: str = field(repr=False)
    """The file with the timetable in it."""

    @property
    def is_valid(self) -> bool:
        """Every mandatory rule that bellwise knows is met."""
        return self.cost.mandatory == 0

    def save(self, path: str | Path) -> None:
        """Write the file with the timetable. Open a FET result in FET and generate: FET shows and checks it."""
        Path(path).write_text(self.text, encoding="utf-8", newline="\n")


class Problem:
    """A school, read from a file."""

    def __init__(self, text: str) -> None:
        self._file = ProblemFile(text)

    @property
    def name(self) -> str:
        return self._file.name

    @property
    def times(self) -> int:
        """Times in a week."""
        return self._file.times

    @property
    def resources(self) -> int:
        """Sets of students, teachers and rooms."""
        return self._file.resources

    @property
    def events(self) -> int:
        return self._file.events

    @property
    def unknown_rules(self) -> tuple[str, ...]:
        """Kinds of rules in the file that bellwise does not know."""
        return tuple(self._file.unknown_rules)

    def solve(self, *, seconds: float = 60.0, threads: int = 0, seed: int = 1) -> Timetable:
        """Search for ``seconds``, or less if no rule is broken. ``threads=0`` uses all processors."""
        lessons, cost, broken, text = self._file.solve(seconds, threads, seed)
        return Timetable(
            lessons=tuple(Lesson(event, time, duration, tuple(chosen)) for event, time, duration, chosen in lessons),
            cost=Cost(*cost),
            broken={rule: Cost(*parts) for rule, parts in broken},
            unknown_rules=self.unknown_rules,
            text=text,
        )


def read(path: str | Path) -> Problem:
    """Read a FET file (.fet) or an XHSTT file (.xml)."""
    return Problem(Path(path).read_text(encoding="utf-8-sig", errors="replace"))


def solve(path: str | Path, *, seconds: float = 60.0, threads: int = 0, seed: int = 1) -> Timetable:
    """Read a file and find a timetable for it."""
    return read(path).solve(seconds=seconds, threads=threads, seed=seed)
