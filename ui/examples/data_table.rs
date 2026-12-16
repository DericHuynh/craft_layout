//! A data table: rows in a keyed store, a search field filtering them
//! through a derived selection, headings that sort, a selected row shown
//! beside the table, and a column of views. `main` searches, sorts and
//! selects as a user would and checks what it shows.
use craft_ui::a11y::Role;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Table, TextInput};
use craft_ui::style::Align;
use craft_ui::theme::colors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Search, Picked, Count }
impl Names<kind::Id> for Ids {}

#[derive(Clone, Debug, PartialEq)]
struct Package { id: u32, name: &'static str, downloads: u32, license: &'static str }

const PACKAGES: [Package; 6] = [
    Package { id: 1, name: "serde", downloads: 410, license: "MIT" },
    Package { id: 2, name: "tokio", downloads: 260, license: "MIT" },
    Package { id: 3, name: "rand", downloads: 330, license: "Apache-2.0" },
    Package { id: 4, name: "regex", downloads: 290, license: "Apache-2.0" },
    Package { id: 5, name: "syn", downloads: 520, license: "MIT" },
    Package { id: 6, name: "libc", downloads: 480, license: "MIT" },
];

fn packages<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let all = cx.keyed::<u32, Package>();
    for p in PACKAGES { cx.insert(all, p.id, p); }
    let search = cx.input(String::new());
    // The store, narrowed by the search: entries come and go as it changes.
    let shown = cx.filter(all, move |cx, p| p.name.contains(cx[search].trim()));
    let picked = cx.input(None::<u32>);
    let table = Table::new(shown).label(Text::untranslated("Packages")).selected(picked)
        .column(|c| c.text(Text::untranslated("Name"), |_, p: &Package| Text::data(p.name)).sort_by_key(|p: &Package| p.name))
        .column(|c| c.text(Text::untranslated("Downloads"), |_, p: &Package| Text::data(format!("{}M", p.downloads)))
            .sort_by_key(|p: &Package| p.downloads).align(Align::End))
        .column(|c| c.view(Text::untranslated("License"), |_, p| text(move |cx| Text::data(cx[p].license)).into()))
        .empty(Text::untranslated("No package matches"));
    column().w(px(560.)).gap_3().p_6().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .child(label(Text::untranslated("Packages")).text_lg().font_semibold())
        .child(TextInput::new(search).id(Ids::Search).label(Text::untranslated("Search")).placeholder(Text::untranslated("Filter by name")))
        .child(div().h(px(260.)).child(table))
        .child(row().justify_between().text_sm().text_color(colors().muted_foreground)
            .child(text(move |cx| Text::data(format!("{} shown", shown.len(cx)))).id(Ids::Count))
            .child(text(move |cx| Text::data(match cx[picked].and_then(|id| cx.get(all, &id)) {
                Some(p) => format!("Selected: {} ({})", p.name, p.license),
                None => String::from("Nothing selected"),
            })).id(Ids::Picked)))
        .into()
}

/// The names in the table, top to bottom.
fn names(app: &Harness) -> Vec<String> {
    app.texts().into_iter().filter(|t| PACKAGES.iter().any(|p| p.name == t)).collect()
}

pub fn main() {
    let mut app = Harness::rx(640.0, 520.0, |cx| column().p_6().child(packages(cx)).into());
    assert_eq!(names(&app), ["serde", "tokio", "rand", "regex", "syn", "libc"]);
    app.click(Role::ColumnHeader.labeled("Downloads")).click(Role::ColumnHeader.labeled("Downloads"));
    assert_eq!(names(&app), ["syn", "libc", "serde", "rand", "regex", "tokio"], "most downloaded first");
    app.click(Ids::Search).type_text("r");
    assert_eq!(names(&app), ["serde", "rand", "regex"], "the search narrows, keeping the sort");
    assert_eq!(app.text(Ids::Count), "3 shown");
    app.click("rand");
    assert_eq!(app.text(Ids::Picked), "Selected: rand (Apache-2.0)");
    app.click(Ids::Search).type_text("zz");
    assert!(app.exists("No package matches"));
    app.save_svg("target/frames/data_table.svg");
    println!("data_table: ok");
}
