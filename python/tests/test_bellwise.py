from pathlib import Path

import pytest

import bellwise

DATA = Path(__file__).parents[2] / "tests" / "data"


def test_solves_a_school(tmp_path):
    timetable = bellwise.solve(DATA / "school.fet", seconds=3, threads=2)
    assert timetable.is_valid
    assert timetable.cost == bellwise.Cost(0, 0.0)
    assert (timetable.broken, timetable.unknown_rules) == ({}, ())
    assert len(timetable.lessons) == 32
    assert timetable.lessons[0].time.split()[0] in {"Monday", "Tuesday", "Wednesday", "Thursday", "Friday"}
    timetable.save(tmp_path / "result.fet")
    # the saved file has one timetable left: this one
    again = bellwise.solve(tmp_path / "result.fet", seconds=0.5)
    assert {(x.event, x.time) for x in again.lessons} == {(x.event, x.time) for x in timetable.lessons}


def test_chooses_resources():
    timetable = bellwise.solve(DATA / "school.xml", seconds=1, threads=2)
    assert timetable.is_valid
    coach = next(lesson for lesson in timetable.lessons if lesson.event == "C1-Sport")
    assert coach.resources in {("T1",), ("T2",)}


def test_describes_a_problem():
    problem = bellwise.read(DATA / "school.fet")
    assert (problem.name, problem.times, problem.events) == ("Small school", 20, 32)


def test_errors():
    with pytest.raises(ValueError, match="not a FET or XHSTT file"):
        bellwise.Problem("<html></html>")
    with pytest.raises(ValueError, match="more than zero"):
        bellwise.solve(DATA / "school.fet", seconds=0)
    with pytest.raises(FileNotFoundError):
        bellwise.read(DATA / "missing.fet")
