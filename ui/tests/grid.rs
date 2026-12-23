use craft_ui::{
    a11y::Role,
    app::Harness,
    events::{Key, Modifiers},
    prelude::*,
    rx::{
        self,
        collection::FocusMode,
        components::{
            Button, ColumnLayout, ColumnPin, ExportError, ExportPolicy, GridEdit, GridExport,
            SortOrder, Table,
        },
    },
};

fn t(s: &'static str) -> Text {
    Text::untranslated(s)
}

#[test]
fn column_preferences_roundtrip_unicode_and_reject_corruption() {
    let mut layout = ColumnLayout::new(["z", "名:前;\n", "price", "price"]);
    layout.pin("price", ColumnPin::End);
    layout.move_to("名:前;\n", 0);
    layout.set_visible("z", false);
    layout.resize("price", 87.25);
    layout.resize("price", f32::NAN);
    assert_eq!(layout.width("price"), Some(87.25));
    assert!(layout.visible("new"));
    assert_eq!(layout.ids().collect::<Vec<_>>(), ["名:前;\n", "z", "price"]);
    assert_eq!(ColumnLayout::decode(&layout.encode()), Some(layout));
    for bad in [
        "",
        "grid2;",
        "grid1;1:名s00;",
        "grid1;1:zf00;1:zs00;",
        "grid1;1:zf02139095040;",
    ] {
        assert_eq!(ColumnLayout::decode(bad), None);
    }
}

#[test]
fn export_follows_the_filtered_model_and_never_reads_denied_columns() {
    let _app = Harness::rx(160.0, 100.0, |cx| {
        let source = cx.keyed::<u16, String>();
        for k in 0..1000 {
            cx.insert(source, k, k.to_string());
        }
        cx.insert(source, 998, String::from("skip"));
        cx.insert(source, 999, String::from(" =1,\n\"two\""));
        let shown = cx.filter(source, |_, name| name != "skip");
        let schema = GridExport::<String>::new()
            .field("name", t("Name"), |v| v.clone())
            .field("private", t("Secret"), |_| {
                panic!("unauthorized accessor ran")
            });
        let permitted = |id: &str| {
            if id == "name" {
                Decision::Allowed
            } else {
                Decision::Denied
            }
        };
        let csv = schema
            .csv(
                cx,
                shown,
                Some(&[999, 998, 2, 999]),
                ExportPolicy::Require(2),
                permitted,
            )
            .unwrap();
        assert_eq!(csv, "\"Name\"\r\n\"2\"\r\n\"' =1,\n\"\"two\"\"\"\r\n");
        assert_eq!(
            schema.csv(cx, shown, None, ExportPolicy::Require(1001), permitted),
            Err(ExportError::Incomplete {
                expected: 1001,
                loaded: 999
            })
        );
        assert_eq!(
            schema.csv(cx, shown, None, ExportPolicy::Loaded, |_| Decision::Pending),
            Err(ExportError::NoFields)
        );
        assert_eq!(
            schema
                .csv(cx, shown, Some(&[]), ExportPolicy::Loaded, permitted)
                .unwrap(),
            "\"Name\"\r\n"
        );
        rx::div().into()
    });
}

