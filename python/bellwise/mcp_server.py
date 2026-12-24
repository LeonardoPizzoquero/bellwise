"""MCP server: lets an AI agent find school timetables."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from mcp.server import MCPServer

from bellwise import read

MAX_SECONDS = 300.0

mcp = MCPServer("bellwise")


@mcp.tool(structured_output=True)
def describe_school(path: str) -> dict[str, Any]:
    """Size of the school in a FET (.fet) or XHSTT (.xml) file, and the rules in it that bellwise does not know.

    Call this first. If there are unknown rules, tell the person: the timetable may break them."""
    try:
        problem = read(path)
    except (OSError, ValueError) as error:
        return {"error": str(error)}
    return {
        "name": problem.name,
        "times_in_a_week": problem.times,
        "resources": problem.resources,
        "events": problem.events,
        "unknown_rules": list(problem.unknown_rules),
    }


@mcp.tool(structured_output=True)
def solve_timetable(path: str, output: str, seconds: float = 60.0, seed: int = 1) -> dict[str, Any]:
    """Find a timetable for the school in a FET or XHSTT file, and write it to the file `output`.

    The search uses all of `seconds` (at most 300) unless no rule is broken. "valid" means that every mandatory rule
    that bellwise knows is met. If it is false, more seconds or another seed may help, or the rules may contradict
    each other. For FET files, the person opens `output` in FET and generates: FET then shows and checks it."""
    if Path(output).resolve() == Path(path).resolve():
        return {"error": "the output must be another file, so that the school is not lost"}
    try:
        timetable = read(path).solve(seconds=min(max(seconds, 1.0), MAX_SECONDS), seed=seed)
        timetable.save(output)
    except (OSError, ValueError) as error:
        return {"error": str(error)}
    return {
        "valid": timetable.is_valid,
        "mandatory_rules_broken": timetable.cost.mandatory,
        "optional_rules_broken": round(timetable.cost.optional, 2),
        "broken": {
            rule: {"mandatory": cost.mandatory, "optional": round(cost.optional, 2)}
            for rule, cost in timetable.broken.items()
        },
        "unknown_rules": list(timetable.unknown_rules),
        "output": output,
    }


def run() -> None:
    mcp.run()


if __name__ == "__main__":
    run()
