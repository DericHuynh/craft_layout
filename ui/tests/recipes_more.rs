//! The last Phase D recipes: Avatar, DescriptionList, Skeleton and Label,
//! each restyled per subtree like every other kit look.
#![allow(deprecated)] // English written in place (`Text::fixed`): a test or example.

use craft_ui::rx::components::{Avatar, DescriptionList, Label, skeleton, with_recipe};
use craft_ui::looks::{self, AvatarKind, AvatarOptions, DescriptionListOptions, DescriptionListPart, LabelPart};
use craft_ui::prelude::*;
use craft_ui::recipe::{Kit, Look, Recipe};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Branded, Plain }
impl Names<kind::Id> for Ids {}

/// One brand for all four: everything it styles is 50 px tall.
struct Tall;

impl Recipe<looks::Avatar> for Tall {
    fn look(&self, o: &AvatarOptions, look: Look) -> Look {
        let look = Recipe::<looks::Avatar>::look(&Kit, o, look);
        if o.kind == AvatarKind::Initials { look.size(px(50.0)) } else { look }
    }
}
impl Recipe<looks::DescriptionList> for Tall {
    fn look(&self, o: &DescriptionListOptions, look: Look) -> Look {
        let look = Recipe::<looks::DescriptionList>::look(&Kit, o, look);
        if o.part == DescriptionListPart::Cell { look.h(px(50.0)) } else { look }
    }
}
impl Recipe<looks::Skeleton> for Tall {
    fn look(&self, o: &(), look: Look) -> Look { Recipe::<looks::Skeleton>::look(&Kit, o, look).h(px(50.0)) }
}
impl Recipe<looks::Label> for Tall {
    fn look(&self, part: &LabelPart, look: Look) -> Look {
        let look = Recipe::<looks::Label>::look(&Kit, part, look);
        if *part == LabelPart::Root { look.h(px(50.0)) } else { look }
    }
}

/// `make` builds one of the components; the branded copy sits under `Tall`.
fn check<R: craft_ui::recipe::Styleable + 'static>(make: for<'b> fn(&mut Ui<'b>) -> View<'b>) where Tall: Recipe<R>, Kit: Recipe<R> {
    let app = Harness::rx(600.0, 400.0, move |cx| {
        column()
            .child(with_recipe::<R>(Tall, move |cx| column().id(Ids::Branded).child(make(cx)).into()))
            .child(column().id(Ids::Plain).child(make(cx)))
            .into()
    });
    assert_eq!(app.bounds(Ids::Branded).height, 50.0, "the provided recipe styles the subtree");
    assert_ne!(app.bounds(Ids::Plain).height, 50.0, "and nothing outside it");
}

#[test]
fn avatar_takes_its_recipe() { check::<looks::Avatar>(|_| Avatar::new().name(craft_ui::rx::Text::fixed("Ada Lovelace")).into()); }

#[test]
fn description_list_takes_its_recipe() {
    check::<looks::DescriptionList>(|_| DescriptionList::new().bordered(false).columns(1).item(craft_ui::rx::Text::fixed("Name"), craft_ui::rx::Text::fixed("Ada"), 1).into());
}

#[test]
fn skeleton_takes_its_recipe() { check::<looks::Skeleton>(|_| skeleton().into()); }

#[test]
fn label_takes_its_recipe() { check::<looks::Label>(|_| Label::new(craft_ui::rx::Text::fixed("Name")).into()); }