#[test]
fn layout_keeps_declared_sort_indices_after_hiding_and_reordering() {
    let mut app = Harness::rx(420.0, 220.0, |cx| {
        let rows = cx.keyed::<u8, (&str, &str)>();
        cx.insert(rows, 1, ("Zoo", "A"));
        cx.insert(rows, 2, ("Ant", "B"));
        let mut layout = ColumnLayout::new(["code", "hidden", "name"]);
        layout.move_to("name", 0);
        layout.set_visible("hidden", false);
        layout.resize("name", 72.0);
        let sort = cx.input(Some((2, SortOrder::Ascending)));
        Table::new(rows)
            .label(t("Stock"))
            .column(|c| {
                c.text(t("Code"), |_, r| Text::data(r.1))
                    .key("code")
                    .sort_by_key(|r| r.1)
            })
            .column(|c| {
                c.text(t("Hidden"), |_, _| Text::data("secret"))
                    .key("hidden")
            })
            .column(|c| {
                c.text(t("Name"), |_, r| Text::data(r.0))
                    .key("name")
                    .sort_by_key(|r| r.0)
            })
            .row_label(|_, r| Text::data(r.0))
            .column_layout(layout)
            .sort(sort)
            .into()
    });
    let tree = app.accessibility();
    let headers = tree
        .iter()
        .filter(|n| n.role == Role::ColumnHeader)
        .collect::<Vec<_>>();
    assert_eq!(headers.len(), 2);
    assert_eq!(
        (headers[0].name.as_str(), headers[0].structure.col_index),
        ("Name", Some(1))
    );
    assert_eq!(
        (headers[1].name.as_str(), headers[1].structure.col_index),
        ("Code", Some(2))
    );
    assert!(app.bounds(Role::Row.labeled("Ant")).y < app.bounds(Role::Row.labeled("Zoo")).y);
    assert!((app.bounds(Role::ColumnHeader.labeled("Name")).width - 72.0).abs() < 0.1);
    app.click(Role::ColumnHeader.labeled("Code"));
    assert!(app.bounds(Role::Row.labeled("Ant")).y > app.bounds(Role::Row.labeled("Zoo")).y);
}

#[test]
fn pinned_edges_follow_reading_direction_and_keyboard_scroll() {
    for rtl in [false, true] {
        let mut app = Harness::rx(310.0, 240.0, move |cx| {
            let rows = cx.keyed::<u8, u8>();
            cx.insert(rows, 1, 1);
            let mut layout = ColumnLayout::new(["one", "two", "three", "four"]);
            layout.pin("one", ColumnPin::Start);
            layout.pin("four", ColumnPin::End);
            let mut table = Table::new(rows)
                .label(t("Stock"))
                .column_layout(layout)
                .rtl(rtl)
                .focus_mode(FocusMode::Cell);
            for (id, width) in [
                ("one", 70.0),
                ("two", 150.0),
                ("three", 150.0),
                ("four", 70.0),
            ] {
                table = table.column(|c| {
                    c.text(t(id), move |_, _| Text::data(id))
                        .key(id)
                        .width(px(width))
                });
            }
            rx::column()
                .child(Button::new(t("Before")))
                .child(rx::div().h(px(150.0)).child(table))
                .into()
        });
        let next = if rtl { Key::Left } else { Key::Right };
        app.click("@Before").press(Key::Tab);
        for i in 0..=2 {
            if i != 0 {
                app.press(next);
            }
            let start = app.bounds(Role::ColumnHeader.labeled("one"));
            let end = app.bounds(Role::ColumnHeader.labeled("four"));
            assert!(
                (start.x - if rtl { 240.0 } else { 0.0 }).abs() < 1.0,
                "rtl {rtl} step {i} start {start:?}"
            );
            assert!(
                (end.x - if rtl { 0.0 } else { 240.0 }).abs() < 1.0,
                "rtl {rtl} step {i} end {end:?}"
            );
        }
        let third = app.bounds(Role::ColumnHeader.labeled("three"));
        assert!(
            third.x >= 69.0 && third.right() <= 241.0,
            "rtl {rtl} third {third:?}"
        );
    }
}

