//! One keyed source for the windowed grid, edits and export.
use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use craft_ui::{a11y::Role, components::IconName, prelude::*, rx};
use rx::components::{
    Binding, Button, Checkbox, ColumnLayout, ColumnPin, ExportPolicy, GridEdit, GridExport,
    GridPaste, Table, TextInput,
};

#[messages]
pub enum GridMsg {
    #[text("Data grid")]
    Title,
    #[text(
        "Edit a name with Enter. Escape discards changes. Tab saves and moves to the next editor."
    )]
    Help,
    #[text("Inventory")]
    Inventory,
    #[text("Filter by code")]
    Filter,
    #[text("Code")]
    Code,
    #[text("Owner")]
    Owner,
    #[text("Location")]
    Location,
    #[text("Units")]
    Units,
    #[text("Save")]
    Save,
    #[text("Cancel")]
    Cancel,
    #[text("Enter a name.")]
    Invalid,
    #[text("Pin code")]
    Pin,
    #[text("Show location")]
    Show,
    #[text("Move location first")]
    Move,
    #[text("Save layout")]
    SaveLayout,
    #[text("Restore layout")]
    Restore,
    #[text("Layout saved")]
    Saved,
    #[text("Layout restored")]
    Restored,
    #[text("Copy CSV")]
    Copy,
    #[text(
        "Copy selected rows or all matches if none are selected. Location is private and excluded from exports."
    )]
    Policy,
    #[text("CSV copied")]
    Copied,
    #[text("Export failed")]
    Error,
    #[text("{0} selected")]
    Count(usize),
    #[text("Owner and units")]
    Paste,
    #[text("Paste a name and quantity separated by a tab for each selected row, in code order.")]
    PasteHint,
    #[text("Apply changes")]
    Apply,
    #[text("{0} rows updated")]
    Applied(usize),
    #[text("Check names, quantities and selected rows. No changes were saved.")]
    Rejected,
}
use GridMsg as M;
fn formatted(value: &str) -> Text {
    craft_ui::strings::KitMessage::Formatted(value.into()).into()
}

#[derive(Clone, PartialEq)]
struct Inventory {
    code: &'static str,
    owner: String,
    location: &'static str,
    units: u32,
}

