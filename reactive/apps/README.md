# Programs on craft_planes alone

Command-line programs built on the reactive engine with no UI framework.
Each is its own Cargo workspace; `craft_planes` is the only dependency.
What building them showed about the engine is in the
[review](../../reports/2026-12-22-planes-core-review.md).

## sheet

A spreadsheet. A formula is a rule, a cell a member of one recursive
family, and an edit evaluates only the formulas it reaches.

```
$ cd sheet && cargo run --release -- examples/budget.csv
show                          the sheet
B5 = 5000; C5 = 3             two edits made as one
D5 = =B5*C5                   a formula
fill E2 E3:E6                 copy it down, references moving with it
watch D9                      report D9 whenever it changes
why D9                        what its value comes from
undo                          and redo, save, export, help
```

`-e COMMANDS` runs commands instead of reading them. Files are CSV with the
formulas as text. Circular formulas show `#CYCLE!` until the cycle ends.

- `src/sheet.rs`: the engine. `src/formula.rs`: the language.
- `cargo test --release`: random edits, undo and parallel settling against
  an evaluator that starts over each time. `SEEDS=4000` runs more.
- `cargo run --release --example bench`: large sheets against evaluating
  every formula.

## pulse

A monitor for request logs. It keeps error rates, latency percentiles and
the slowest routes of each service over a sliding window, and runs a command
when a service starts failing, slows down, goes silent or recovers. A command
that fails is tried again, waiting longer each time.

```
$ cd pulse
$ cargo run --release --example make_log -- 200 > /tmp/log.txt
$ cargo run --release -- /tmp/log.txt
$ cargo run --release -- --follow --notify 'mail -s "$PULSE_SERVICE is $PULSE_HEALTH" ops' /var/log/app.log
```

A line is `ts=1734840000.25 svc=api route=/cart status=200 ms=41`. Limits come
from `--set errors=0.02` or a `--limits` file, read again when it changes.

- `src/monitor.rs`: the graph, a scope per service.
- `cargo test --release`: every step against a count of the whole window, and
  a heap that does not grow over 980,000 requests.
- A forgotten service leaves about 16 KB behind in the engine
  (finding 1 of the review). It matters if service names are not a small set.

## findings

`cd findings && cargo run --release` measures each defect the review reports.
Run it again after a fix.