/// The border takes room beside the columns: pinned at the end is inside
/// it, and so is where the columns start.
#[test]
fn pinned_columns_lie_inside_the_tables_border() {
    for rtl in [false, true] {
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let rows = cx.keyed::<u8, u8>();
            cx.insert(rows, 1, 1);
            let mut layout = ColumnLayout::new(["one", "two", "three"]);
            layout.pin("three", ColumnPin::End);
            ["one", "two", "three"]
                .into_iter()
                .fold(Table::new(rows).column_layout(layout).rtl(rtl).border_2(), |table, id| {
                    table.column(|c| c.text(t(id), move |_, _| Text::data(id)).key(id).width(px(150.0)))
                })
                .into()
        });
        let (start, end) = (app.bounds(Role::ColumnHeader.labeled("one")), app.bounds(Role::ColumnHeader.labeled("three")));
        let edges = if rtl { (300.0 - start.right(), end.x) } else { (start.x, 300.0 - end.right()) };
        assert_eq!(edges, (2.0, 2.0), "rtl {rtl}");
        // The same once a column is dragged wider.
        app.drag_by(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle), (if rtl { -30.0 } else { 30.0 }, 0.0));
        let (start, end) = (app.bounds(Role::ColumnHeader.labeled("one")), app.bounds(Role::ColumnHeader.labeled("three")));
        assert_eq!(start.width, 180.0, "rtl {rtl}");
        let edges = if rtl { (300.0 - start.right(), end.x) } else { (start.x, 300.0 - end.right()) };
        assert_eq!(edges, (2.0, 2.0), "rtl {rtl}, resized");
    }
}

/// The edge a drag moves is the one under the pointer: the column's end,
/// at its left where the table is laid out right to left.
#[test]
fn a_heading_is_dragged_by_its_end() {
    for rtl in [false, true] {
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let rows = cx.keyed::<u8, u8>();
            cx.insert(rows, 1, 1);
            ["one", "two"]
                .into_iter()
                .fold(Table::new(rows).rtl(rtl), |table, id| {
                    table.column(|c| c.text(t(id), move |_, _| Text::data(id)).width(px(100.0)))
                })
                .into()
        });
        let end = |app: &Harness| {
            let one = app.bounds(Role::ColumnHeader.labeled("one"));
            if rtl { one.x } else { one.right() }
        };
        let grip = app.bounds(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle));
        assert!((grip.center().0 - end(&app)).abs() < 20.0, "rtl {rtl}: {grip:?}");
        let (before, by) = (end(&app), if rtl { -30.0 } else { 30.0 });
        app.drag_by(Role::Separator.named(craft_ui::strings::KitMessage::ResizeHandle), (by, 0.0));
        assert_eq!(end(&app), before + by, "rtl {rtl}");
    }
}

fn editable() -> Harness {
    Harness::rx(480.0, 440.0, |cx| {
        let rows = cx.keyed::<u8, String>();
        for (k, name) in [(1, "Ana"), (2, "Locked"), (3, "Ren")] {
            cx.insert(rows, k, name.into());
        }
        let edit = GridEdit::new(t("Save"), t("Cancel")).validate(|s| {
            if s.trim().is_empty() {
                Err(t("Enter a name"))
            } else {
                Ok(())
            }
        });
        let table = Table::new(rows)
            .label(t("Team"))
            .disabled(|_, k| *k == 2)
            .column(|c| {
                c.editable(t("Name"), edit, |v| v.clone(), |v, name| *v = name)
                    .width(px(300.0))
            });
        rx::column()
            .child(Button::new(t("Before")))
            .child(rx::div().h(px(320.0)).child(table))
            .child(Button::new(t("After")))
            .into()
    })
}

#[test]
fn editable_tab_commits_and_skips_disabled_rows_in_both_directions() {
    let mut app = editable();
    assert!(app.exists(Role::Grid.labeled("Team")));
    app.click("@Before").press(Key::Tab).press(Key::Enter);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.role == Role::TextInput)
    );
    app.press(Key::End).type_text("bel").press(Key::Tab);
    assert!(app.exists(Role::Button.labeled("Anabel")));
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Ren")
    );
    app.press_with(
        Key::Tab,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Anabel")
    );
}