#[view]
pub fn page(cx: &mut rx::Ui) {
    use crate::ui::rx::{caption, card, card_title, heading};
    let source = cx.keyed::<usize, Inventory>();
    for (id, (code, owner, location, units)) in [
        ("AF-32", "Ana", "MEX", 42),
        ("BC-21", "Maya", "CAI", 26),
        ("CE-45", "Ren", "KIX", 34),
        ("DF-72", "Kai", "NRT", 81),
        ("EK-52", "Lina", "MAD", 58),
        ("FA-11", "Nora", "DXB", 16),
    ]
    .into_iter()
    .enumerate()
    {
        cx.insert(
            source,
            id,
            Inventory {
                code,
                owner: owner.into(),
                location,
                units,
            },
        );
    }
    let query = cx.input(String::new());
    let shown = cx.filter(source, move |cx, item| {
        item.code.contains(&cx[query].to_ascii_uppercase())
    });
    let selected = cx.input(Vec::<usize>::new());
    let sort = cx.input(None);
    let mut defaults = ColumnLayout::new(["code", "owner", "location", "units"]);
    defaults.pin("code", ColumnPin::Start);
    let layout = cx.input(defaults);
    let saved = cx.input(None::<String>);
    let status = cx.input(None::<M>);
    // A resize updates preferences without rebuilding the focused table.
    let revision = cx.input(0u32);
    let controls = rx::row()
        .flex_wrap()
        .gap_3()
        .items_center()
        .child(
            Checkbox::new(Binding::split(
                move |cx| cx[layout].pinned("code") == ColumnPin::Start,
                move |cx, pin| {
                    cx[layout].pin(
                        "code",
                        if pin {
                            ColumnPin::Start
                        } else {
                            ColumnPin::Free
                        },
                    );
                    cx[revision] += 1;
                },
            ))
            .label(M::Pin),
        )
        .child(
            Checkbox::new(Binding::split(
                move |cx| cx[layout].visible("location"),
                move |cx, visible| {
                    cx[layout].set_visible("location", visible);
                    cx[revision] += 1;
                },
            ))
            .label(M::Show),
        )
        .child(Button::new(M::Move).ghost().on_click(move |cx| {
            cx[layout].set_visible("location", true);
            cx[layout].move_to("location", 0);
            cx[revision] += 1;
        }));
    let table = rx::dynamic(
        move |cx| cx[revision],
        move |cx, _| {
            let edit = GridEdit::new(M::Save, M::Cancel)
                .display_with(formatted)
                .validate(|owner| {
                    if owner.trim().is_empty() {
                        Err(M::Invalid.into())
                    } else {
                        Ok(())
                    }
                });
            Table::new(shown)
                .label(M::Inventory)
                .checked(selected)
                .sort(sort)
                .column_layout(cx[layout].clone())
                .on_width_change(move |cx, id, width| cx[layout].resize(id, width))
                .row_label(|_, row| formatted(row.code))
                .column(|c| {
                    c.text(M::Code, |_, row| formatted(row.code))
                        .key("code")
                        .width(px(106.0))
                        .row_header()
                        .sort_by_key(|row| row.code)
                        .width_range(px(84.0), px(200.0))
                })
                .column(|c| {
                    c.editable(
                        M::Owner,
                        edit,
                        |row| row.owner.clone(),
                        |row, v| row.owner = v,
                    )
                    .key("owner")
                    .width(px(122.0))
                    .flex(1.0)
                    .width_range(px(108.0), px(360.0))
                })
                .column(|c| {
                    c.text(M::Location, |_, row| formatted(row.location))
                        .key("location")
                        .width(px(148.0))
                        .flex(1.0)
                })
                .column(|c| {
                    c.text(M::Units, |_, row| formatted(&row.units.to_string()))
                        .key("units")
                        .sort_by_key(|row| row.units)
                        .align(craft_ui::style::Align::End)
                        .width(px(122.0))
                })
                .into()
        },
    );
    let paste = cx.input(String::new());
    let apply = Button::new(M::Apply)
        .icon(IconName::Check)
        .primary()
        .disabled(move |cx| cx[selected].is_empty() || cx[paste].is_empty())
        .on_click(move |cx| {
            let mut targets = cx[selected].clone();
            targets.sort_unstable();
            let input = cx[paste].clone();
            if input.lines().count() != targets.len() {
                cx[status] = Some(M::Rejected);
                return;
            }
            let limits = GridPaste {
                max_bytes: 1024,
                max_rows: 6,
                max_columns: 2,
            };
            let result = limits.apply(
                cx,
                source,
                &targets,
                &input,
                |_, column| match column {
                    0 | 1 => Decision::Allowed,
                    _ => Decision::Denied,
                },
                |draft, fields| {
                    let [owner, units] = fields else {
                        return Err(M::Rejected.into());
                    };
                    if owner.trim().is_empty() {
                        return Err(M::Invalid.into());
                    }
                    draft.owner = owner.trim().into();
                    draft.units = units.trim().parse().map_err(|_| Text::from(M::Rejected))?;
                    Ok(())
                },
            );
            cx[status] = Some(match result {
                Ok(n) => {
                    cx[paste].clear();
                    M::Applied(n)
                }
                Err(_) => M::Rejected,
            });
        });
    let tools = rx::row()
        .flex_wrap()
        .gap_2()
        .child(Button::new(M::SaveLayout).outline().on_click(move |cx| {
            cx[saved] = Some(cx[layout].encode());
            cx[status] = Some(M::Saved);
        }))
        .child(
            Button::new(M::Restore)
                .outline()
                .disabled(move |cx| cx[saved].is_none())
                .on_click(move |cx| {
                    if let Some(restored) = cx[saved].as_deref().and_then(ColumnLayout::decode) {
                        cx[layout] = restored;
                        cx[revision] += 1;
                        cx[status] = Some(M::Restored);
                    }
                }),
        )
        .child(Button::new(M::Copy).icon(IconName::Copy).primary().on_click(move |cx| {
            let schema = GridExport::<Inventory>::new()
                .field("code", M::Code, |row| row.code.into())
                .field("owner", M::Owner, |row| row.owner.clone())
                .field("location", M::Location, |row| row.location.into())
                .field("units", M::Units, |row| row.units.to_string());
            let keys = (!cx[selected].is_empty()).then_some(cx[selected].as_slice());
            let result = schema.csv(cx, shown, keys, ExportPolicy::Loaded, |id| match id {
                "code" | "owner" | "units" => Decision::Allowed,
                _ => Decision::Denied,
            });
            cx[status] = Some(match result {
                Ok(csv) => {
                    craft_ui::platform::copy(&csv);
                    M::Copied
                }
                Err(_) => M::Error,
            });
        }));
    rx::column()
        .gap_6()
        .child(heading(M::Title, M::Help))
        .child(
            card()
                .child(
                    card_title(
                        M::Inventory,
                        caption(rx::text(move |cx| M::Count(cx[selected].len())))
                            .tabular_nums()
                            .font_medium()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(colors().muted),
                    ).flex_wrap(),
                )
                .child(
                    rx::row()
                        .items_center()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            rx::div().min_w_0().flex_basis(px(240.0)).grow(1.0).child(
                                TextInput::new(query)
                                    .prefix(rx::icon(IconName::Search).size_4().text_color(colors().muted_foreground))
                                    .label(M::Filter)
                                    .placeholder(M::Filter),
                            ),
                        )
                        .child(controls),
                )
                .child(
                    rx::div()
                        .w_full()
                        .min_w_0()
                        .h(px(282.0))
                        .rounded_lg()
                        .border_1()
                        .border_color(Sides::ALL, colors().border)
                        .tabular_nums()
                        .overflow_hidden()
                        .child(table),
                )
                .child(tools)
                .child(caption(rx::label(M::Policy))),
        )
        .child(
            card()
                .child(card_title(M::Paste, rx::div()))
                .child(caption(rx::label(M::PasteHint)))
                .child(
                    TextInput::new(paste)
                        .multiline(2)
                        .label(M::Paste)
                        .placeholder(M::Paste),
                )
                .child(rx::row().child(apply))
                .child(
                    rx::div()
                        .role(Role::Status)
                        .live()
                        .text_sm()
                        .child(rx::text(move |cx| {
                            cx[status].clone().map(Text::from).unwrap_or_default()
                        })),
                ),
        )
}
