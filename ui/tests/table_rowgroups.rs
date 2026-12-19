use craft_ui::a11y::Role;
use craft_ui::app::Harness;
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::{self, components::{Button, Table, TableRows}};
use craft_ui::style::Background;

#[test]
fn table_rowgroups_preserve_geometry_order_and_footer_state() {
    let mut app = Harness::rx(320.0, 240.0, |cx| {
        let invoices = cx.keyed::<u8, (&str, &str)>();
        for (key, name, price) in [
            (0, "Pear", "$8"), (1, "Plum", "$5"), (2, "Apple", "$3"),
            (3, "Orange", "$6"), (4, "Total", "$22"),
        ] {
            cx.insert(invoices, key, (name, price));
        }
        let chosen = cx.input(Vec::<u8>::new());
        let table = Table::new(invoices).label(Text::untranslated("Invoices"))
            .row_label(|_, row| Text::data(row.0))
            .selection(chosen)
            .body(TableRows::new(|_| vec![1, 0]).label(Text::untranslated("Pending")))
            .body(TableRows::new(|_| vec![3, 2]).label(Text::untranslated("Paid")))
            .footer(TableRows::new(|_| vec![4]).label(Text::untranslated("Totals")).bg(rgb(0xe4effc)))
            .column(|c| c.text(Text::untranslated("Title"), |_, row| Text::data(row.0)).row_header().flex(1.0)
                .span_columns(|key| if *key == 4 { 2 } else { 1 }))
            .column(|c| c.text(Text::untranslated("Method"), |_, _| Text::data("Cash")).width(px(80.0)))
            .column(|c| c.text(Text::untranslated("Price"), |_, row| Text::data(row.1)).width(px(70.0)));
        rx::column()
            .child(Button::new(Text::untranslated("Before invoices")))
            .child(rx::div().h(px(120.0)).child(table))
            .into()
    });
    let tree = app.accessibility();
    let table = tree.iter().find(|n| n.role == Role::Table && n.name == "Invoices").unwrap();
    let groups: Vec<_> = tree.iter().filter(|n| n.role == Role::RowGroup && n.parent == Some(table.id)).collect();
    assert_eq!(groups.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["", "Pending", "Paid", "Totals"]);
    for (group, expected) in groups.iter().zip([&[""][..], &["Plum", "Pear"], &["Orange", "Apple"], &["Total"]]) {
        let names: Vec<_> = tree.iter().filter(|n| n.role == Role::Row && n.parent == Some(group.id)).map(|n| n.name.as_str()).collect();
        assert_eq!(names, expected);
    }
    let rows: Vec<_> = tree.iter().filter(|n| n.role == Role::Row && !n.name.is_empty()).collect();
    assert_eq!(rows.iter().map(|n| n.structure.row_index).collect::<Vec<_>>(), [Some(2), Some(3), Some(4), Some(5), Some(6)]);
    let footer_id = rows[4].id;
    assert!(tree.iter().any(|n| n.parent == Some(footer_id) && n.role == Role::RowHeader && n.structure.col_span == Some(2)));
    assert!(tree.iter().any(|n| n.parent == Some(footer_id) && n.name == "$22" && n.structure.col_index == Some(3)));
    assert_eq!(app.computed_style(Role::RowGroup.labeled("Totals")).bg, Some(Background::Solid(rgb(0xe4effc).into())));
    assert!(app.bounds(Role::Row.labeled("Total")).y > app.bounds(Role::Table.labeled("Invoices")).bottom());

    app.click("@Before invoices").press(Key::Tab);
    for name in ["Plum", "Pear", "Orange", "Apple", "Total"] {
        assert!(app.accessibility().iter().any(|n| n.role == Role::Row && n.name == name && n.is_active_descendant), "{name} must be focused");
        if name != "Total" { app.press(Key::Down); }
    }
    assert!(app.bounds(Role::Row.labeled("Total")).bottom() <= app.bounds(Role::Table.labeled("Invoices")).bottom());
    assert!(app.computed_style(Role::Row.labeled("Total")).outline_color.is_some());
    app.press(Key::Space);
    assert!(app.accessibility().iter().any(|n| n.role == Role::Row && n.name == "Total" && n.selected.is_none()));
    assert_eq!(app.computed_style(Role::RowGroup.labeled("Totals")).bg, Some(Background::Solid(rgb(0xe4effc).into())));

    app.press(Key::Up);
    assert!(app.computed_style(Role::Row.labeled("Total")).outline_color.is_none());
    assert!(app.computed_style(Role::Row.labeled("Apple")).outline_color.is_some());
}