#[test]
fn invalid_cells_keep_focus_and_escape_restores_the_original_value() {
    let mut app = editable();
    app.click(Role::Button.labeled("Ana"))
        .press_with(Key::Char('a'), Modifiers::primary())
        .press(Key::Backspace)
        .press(Key::Tab);
    assert!(app.accessibility().iter().any(|n| n.focused && n.invalid));
    assert!(app.texts().iter().any(|s| s.contains("Enter a name")));
    app.press(Key::Escape);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Ana")
    );
    app.press(Key::Enter)
        .press(Key::End)
        .type_text("!")
        .press(Key::Enter);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Ana!")
    );
}

#[test]
fn keyboard_resize_reports_the_logical_column_after_reordering() {
    use std::{cell::RefCell, rc::Rc};
    for rtl in [false, true] {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let observer = changes.clone();
        let mut app = Harness::rx(300.0, 200.0, move |cx| {
            let rows = cx.keyed::<u8, u8>();
            cx.insert(rows, 0, 1);
            let table = Table::new(rows)
                .label(t("Inventory"))
                .column_layout(ColumnLayout::new(["second", "first"]))
                .rtl(rtl)
                .focus_mode(FocusMode::Cell)
                .on_width_change(move |_, id, px| observer.borrow_mut().push((id.to_string(), px)))
                .column(|c| {
                    c.text(t("First"), |_, _| Text::data("A"))
                        .key("first")
                        .width(px(90.0))
                })
                .column(|c| {
                    c.text(t("Second"), |_, _| Text::data("B"))
                        .key("second")
                        .width(px(110.0))
                        .width_range(px(90.0), px(135.0))
                });
            rx::column()
                .child(Button::new(t("Before")))
                .child(rx::div().h(px(125.0)).child(table))
                .into()
        });
        app.click("@Before")
            .press(Key::Tab)
            .press(Key::Up)
            .press(Key::F(2))
            .press(if rtl { Key::Left } else { Key::Right })
            .press(Key::End)
            .press(Key::Escape);
        assert_eq!(
            &*changes.borrow(),
            &[("second".to_string(), 111.0), ("second".to_string(), 135.0)]
        );
        assert!(
            app.accessibility()
                .iter()
                .any(|n| n.focused && n.name == "Inventory")
        );
    }
}

#[test]
fn tab_crosses_read_only_cells_and_leaves_the_last_editor() {
    let mut app = Harness::rx(600.0, 260.0, |cx| {
        let rows = cx.keyed::<u8, (String, String)>();
        cx.insert(rows, 1, ("Ana".into(), "Ren".into()));
        let edit = || GridEdit::new(t("Save"), t("Cancel"));
        let table = Table::new(rows)
            .label(t("Team"))
            .column(|c| {
                c.editable(t("Name"), edit(), |v| v.0.clone(), |v, name| v.0 = name)
                    .width(px(225.0))
            })
            .column(|c| {
                c.text(t("Team"), |_, _| Text::data("East"))
                    .width(px(100.0))
            })
            .column(|c| {
                c.editable(t("Lead"), edit(), |v| v.1.clone(), |v, name| v.1 = name)
                    .width(px(225.0))
            });
        rx::column()
            .child(rx::div().h(px(190.0)).child(table))
            .child(Button::new(t("After")))
            .into()
    });
    app.click(Role::Button.labeled("Ana")).press(Key::Tab);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Ren")
    );
    app.press(Key::Enter).press(Key::Tab);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "After")
    );
}

#[test]
fn clicking_an_editor_preserves_the_existing_export_selection() {
    let mut app = Harness::rx(420.0, 320.0, |cx| {
        let rows = cx.keyed::<u8, String>();
        cx.insert(rows, 1, "Ana".into());
        cx.insert(rows, 2, "Maya".into());
        let checked = cx.input(vec![2u8]);
        let grid = Table::new(rows)
            .label(t("Team"))
            .checked(checked)
            .column(|c| {
                c.editable(
                    t("Owner"),
                    GridEdit::new(t("Save"), t("Cancel")),
                    |v| v.clone(),
                    |v, owner| *v = owner,
                )
                .width(px(290.0))
            });
        rx::column()
            .child(rx::div().h(px(230.0)).child(grid))
            .child(rx::text(move |cx| Text::data(format!("{:?}", cx[checked]))))
            .into()
    });
    app.click(Role::Button.labeled("Ana"))
        .press(Key::End)
        .type_text("!")
        .press(Key::Enter);
    assert!(app.exists(Role::Button.labeled("Ana!")));
    assert!(app.texts().iter().any(|s| s == "[2]"));
}

