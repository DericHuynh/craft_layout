//! `.provide`, `.provide_rule` and `.refine` on any element or view: a
//! subtree's environment values without a closure around it.

use craft_ui::looks::{self, SelectPart};
use craft_ui::prelude::*;
use craft_ui::recipe::{Kit, Look, Recipe};
use craft_ui::rx::components::{Checkbox, Select};

#[name(Id)]
enum Ids { Inside, Outside, Toggle, Pick, Other }

struct Density;
impl env::EnvKey for Density { type Value = f32; fn default() -> f32 { 8.0 } }

/// Built before the provider around it is: it reads the value where it mounts.
fn density_text<'b>(id: Ids) -> Element<'b> { text(|cx| Text::data(format!("{}", env::get(cx, Density)))).id(id) }

#[test]
fn an_element_provides_and_goes_on_building() {
    let app = Harness::rx(300.0, 200.0, |_| {
        column()
            .child(column().provide(Density, 2.0).gap_2().child(density_text(Ids::Inside)))
            .child(density_text(Ids::Outside))
            .into()
    });
    assert_eq!(app.text(Ids::Inside), "2");
    assert_eq!(app.text(Ids::Outside), "8", "only below the provider");
}

#[test]
fn a_provided_rule_reaches_existing_readers() {
    let mut app = Harness::rx(300.0, 200.0, |cx| {
        let compact = cx.input(false);
        column()
            .child(Checkbox::new(compact).accessibility_label(Text::untranslated("Compact")).id(Ids::Toggle))
            .child(density_text(Ids::Inside).provide_rule(Density, move |cx| if cx[compact] { 2.0 } else { 12.0 }))
            .into()
    });
    assert_eq!(app.text(Ids::Inside), "12");
    app.click(Ids::Toggle);
    assert_eq!(app.text(Ids::Inside), "2");
}

#[test]
fn the_nearest_provider_wins() {
    let app = Harness::rx(300.0, 200.0, |_| {
        column().provide(Density, 4.0).child(column().provide(Density, 6.0).child(density_text(Ids::Inside))).into()
    });
    assert_eq!(app.text(Ids::Inside), "6");
}

struct Tall;
impl Recipe<looks::Select> for Tall {
    fn look(&self, part: &SelectPart, look: Look) -> Look {
        let look = Recipe::<looks::Select>::look(&Kit, part, look);
        if *part == SelectPart::Trigger { look.h(px(44.0)) } else { look }
    }
}

#[test]
fn a_view_takes_a_recipe() {
    let app = Harness::rx(400.0, 300.0, |cx| {
        let a = cx.input(Some(1u32));
        let b = cx.input(Some(1u32));
        column()
            .child(Select::labeled(a, |_, n: &u32| Text::data(format!("{n}"))).items([1, 2]).id(Ids::Pick).into_view().refine(env::Looks::<looks::Select>::KEY, Tall))
            .child(Select::labeled(b, |_, n: &u32| Text::data(format!("{n}"))).items([1, 2]).id(Ids::Other))
            .into()
    });
    assert_eq!(app.bounds(Ids::Pick).height, 44.0);
    assert_ne!(app.bounds(Ids::Other).height, 44.0);
}
