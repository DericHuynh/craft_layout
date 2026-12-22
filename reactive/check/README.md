# cargo craft

`cargo craft <check|build|test|clippy|..> [cargo args]` runs Cargo and adds
Craft-specific help to Rust borrow errors involving `craft_planes` and
`craft_ui`. It preserves Cargo's exit status and supports both terminal
and JSON diagnostics.

For example, borrowing two settings through the same context produces
this error and hint.

```text
error[E0499]: cannot borrow `*cx` as mutable more than once at a time
 --> src/bin/two_fields.rs:9:18
  |
8 |     let a = &mut cx[settings.enabled];
  |                  -- first mutable borrow occurs here
9 |     let b = &mut cx[settings.volume];
  |                  ^^ second mutable borrow occurs here
...
  = help: craft: `cx[..]` borrows all of `cx`, so two fields can't be held mutably at once this way. Use `let mut fields = cx.fields(settings);` and access `*fields.enabled` and `*fields.volume`
```

| Rust error | Suggested fix |
|---|---|
| E0499, two mutable borrows of `cx[..]` | Write sequentially in `cx.transaction`, or borrow one model's fields with `cx.fields(model)` |
| E0502, overlapping reads and writes | Copy or clone the value before writing |
| E0596, mutation inside a read-only rule | Write in an effect's apply callback or a handler |
| E0594, assignment to `cx[derived]` | Write the inputs or use `cx.writable` |
| Lifetime may not live long enough, a handler kept in a `let` | Name its scope, `\|cx: &mut Ui<'b>\|`, or build the view in a `#[view]` function, where a plain `Ui` directly in the body means that. In a row or branch, move the cell and the handler into a `#[view]` function of their own |
| Lifetime may not live long enough, a table cell using the page's cells | Build it with `c.cell(name, move \|TableCell { cx, entry, row }\| ..)` instead of `view` |
| E0521, handle escaping a `fresh` root or child scope | Keep the value or create the handle in the outer scope |

`craft_planes::fresh` gives each root and child scope its own lifetime.
`craft_planes::root` uses runtime checks. The lifetime diagnostics use
`fresh` in both fixtures.

The checker identifies a context from a closure's callee, a type annotation
(`Cx`, `Ctx`, `Ui` or `Sub`), or the handle types reported by rustc.
Standard iterator methods such as `map` need a context annotation or a
parameter named `cx`.

## Install

```sh
cargo install --path reactive/check
```

## rust-analyzer

With `--message-format=json`, the checker adds the help to Cargo's JSON
diagnostics so the editor can display it.

```json
{
  "rust-analyzer.check.overrideCommand": ["cargo", "craft", "check", "--workspace", "--all-targets", "--message-format=json"]
}
```

## Tests

Run `cargo test --manifest-path reactive/check/Cargo.toml` from the repository
root. The fixture suite checks every intentionally failing binary, verifies
the terminal and JSON hints, and checks ordinary `Vec` errors receive no
Craft hint. The method inventory test checks `src/methods.rs` against
`reactive/planes/src` and `ui/src`.