#[test]
fn paste_stages_rows_in_target_order_and_commits_only_after_every_validation() {
    use rx::components::{GridPaste, GridPasteError};
    let _app = Harness::rx(100.0, 100.0, |cx| {
        let rows = cx.keyed::<u8, (String, u32)>();
        cx.insert(rows, 1, ("Ana".into(), 42));
        cx.insert(rows, 2, ("Ren".into(), 15));
        let limits = GridPaste {
            max_bytes: 64,
            max_rows: 2,
            max_columns: 2,
        };
        let edit = |row: &mut (String, u32), fields: &[&str]| {
            let [name, number] = fields else {
                return Err(t("Missing units"));
            };
            row.0 = (*name).into();
            row.1 = number.parse().map_err(|_| t("Bad quantity"))?;
            Ok(())
        };
        let allowed = |_: &u8, _: usize| Decision::Allowed;
        assert!(matches!(
            limits.apply(cx, rows, &[2, 1], "Fay\t7\nZoe\tbad", allowed, edit),
            Err(GridPasteError::Invalid { row: 1, .. })
        ));
        assert_eq!(cx.get(rows, &1).unwrap(), &("Ana".into(), 42));
        assert_eq!(cx.get(rows, &2).unwrap(), &("Ren".into(), 15));
        assert_eq!(
            limits.apply(cx, rows, &[2, 1], "Fay\t7\r\nZoe\t19\r\n", allowed, edit),
            Ok(2)
        );
        assert_eq!(cx.get(rows, &1).unwrap(), &("Zoe".into(), 19));
        assert_eq!(cx.get(rows, &2).unwrap(), &("Fay".into(), 7));
        assert_eq!(limits.apply(cx, rows, &[1], "Jo\t22", allowed, edit), Ok(1));
        assert_eq!(cx.get(rows, &1).unwrap(), &("Jo".into(), 22));
        rx::div().into()
    });
}

#[test]
fn paste_rejects_incomplete_unauthorized_or_oversized_batches_before_writing() {
    use rx::components::{GridPaste, GridPasteError as Error};
    let _app = Harness::rx(100.0, 100.0, |cx| {
        let rows = cx.keyed::<u8, usize>();
        cx.insert(rows, 1, 3);
        cx.insert(rows, 2, 7);
        let limits = GridPaste {
            max_bytes: 12,
            max_rows: 2,
            max_columns: 2,
        };
        for (input, keys, error) in [
            ("a\tb\tc", vec![1], Error::Limit),
            ("a\nb\nc", vec![1, 2], Error::Limit),
            ("1234567890123", vec![1], Error::Limit),
            ("a\tb\nc", vec![1, 2], Error::Shape),
            ("a\nb", vec![1], Error::Target),
            ("a\nb", vec![1, 3], Error::Target),
            ("a\nb", vec![1, 1], Error::Target),
        ] {
            assert_eq!(
                limits.apply(
                    cx,
                    rows,
                    &keys,
                    input,
                    |_, _| Decision::Allowed,
                    |v, _| {
                        *v = 0;
                        Ok(())
                    }
                ),
                Err(error)
            );
        }
        for denied in [Decision::Denied, Decision::Pending, Decision::Unavailable] {
            assert_eq!(
                limits.apply(
                    cx,
                    rows,
                    &[1, 2],
                    "a\tb\nc\td",
                    |&k, col| if k == 2 && col == 1 {
                        denied
                    } else {
                        Decision::Allowed
                    },
                    |_, _| panic!("authorization must precede validation")
                ),
                Err(Error::Denied)
            );
        }
        assert_eq!(cx.get(rows, &1), Some(&3));
        assert_eq!(cx.get(rows, &2), Some(&7));
        rx::div().into()
    });
}

