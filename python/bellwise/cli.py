"""The ``bellwise`` command. The Rust library does the work."""

from __future__ import annotations

import sys

from bellwise._bellwise import run_cli


def main() -> int:
    if sys.argv[1:2] == ["mcp"]:
        from bellwise.mcp_server import run  # noqa: PLC0415 - needs the optional package

        run()
        return 0
    sys.stdout.flush()
    return run_cli(sys.argv[1:])


if __name__ == "__main__":
    sys.exit(main())
