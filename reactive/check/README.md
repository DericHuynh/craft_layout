# cargo craft

`cargo craft <check|build|test|clippy|..> [cargo args]` runs the cargo command
and adds a `help: craft: ..` line to the borrow errors on craft_reactive and
craft_ui contexts and handles. rustc words those errors in its own terms
(`cannot borrow `*cx` as mutable more than once at a time`), and no library
can reword them.

```
error[E0499]: cannot borrow `*cx` as mutable more than once at a time
 --> src/bin/two_fields.rs:8:18
  |
7 |     let a = &mut cx[settings.enabled];
  |                  -- first mutable borrow occurs here
8 |     let b = &mut cx[settings.volume];
  |                  ^^ second mutable borrow occurs here
9 |     *a = *b > 0.0;
  |     ------------- first borrow later used here
  |
  = help: craft: `cx[..]` borrows all of `cx`, so two fields can't be held mutably at once this way; for fields of one model use `cx.write_fields(settings, |mut f| { *f.enabled = ..; *f.volume = ..; })` ..
```

| rustc error | the note |
|---|---|
| E0499, two `cx[..]` held mutably | write one then the other, `cx.transaction`; `cx.write_fields` for fields of one model |
| E0502, a `cx[..]` read or write still in use | copy the value out first |
| E0502, `cx` used inside `write_fields` | read what the closure needs before the call |
| E0596, a write in a rule | rules only read; write in an effect's apply or a handler |
| E0594, `cx[derived] = ..` | derived values are computed; write their inputs, or use `cx.writable` |
| E0521, a handle escaping its root or scope | keep the value, or make the handle outside |

An error gets a note only when the indexed name is a craft context: a closure
parameter of a method that hands one (`src/methods.rs`), or a parameter typed
`Cx`, `Ctx`, `Ui`, `Sub` or `Scoped`. A `Vec` indexed the same way gets none.

## Install

```
cargo install --path reactive/check
```

## rust-analyzer

With `--message-format=json` it passes cargo's JSON through, the notes added,
so the editor shows them:

```json
"rust-analyzer.check.overrideCommand": ["cargo", "craft", "check", "--workspace", "--all-targets", "--message-format=json"]
```

## Tests

`cargo test` here: `tests/fixture.rs` checks every mistake in `fixture/` (one
binary each, failing to compile on purpose) gets its note and the plain `Vec`
errors none; `tests/context_methods.rs` keeps `src/methods.rs` equal to the
methods in `reactive/src` and `ui/src` that hand a closure a context.