#[test]
fn grid_is_one_tab_stop_but_inner_controls_remain_exposed_and_keyboard_operable() {
    use craft_ui::a11y::audit;
    let mut app = Harness::rx(500.0, 290.0, |cx| {
        let rows = cx.keyed::<u8, String>();
        cx.insert(rows, 1, "Ana".into());
        let checked = cx.input(Vec::<u8>::new());
        let grid = Table::new(rows)
            .label(t("Team"))
            .checked(checked)
            .column(|c| c.text(t("Code"), |_, _| Text::data("A1")).width(px(95.0)))
            .column(|c| {
                c.editable(
                    t("Owner"),
                    GridEdit::new(t("Save"), t("Cancel")),
                    |v| v.clone(),
                    |v, owner| *v = owner,
                )
                .width(px(260.0))
            });
        rx::column()
            .child(Button::new(t("Before")))
            .child(rx::div().h(px(210.0)).child(grid))
            .child(Button::new(t("After")))
            .into()
    });
    let tree = app.accessibility();
    let order: Vec<_> = tree
        .iter()
        .filter(|n| audit::tab_stop(n))
        .map(|n| n.name.as_str())
        .collect();
    assert_eq!(order, ["Before", "Team", "After"]);
    for label in ["Select all rows", "Ana"] {
        assert!(
            tree.iter()
                .any(|n| n.name == label && n.focusable && n.skip_tab && !n.disabled)
        );
    }
    app.click("@Before").press(Key::Tab).press(Key::Tab);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "After")
    );
    app.click("@Before").press(Key::Tab).press(Key::Right);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Ana")
    );
    app.press(Key::Enter);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.role == Role::TextInput && n.focused)
    );
}

#[test]
fn select_all_requires_a_visible_selectable_row() {
    let mut app = Harness::rx(360., 280., |cx| {
        let rows = cx.keyed::<u8, &'static str>();
        cx.insert(rows, 1, "Ada");
        cx.insert(rows, 2, "Ben");
        let query = cx.input(String::new());
        let table = Table::new(rows)
            .label(t("Guests"))
            .search(query)
            .checked(cx.input(Vec::<u8>::new()))
            .disabled(|_, k| *k == 2)
            .column(|c| c.text(t("Name"), |_, name| Text::data(*name)));
        rx::column()
            .child(Button::new(t("Empty")).on_press(move |cx| cx[query] = "zzz".into()))
            .child(Button::new(t("Disabled only")).on_press(move |cx| cx[query] = "Ben".into()))
            .child(Button::new(t("Clear")).on_press(move |cx| cx[query].clear()))
            .child(rx::div().h(px(156.)).child(table))
            .into()
    });
    let header = |app: &Harness| {
        let all = app.accessibility().into_iter()
            .find(|n| n.name == "Select all rows").unwrap();
        (all.checked, all.disabled)
    };
    app.click("@Select all rows");
    assert_eq!(header(&app), (Some(true), false));
    app.click("@Empty");
    assert_eq!(header(&app), (Some(false), true));
    app.click("@Disabled only");
    assert_eq!(header(&app), (Some(false), true));
    app.click("@Clear");
    assert_eq!(header(&app), (Some(true), false));
}

