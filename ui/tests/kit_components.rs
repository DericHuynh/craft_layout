//! The public child syntax and Component's blanket conversion must agree.
use craft_ui::{
    prelude::*,
    rx::components::{Button, GridEdit, Table},
};

fn structured<'b, C: Component<'b> + 'b>(control: C) -> View<'b> {
    control.into()
}

#[test]
fn remounting_a_grid_keeps_parent_data_and_resets_local_edits() {
    let mut app = Harness::rx(600., 480., |cx| {
        let rows = cx.keyed::<u8, String>();
        cx.insert(rows, 1, "Ada".into());
        let visible = cx.input(true);
        let t = Text::untranslated;
        column()
            .items_start()
            .child(Button::new(t("Toggle")).on_click(move |cx| cx[visible] = !cx[visible]))
            .child(show(move |cx| cx[visible]).then(move |_| {
                let edit = GridEdit::new(t("Save"), t("Cancel"));
                let grid = Table::new(rows)
                    .label(t("People"))
                    .column(|c| {
                        c.editable(t("Name"), edit, |name| name.clone(), |name, v| *name = v)
                            .width(px(250.))
                    })
                    .w(px(380.))
                    .h(px(220.));
                structured(grid).w(px(420.))
            }))
            .into()
    });
    let grid = Role::Grid.labeled("People");
    assert_eq!(app.bounds(grid).width, 420.);
    app.click("@Toggle");
    assert!(!app.exists(grid));
    app.click("@Toggle").press(Key::Tab).press(Key::Enter);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.role == Role::TextInput)
    );
    app.press_with(
        Key::Char('a'),
        Modifiers {
            control: true,
            ..Default::default()
        },
    )
    .type_text("Grace")
    .press(Key::Enter);
    assert!(app.texts().iter().any(|t| t == "Grace"));
    // A second draft belongs to the mounted cell, unlike the saved value.
    app.click(Role::Button.labeled("Grace"))
        .press(Key::End)
        .type_text("!");
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.role == Role::TextInput)
    );
    app.click("@Toggle").click("@Toggle");
    assert_eq!(app.bounds(grid).width, 420.);
    assert!(app.texts().iter().any(|t| t == "Grace"));
    assert!(
        !app.accessibility()
            .iter()
            .any(|n| n.role == Role::TextInput)
    );
}

#[test]
fn prebuilt_controls_inherit_their_mounting_context_and_share_parent_state() {
    use craft_ui::rx::components::{Checkbox, Fieldset, Switch};
    let mut app = Harness::rx(640., 480., |cx| {
        let value = cx.input(false);
        let locked = cx.input(true);
        let t = Text::untranslated;
        let editor = structured(Checkbox::new(value).label(t("Inside")));
        let group = Fieldset::new(t("Controls"))
            .disabled(move |cx| cx[locked])
            .child(editor);
        column()
            .child(structured(group))
            .child(structured(Switch::new(value).label(t("Outside"))))
            .child(structured(
                Button::new(t("Unlock")).on_click(move |cx| cx[locked] = false),
            ))
            .child(text(move |cx| Text::data(cx[value].to_string())))
            .into()
    });
    let disabled = |app: &Harness| {
        app.accessibility()
            .into_iter()
            .find(|node| node.name == "Inside")
            .unwrap()
            .disabled
    };
    assert!(disabled(&app));
    app.click("@Outside");
    assert!(app.exists("true"));
    app.click("@Unlock");
    assert!(!disabled(&app));
    app.click("@Inside");
    assert!(app.exists("false"));
}

