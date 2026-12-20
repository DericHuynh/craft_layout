//! `.style_part(part, ..)`: one instance's parts restyled over the kit's
//! look, options included, without a recipe for every select.

use craft_ui::a11y::Role;
use craft_ui::looks::SelectPart;
use craft_ui::prelude::*;
use craft_ui::rx::components::Select;

#[name(Id)]
enum Ids { Tall, Plain }

fn app() -> Harness {
    Harness::rx(400.0, 300.0, |cx| {
        let a = cx.input(Some(1u32));
        let b = cx.input(Some(1u32));
        column().gap_4()
            .child(Select::labeled(a, |_, n: &u32| Text::data(format!("{n}"))).items([1, 2]).id(Ids::Tall)
                .style_part(SelectPart::Trigger, |l| l.h(px(44.0)))
                .style_part(SelectPart::Option, |l| l.when(State::Selected, |s| s.font_semibold())))
            .child(Select::labeled(b, |_, n: &u32| Text::data(format!("{n}"))).items([3, 4]).id(Ids::Plain))
            .into()
    })
}

#[test]
fn one_instance_restyles_its_trigger() {
    let app = app();
    assert_eq!(app.bounds(Ids::Tall).height, 44.0);
    assert_ne!(app.bounds(Ids::Plain).height, 44.0, "only that instance");
}

#[test]
fn one_instance_restyles_its_options() {
    let mut app = app();
    app.click(Ids::Tall);
    assert_eq!(app.computed_style(Role::Option.labeled("1")).text.weight, Some(600), "the chosen option");
    assert_ne!(app.computed_style(Role::Option.labeled("2")).text.weight, Some(600));
    app.click(Role::Option.labeled("2"));
    app.click(Ids::Tall);
    assert_eq!(app.computed_style(Role::Option.labeled("2")).text.weight, Some(600), "follows the choice");
    app.click(Ids::Tall);
    app.click(Ids::Plain);
    assert_ne!(app.computed_style(Role::Option.labeled("3")).text.weight, Some(600), "the other select keeps the kit's");
}