#[test]
fn filtering_moves_the_cursor_without_painting_a_second_selection() {
    use craft_ui::{render::PaintOp, rx::collection::Behavior, style::Background};

    let mut app = Harness::rx(300., 240., |cx| {
        let rows = cx.keyed::<u8, &'static str>();
        cx.insert(rows, 1, "Maya");
        cx.insert(rows, 2, "Noor");
        let filter = cx.input(false);
        let shown = cx.filter(rows, move |cx, guest| !cx[filter] || *guest == "Noor");
        let mut layout = ColumnLayout::new(["guest", "section"]);
        layout.pin("guest", ColumnPin::Start);
        let table = Table::new(shown)
            .label(t("Guests"))
            .row_label(|_, name| Text::data(*name))
            .column_layout(layout)
            .selection(cx.input(None::<u8>))
            .behavior(Behavior::Replace)
            .disallow_empty()
            .column(|c| {
                c.text(t("Guest"), |_, name| Text::data(*name))
                    .key("guest")
                    .width(px(100.))
            })
            .column(|c| {
                c.text(t("Section"), |_, _| t("Stalls"))
                    .key("section")
                    .width(px(260.))
            });
        rx::column()
            .child(Button::new(t("Filter")).on_press(move |cx| cx[filter] = !cx[filter]))
            .child(rx::div().h(px(180.)).child(table))
            .into()
    });
    let assert_row = |app: &Harness, name: &str, selected: bool| {
        let row = app.bounds(Role::Row.labeled(name));
        let node = app
            .accessibility()
            .into_iter()
            .find(|n| n.role == Role::Row && n.name == name)
            .unwrap();
        assert_eq!(node.selected, Some(selected), "{name} accessibility");
        let accent = Theme::light().color(ColorToken::Accent);
        let mut fills = Vec::new();
        for op in &app.paint().ops {
            if let PaintOp::Quad {
                bounds,
                background: Some(Background::Solid(color)),
                ..
            } = op
                && *color == accent
                && bounds.y <= row.y + row.height / 2.
                && bounds.bottom() > row.y + row.height / 2.
            {
                fills.push(bounds.width);
            }
        }
        assert_eq!(
            fills.iter().any(|w| *w > 200.),
            selected,
            "{name} row {fills:?}"
        );
        assert_eq!(
            fills.iter().any(|w| *w <= 100.),
            selected,
            "{name} pinned cell {fills:?}"
        );
    };

    app.click("Maya").click("@Filter");
    assert_row(&app, "Noor", false);
    app.press(Key::Tab);
    assert_row(&app, "Noor", false);
    let ring = Theme::light().color(ColorToken::Ring);
    let row = app.bounds(Role::Row.labeled("Noor"));
    assert!(
        app.paint().ops.iter().any(|op| matches!(
            op,
            PaintOp::Quad { bounds, background: None, border_color, .. }
                if border_color[0] == ring && (bounds.y - row.y).abs() < 1.
        )),
        "the cursor still needs a keyboard focus outline"
    );
    app.click("@Filter");
    assert_row(&app, "Maya", true);
    assert_row(&app, "Noor", false);
}

/// A level deeper is further in from where the row starts.
#[test]
fn tree_rows_are_indented_from_their_start() {
    use craft_ui::rx::components::TableTree;
    for rtl in [false, true] {
        let app = Harness::rx(300.0, 200.0, move |cx| {
            let rows = cx.keyed::<u8, u8>();
            cx.insert(rows, 0, 0);
            cx.insert(rows, 1, 1);
            Table::new(rows)
                .tree(TableTree::new(0, |_| vec![(0, None), (1, Some(0))]).default_expanded([0]))
                .rtl(rtl)
                .column(|c| c.text(t("Name"), |_, row| Text::data(["Outer", "Inner"][*row as usize])).width(px(200.0)))
                .into()
        });
        let ink = |name: &str| app.text_inks().into_iter().find(|(text, _)| text == name).expect("a row's name").1;
        let from_start = |name| if rtl { 300.0 - ink(name).right() } else { ink(name).x };
        assert!((from_start("Inner") - from_start("Outer") - 16.0).abs() < 0.1, "rtl {rtl}: {} and {}", from_start("Outer"), from_start("Inner"));
    }
}
