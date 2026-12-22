# Craft handoff

This snapshot includes the accumulated framework, IDE, accessibility, gallery, developer experience, and automatic reload changes. The checkout was already on main, and the local editor and scoped DX branch tips were already ancestors of main. This commit captures the working tree, including the agents' gallery changes.

## House Lights

The returning reviewer rated House Lights 8.8/10, up from 8.3/10 for Studio Queue. The new app exercises nested models, computed fields, filtered selection, typed interaction tests, and automatic source edits. The app README includes launch and replay commands. A desktop wgpu run changed the price and layout while a draft retained its seats and focus. The completed sale retained its recorded price after undo. The eight-stage source-edit test passed separately from the desktop run and confirmed that syntax errors and unsupported capture changes preserve the last published generation.

The earlier feedback has regression coverage for role and value queries, diagnostics that point to the test call site, explicit select widths, and sharing a filtered collection with a detail panel. The shared table now paints selection independently from the keyboard cursor, with a regression covering pinned cells and the focus outline. The box office also distinguishes sold seats from the six-seat limit and clears refund confirmation when leaving the selected reservation.

## Gallery review

Three agents reviewed dates, choice controls, and tables. They reached their usage limits before completing final verification. Their code and regression cases are included.

| Area | Findings and changes |
| --- | --- |
| Calendar and date picker | Review the Disabled and Required settings across single and range modes, the selected date and reset in aligned calendars, and direct keyboard focus on a neighboring month's day. |
| Time field | Check zero-padded hours and 12-hour period entry. |
| Combobox and Select | Check Escape followed by typing with an unchanged match set, and prevent clearing a disabled Select. |
| Table | Check the header checkbox when filters leave only disabled rows or no rows, and apply Search and Empty consistently to the reorderable example. The suggested invoice code snippet and footer cleanup remains a follow-up. |
| Stepper | Check the inspector slider after Next and Previous, preserve the form while unrelated inspector controls change, and require a new valid submission after editing a completed form. |

The earlier House Lights verification passed seven interaction cases, Clippy with warnings denied for the sample, and repeated watcher runs. The UI batch run before the gallery review passed 243 tests, including grid, collection tree, Studio Queue, selection lookup, and the UI library suite. Those runs precede the final gallery edits. Older runs of the full gallery also precede these edits.

From `ui/gallery`, run `cargo test --locked --test cases` for the story scripts at phone and desktop sizes and `cargo test --locked --test component_tests` for the full catalog replay. From `ui`, rerun the calendar, time field, combobox and grid regressions. The new story scripts target risky interaction sequences. They cover a sample of combinations.
