# AGENTS.md

Guidance for AI coding agents (and humans) working **on** this repository.
To **use** bellwise as a tool, read [`llms.txt`](llms.txt) and the [skill](skills/bellwise/SKILL.md).

## Project in one paragraph

bellwise finds school timetables. It is a Rust library with a command, Python bindings and an MCP server. It reads FET and
XHSTT files into one model, where every rule has a price. The search is simulated annealing in several threads, with a
repair phase for the mandatory rules that resist it.

## Checks (all must pass before a commit)

| Command | What it checks |
|---|---|
| `cargo fmt --all --check` | formatting |
| `cargo clippy --workspace --all-targets -- -D warnings` | lint |
| `cargo test --release` | Rust tests |
| `pip install -e ".[mcp,dev]"` then `pytest` | Python tests; install again after a change in Rust |
| `ruff check . && ruff format --check . && mypy` | Python lint, formatting, types |

After a change to the search or to the FET reader, also run `python benchmarks/fet.py`. On an idle computer: another
program that uses the processor makes the search look worse than it is.

On Windows, set `CARGO_TARGET_DIR` to a short path if the linker cannot open a file.

## Layout

| Path | Contents |
|---|---|
| `src/lib.rs` | public API: `solve`, `judge`, options |
| `src/problem.rs` | the model: times, resources, events, rules, prices |
| `src/format/fet.rs`, `xhstt.rs` | readers and writers |
| `src/state.rs` | a timetable with its cost, updated by what a move touches; every rule is counted here |
| `src/mask.rs` | sets of times as bits |
| `src/search/mod.rs` | the phases, annealing, and the settings of each thread |
| `src/search/moves.rs` | the changes that annealing tries |
| `src/search/rebuild.rs` | the repair of mandatory rules |
| `src/search/plan.rs` | which events move together, how they split, where they can begin |
| `src/cli.rs` | the command |
| `python/` | bindings, Python API, MCP server and their tests |
| `benchmarks/fet.py` | bellwise against FET, with FET as judge |

## Conventions

- **Never trust our own count alone.** FET or the official XHSTT evaluator must agree with it. A new rule in a reader needs a
  test with a cost that was checked there.
- **FET has rules that are not in its files.** Two found so far: lessons "consecutive if same day" are mandatory at any
  weight, and without that option at most two lessons of the group fit in a day. Read FET's behaviour, but copy none of its
  code: its license (AGPL) is not ours.
- **A timetable can only be resumed with the plan it was made with** (`Found::plan`), or linked events lose time.
- **Benchmark honesty.** The test files behind the README are open now, so a better score on them proves nothing new. A new
  claim needs files that nobody looked at, a goal written before the run, and one run. Report where bellwise loses.
- Rules that a reader does not know go to `Problem::ignored`. Never drop one silently.
- English in code and documentation; `README.pt-BR.md` mirrors `README.md`. Conventional Commits.

## Definition of done

1. All checks pass. 2. New behaviour has tests; fixes have a regression test. 3. README (both languages), `llms.txt` and the
skill are updated if the command or the API changed.
