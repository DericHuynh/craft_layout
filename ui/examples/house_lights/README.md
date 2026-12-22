# House Lights

Run a box office for one performance at Lantern Theatre. The sample starts
with 13 tickets sold across five reservations. All data is in memory. No
money changes hands, and closing the window discards the session.

From `ui/examples/house_lights`, launch the interactive desktop window with

```sh
cargo run --locked --bin desktop --features desktop
```

Use a tablet or desktop sized window. Select up to six seats. The base price
is $24 per seat, a program adds $4 per seat, and patron tickets add $10 per
seat. A $5 donation applies once per booking. Enter a guest name and press
Enter or click **Reserve seats**.

On **Guest list**, sort a column, search by guest or booking number, and
choose a row to cancel. **Release seats** confirms the refund. You can undo
the most recent cancellation until another sale uses one of those seats.
Clear a conflicting draft before restoring a booking.

## Check the view

```sh
cargo test --locked
cargo run --locked --bin demo
```

The tests cover pointer and keyboard sales, filtering, refunds, undo and
reissue. The main flow checks layout and accessibility in both light and dark
themes on tablet and desktop. The demo renders the order, receipt, guest list
and confirmation as SVGs in `target/frames/house_lights/`.

## Edit a running session

In a Linux debug build, run

```sh
cargo run --locked --bin desktop --features desktop,auto-reload
```

Choose C2 and C3, add programs and the access fund donation, and type a name.
The total is $61. Try saving these changes together in [src/lib.rs](src/lib.rs).

* Change `checked_mul(24u64)` to `checked_mul(22u64)`. The total becomes $57.
* Change `String::from(cx[draft].trim())` to `cx[draft].trim().to_uppercase()`.
  The next booking records the name in capitals.
* For `let charges`, change `rx::row()` to `rx::column()` and `gap_2()` to
  `gap_3()`. Append `.child(rx::label(Text::untranslated("Opening offer")))`
  before the semicolon.

The draft, focus and seats survive the save. Undo and save to restore the
standard price and name handling. The guest list retains the amount charged
on each sale. Changes outside the [supported expressions](../../HOT_RELOAD.md)
require a rebuild.

For an automated check, run `python3 -B verify_reload.py` on Linux. Python
copies this package to a temporary workspace under `target`, starts one live
test process and edits the copy by saving Rust files. The test waits for the
public watcher, checks the mounted controls, exercises both submission paths
and verifies the ledger. It also checks overflow, rejected edits and undo.
The extra SVGs are `before`, `mixed`, `edited_receipt` and `restored` in the
same frames directory. The ordinary test run skips this editor-driven case.

## Source guide

* [domain.rs](src/domain.rs) defines nested models, computed amounts and sample receipts.
* [lib.rs](src/lib.rs) assembles the view and shares a booking handler between Enter and click.
* [seating.rs](src/seating.rs) renders the 48-seat map.
* [ledger.rs](src/ledger.rs) shares a sorted, filtered selection between the table and booking details.
* [flows.rs](tests/flows.rs) and [live.rs](tests/live.rs) drive the application with `TestApp`.
