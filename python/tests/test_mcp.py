from pathlib import Path

import pytest

pytest.importorskip("mcp")

from bellwise.mcp_server import describe_school, solve_timetable

SCHOOL = str(Path(__file__).parents[2] / "tests" / "data" / "school.fet")


def test_describes_and_solves(tmp_path):
    assert describe_school(SCHOOL)["events"] == 32
    output = tmp_path / "result.fet"
    answer = solve_timetable(SCHOOL, str(output), seconds=2)
    assert answer["valid"]
    assert answer["optional_rules_broken"] == 0
    assert output.exists()


def test_errors_are_answers(tmp_path):
    assert "error" in describe_school(str(tmp_path / "missing.fet"))
    assert "another file" in solve_timetable(SCHOOL, SCHOOL)["error"]
