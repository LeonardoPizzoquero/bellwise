# bellwise

[![ci](https://github.com/LeonardoPizzoquero/bellwise/actions/workflows/ci.yml/badge.svg)](https://github.com/LeonardoPizzoquero/bellwise/actions/workflows/ci.yml)

**School timetables in about a minute. Reads the files of [FET](https://lalescu.ro/liviu/fet/) and of the
[XHSTT archive](https://www.utwente.nl/en/eemcs/dmmp/hstt/). Written in Rust, for the command line, Python and AI
agents.**

[Português](README.pt-BR.md)

A timetable has mandatory rules (nobody in two places at the same time) and optional ones (mathematics on different
days). FET stops at the first timetable that meets the mandatory rules. bellwise uses the whole minute to break fewer
optional rules.

```
$ bellwise solve school.fet
Every mandatory rule is met.
Optional rules broken, by weight: 12.35.
  days between lessons: 12.35
Wrote school-timetable.fet after 60 s.
```

Open the result in FET and generate: FET shows the timetable, checks it and exports it to HTML or CSV.

## Results

Each test set was opened **once**, with the program frozen and the goal written before. Every program had the same 6 threads of the
same computer (Ryzen 5 3500X), and bellwise had 60 seconds per school. The counting is not ours: it comes from the
rival itself or from the official evaluator of the archive.

**Against FET 7.14.1**, on 20 of the examples that come with it. FET got repeated tries for 60 seconds, and its best one
counts.

| 20 schools | |
|---|---|
| bellwise broke fewer optional rules | **5** |
| the same number | 11 |
| only FET had an accepted timetable | 1 |
| neither had one | 3 |

The largest differences: 12.35 against 125.4, and 6.75 against 37.77.

**Against [KHE](http://jeffreykingston.id.au/khe/)**, on 24 problems of the archive, most of them from real schools. KHE
got up to 10 minutes.

| 24 problems | bellwise | KHE |
|---|---|---|
| better timetable | **19** | 2 |
| all mandatory rules met | **19** | 13 |
| no answer | 0 | 5 |

On the 19 problems that KHE finished: 14 wins, 2 losses and 3 ties.

**Version 0.1.0**, on the same 44 schools: 6 better, 12 equal and none worse against FET, with 2 that neither solved; 19 wins,
2 losses and 3 ties against KHE, with every mandatory rule met on 20. Its fixes were made after these schools were known,
so the tables above are the fair comparison.

### Limits

- **Very tight schools can stay without a valid timetable.** Then the result says which rules are broken. More seconds
  or another `--seed` may help.
- **Not every rule of FET is known.** Of the 267 examples of FET, 209 were left out of the test: they were too small, had
  no optional rule, or had rules that bellwise does not read. `bellwise info` lists the rules of your file that it does not
  know, and the result repeats them.
- **It does not beat the records.** The best known timetables of the archive took hours or days, and most are better than
  these.
- Results change from run to run, because the search depends on the clock.
- Weeks of up to 256 times.

## Install

```bash
pip install bellwise            # Python 3.11 or newer; brings the command too
```

Programs without Python are on the [releases page](https://github.com/LeonardoPizzoquero/bellwise/releases). With Rust:
`cargo install --git https://github.com/LeonardoPizzoquero/bellwise`.

## Use

```bash
bellwise info school.fet                          # the size, and rules that bellwise does not know
bellwise solve school.fet -o result.fet -s 120    # two minutes
bellwise check archive.xml                        # what the timetables in an XHSTT file break
```

`--json` prints the result and every lesson as JSON. The exit code is 0 if every mandatory rule is met and 1 if not.

```python
import bellwise

timetable = bellwise.solve("school.fet", seconds=60)
timetable.is_valid  # every mandatory rule is met
timetable.cost.optional  # what FET calls soft conflicts
for lesson in timetable.lessons:
    print(lesson.event, lesson.time, lesson.resources)
timetable.save("result.fet")
```

In Rust: [`bellwise::solve`](src/lib.rs).

### With AI agents

```bash
pip install "bellwise[mcp]"
claude mcp add bellwise -- bellwise mcp
```

The tools `describe_school` and `solve_timetable` work on files. There is also [`llms.txt`](llms.txt) and a
[skill](skills/bellwise/SKILL.md).

## How it works

1. **A greedy start** places the lessons with the fewest choices first.
2. **Simulated annealing.** Millions of small changes: another time, a swap, a chain of swaps, two stretches of a day that
   change places. Worse timetables are accepted at first and less and less later. Only what a change touches is counted
   again. Six searches run with different settings: for a fifth of the time they compete, and then all go on near the
   winner.
3. **Repair**, if a mandatory rule is still broken. The lessons in conflict leave the timetable and come back one by one,
   each pushing out those it cannot live with. A memory of who pushed out whom keeps the search from going in circles, an
   idea from Tomáš Müller's work on [university timetabling](https://www.unitime.org).
4. **Polish.** The rest of the time goes to the optional rules.

## Reproduce

```bash
python benchmarks/fet.py path/to/fet-cl path/to/examples
```

It runs both programs on examples of FET and lets FET count. The XHSTT files are on the
[site of the archive](https://www.utwente.nl/en/eemcs/dmmp/hstt/archives/XHSTT-2014/).

## License

[MIT](LICENSE). bellwise has no code of FET or KHE.
