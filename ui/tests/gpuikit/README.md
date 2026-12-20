# GPUI-Kit test ledger

Every test in GPUI-Kit (`gpuikit/src`, commit 03006cf) has a line in one of
the `*.ledger` files here, tab-separated:

    <gpuikit file>::<test name>	ported	<tests file>::<test fn>
    <gpuikit file>::<test name>	n/a	<why it does not apply here>
    <gpuikit file>::<test name>	gap	<the behavior craft_ui lacks>
    <gpuikit file>::<test name>	todo

`ported` keeps GPUI-Kit's test name where it can, so the two can be read side
by side. `tests/gpuikit_ledger.rs` checks that every `ported` line names a
test that exists, and counts the `gap` and `todo` lines, which only go down.