#[test]
fn kit_builders_work_with_generic_component_helpers() {
    use craft_ui::{
        intl::Date,
        rx::{self, components::*},
    };

    // Keep this list independent of the implementation so reverting a builder
    // to a standalone From impl fails even when ordinary .child(...) still works.
    macro_rules! components {
        ($($control:ty),+ $(,)?) => {
            $(let _ = structured::<$control>;)+
        };
    }
    components! {
        Accordion<'_, u8>, Alert<'_>, AlertDialog<'_>, AspectRatio<'_>, Avatar, Badge<'_>,
        Breadcrumb<'_>, Button<'_>, ButtonGroup<'_, u8>, Calendar<'_, Option<Date>>,
        Card<'_>, Carousel<'_>, Chart<'_, u8>, Checkbox<'_>, CodeEditor<'_>, Collapsible<'_>,
        ColorArea<'_>, ColorField<'_>, ColorPicker<'_>, ColorSlider<'_>, ColorSwatch<'_>,
        ColorSwatchPicker<'_>, ColorWheel<'_>, Combobox<'_, u8>, CommandPalette<'_>,
        ContextMenu<'_>, DateField<'_>, DatePicker<'_, Option<Date>>, DescriptionList<'_>,
        Dialog<'_>, DiffView<'_>, Dock<'_>, DropZone<'_>, DropdownMenu<'_>, Editable<'_>,
        Empty<'_>, Field<'_>, Fieldset<'_>, FileTrigger<'_>, Form<'_>, GridList<'_, u8>,
        GroupBox<'_>, Header<'_>, HoverCard<'_>, ImagePreview<'_>, Kbd, Label<'_>, Link<'_>,
        List<'_, u8>, Listbox<'_, u8>, Markdown<'_>, MenuBar<'_>, Meter<'_>, NumberInput<'_>,
        OtpInput<'_>, Pagination<'_>, Popover<'_>, PopupMenu<'_>, Progress<'_>, ProgressList<'_>,
        ProgressListItemContent<'_>, Radio<'_>, RadioGroup<'_, u8>, RangeSlider<'_, 2>, Rating<'_>,
        Resizable<'_>, Sankey<'_, u8>, ScrollArea<'_>, Select<'_, u8>, Separator, Settings<'_>,
        Sheet<'_>, Sidebar<'_>, SidebarTrigger<'_>, Slider<'_>, Spinner<'_>, StatusBar<'_>,
        Stepper<'_>, Switch<'_>, TabBar<'_, u8>, Table<'_, u8, String>, Tag, TagGroup<'_, u8>,
        TextInput<'_>, TimeField<'_>, TitleBar<'_>, Toggle<'_>, TokenField<'_>, Toolbar<'_>,
        ToolbarGroup<'_>, TransferList<'_, u8>, Tree<'_, u8>, TreeSelect<'_, u8>, Typography,
        rx::access::Access<'_>, rx::KeyedVirtualList<'_, u8>, rx::Show<'_, bool>, rx::Switch<'_, u8>,
    }
}

#[test]
fn context_free_components_keep_row_templates_shared() {
    use craft_ui::{
        components::Size,
        rx::components::{Kbd, Separator, Tag},
    };
    use std::{cell::Cell, rc::Rc};

    let builds = Rc::new(Cell::new(0));
    let count = builds.clone();
    let app = Harness::rx(480., 400., move |cx| {
        let items = cx.keyed::<u8, u8>();
        for key in 0..4 {
            cx.insert(items, key, key);
        }
        let rows = for_each_in(cx.filter(items, |_, _| true)).template(
            move |Template { item, .. }| {
                count.set(count.get() + 1);
                row()
                    .child(text(move |cx| Text::data(format!("Row {}", cx[item]))))
                    .child(structured(
                        Tag::new(Text::untranslated("Open")).with_size(Size::Small),
                    ))
                    .child(Separator::vertical())
                    .child(Kbd::new(Text::untranslated("O")).with_size(Size::Small))
                    .into()
            },
        );
        column().child(rows).into()
    });
    assert_eq!(builds.get(), 1);
    for key in 0..4 {
        assert!(app.texts().contains(&format!("Row {key}")));
    }
}

#[test]
fn prebuilt_key_caps_use_the_mounting_size_unless_overridden() {
    use craft_ui::{components::Size, rx::components::Kbd};

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Cap {
        Inherited,
        Explicit,
        Direct,
    }
    impl Names<kind::Id> for Cap {}

    let app = Harness::rx(360., 180., |_| {
        let key = || Kbd::new(Text::untranslated("K"));
        let inherited = structured(key());
        let explicit = View::from(key().with_size(Size::Large));
        env::provide(env::ControlSize, Some(Size::Small), move |cx| {
            row()
                .items_start()
                .child(div().flex_none().id(Cap::Inherited).child(inherited))
                .child(div().flex_none().id(Cap::Explicit).child(explicit))
                .child(div().flex_none().id(Cap::Direct).child(key().view(cx)))
        })
    });
    assert_eq!(app.bounds(Cap::Inherited).height, Size::Small.height());
    assert_eq!(app.bounds(Cap::Explicit).height, Size::Large.height());
    assert_eq!(app.bounds(Cap::Direct).height, Size::Small.height());
}
