//! The kit's preferred width must yield to explicit widths and constraints.
use craft_ui::{prelude::*, rx::components::Select};

#[name(Id)]
enum FieldId {
    Default,
    Narrow,
    Stage,
    Full,
    Capped,
    Floor,
    Multiple,
    Search,
}

#[test]
fn selection_controls_share_a_preferred_width_and_respect_constraints() {
    let mut app = Harness::rx(480., 580., |cx| {
        let single = cx.input(Some(1u32));
        let pick = || Select::labeled(single, |_, n: &u32| Text::data(n.to_string())).items([1, 2]);
        column()
            .gap_2()
            .child(pick().id(FieldId::Default))
            .child(pick().id(FieldId::Narrow).width(110.))
            .child(pick().id(FieldId::Stage).w(px(150.)).clearable())
            .child(
                column()
                    .width(135.)
                    .child(pick().id(FieldId::Full).w_full()),
            )
            .child(pick().id(FieldId::Capped).max_width(128.))
            .child(pick().id(FieldId::Floor).width(96.).min_width(122.))
            .child(
                Select::labeled(cx.input(vec![1u32]), |_, n: &u32| Text::data(n.to_string()))
                    .items([1, 2])
                    .id(FieldId::Multiple)
                    .width(154.),
            )
            .child(pick().id(FieldId::Search).searchable(true).width(140.))
            .into()
    });
    for (id, width) in [
        (FieldId::Default, 180.),
        (FieldId::Narrow, 110.),
        (FieldId::Stage, 150.),
        (FieldId::Full, 135.),
        (FieldId::Capped, 128.),
        (FieldId::Floor, 122.),
        (FieldId::Multiple, 154.),
        (FieldId::Search, 140.),
    ] {
        assert_eq!(app.bounds(id).width, width);
    }
    app.click(FieldId::Narrow);
    app.click(Role::Option.labeled("2"));
    assert_eq!(app.bounds(FieldId::Narrow).width, 110.);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.role == Role::Combobox && n.value_text.as_deref() == Some("2"))
    );
}
