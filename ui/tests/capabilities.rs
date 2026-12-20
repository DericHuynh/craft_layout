//! Exercise capabilities through both generic helpers and actual kit controls.
use craft_ui::{
    prelude::*,
    rx::components::{Button, Checkbox, ScrollArea, Switch, TextInput, Toggle},
};
use std::time::Duration;

fn t(s: &'static str) -> Text {
    Text::untranslated(s)
}

fn observe<'b, C: Interactive<'b>>(control: C, count: Input<'b, usize>) -> C {
    control
        .accessibility_description(t("Changes a setting"))
        .on_press(move |cx| cx[count] += 1)
}

#[test]
fn generic_press_preserves_selection_and_keyboard_semantics() {
    let mut app = Harness::rx(480., 300., |cx| {
        let count = cx.input(0);
        let a = cx.input(false);
        let b = cx.input(false);
        let c = cx.input(false);
        column()
            .child(observe(Checkbox::new(a), count).label(t("First")))
            .child(observe(Switch::new(b), count).label(t("Second")))
            .child(observe(Toggle::new(c), count).label(t("Third")))
            .child(observe(Button::new(t("Disabled")), count).disabled(|_| true))
            .child(text(move |cx| {
                Text::data(format!("{} {} {} {}", cx[count], cx[a], cx[b], cx[c]))
            }))
            .into()
    });
    app.press(Key::Tab).press(Key::Space);
    assert!(app.exists("1 true false false"));
    app.click("@Second").click("@Third").click("@Disabled");
    assert!(app.exists("3 true true true"));
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.name == "First" && n.description == "Changes a setting")
    );
}

#[test]
fn a_hold_consumes_the_click_and_uses_the_configured_time_in_either_order() {
    for custom in [None, Some(false), Some(true)] {
        let mut app = Harness::rx(420., 260., move |cx| {
            let result = cx.input("waiting");
            let b = Button::new(t("Hold")).on_press(move |cx| cx[result] = "click");
            let b = match custom {
                None => b.on_long_press(move |cx| cx[result] = "held"),
                Some(false) => b
                    .on_long_press(move |cx| cx[result] = "held")
                    .long_press_duration(Duration::from_secs(1)),
                Some(true) => b
                    .long_press_threshold(1000.)
                    .on_long_press(move |cx| cx[result] = "held"),
            };
            column()
                .child(b)
                .child(text(move |cx| Text::data(cx[result].to_owned())))
                .into()
        });
        let b = app.bounds("@Hold");
        let at = (b.x + b.width / 2., b.y + b.height / 2.);
        let delay = if custom.is_some() { 1000. } else { 500. };
        app.pointer_down(at).advance(delay - 5.);
        assert!(app.exists("waiting"));
        app.advance(10.).pointer_up(at);
        assert!(app.exists("held"));
        app.click("@Hold");
        assert!(app.exists("click"));
    }
}

#[test]
fn an_external_handle_coexists_with_a_field_reference_and_clears_on_unmount() {
    let mut app = Harness::rx(480., 360., |cx| {
        let focus = cx.focus_handle();
        let slot = cx.node_ref();
        let visible = cx.input(true);
        let ok = cx.input(false);
        let value = cx.input(String::new());
        column()
            .child(Button::new(t("Focus")).on_click(move |cx| {
                let focused = focus.request(cx);
                cx[ok] = focused && cx[slot].is_some_and(|el| el.is_focused());
            }))
            .child(show(move |cx| cx[visible]).then(move |_| {
                TextInput::new(value.within())
                    .node_ref(slot.within())
                    .focus_handle(focus.within())
                    .tab_stop(false)
                    .accessibility_label(t("Field"))
                    .into()
            }))
            .child(Button::new(t("Toggle")).on_click(move |cx| cx[visible] = !cx[visible]))
            .child(text(move |cx| Text::data(format!("found {}", cx[ok]))))
            .into()
    });
    app.press(Key::Tab).press(Key::Tab);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Toggle")
    );
    app.click("@Focus").type_text("Hello");
    assert!(app.exists("found true"));
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Field")
    );
    app.click("@Toggle").click("@Focus");
    assert!(app.exists("found false"));
    app.click("@Toggle").click("@Focus");
    assert!(app.exists("found true"));
}

#[test]
fn scroll_defaults_clamp_preserve_x_and_update_the_existing_binding() {
    let mut app = Harness::rx(600., 480., |cx| {
        let view = cx.scroll_handle();
        let position = cx.input((0., 0.));
        column()
            .child(
                ScrollArea::new(div().w(px(800.)).h(px(600.)).flex_none())
                    .both()
                    .offset(position)
                    .scroll_handle(view)
                    .w(px(200.))
                    .h(px(120.)),
            )
            .child(Button::new(t("End")).on_press(move |cx| {
                assert!(view.is_at_top(cx));
                assert!(view.scroll_by(cx, (45., 20.)));
                assert!(view.scroll_to_bottom(cx));
                assert!(view.is_at_bottom(cx));
                assert!(!view.scroll_by(cx, (0., 1000.)));
                assert!(!view.scroll_to(cx, (f32::NAN, 0.)));
            }))
            .child(Button::new(t("Start")).on_press(move |cx| {
                assert!(view.scroll_to_top(cx));
                assert!(view.is_at_top(cx));
            }))
            .child(text(move |cx| {
                Text::data(format!("position {:?}", cx[position]))
            }))
            .into()
    });
    app.click("@End");
    assert!(app.exists("position (45.0, 480.0)"), "{:?}", app.texts());
    app.click("@Start");
    assert!(app.exists("position (45.0, 0.0)"));
}

#[test]
fn autofocus_and_requests_respect_disabled_and_hidden_controls() {
    let mut app = Harness::rx(480., 300., |cx| {
        let disabled = cx.focus_handle();
        let hidden = cx.focus_handle();
        let first = cx.focus_handle();
        let tried = cx.input(false);
        column()
            .child(Button::new(t("First")).autofocus().focus_handle(first))
            .child(
                Button::new(t("Off"))
                    .disabled(|_| true)
                    .focus_handle(disabled),
            )
            .child(Button::new(t("Hidden")).hidden().focus_handle(hidden))
            .child(Button::new(t("Try")).on_press(move |cx| {
                assert!(first.request(cx));
                assert!(!disabled.request(cx));
                assert!(!hidden.request(cx));
                hidden.reveal(cx);
                cx[tried] = first.is_focused(cx);
            }))
            .child(text(move |cx| {
                Text::data(format!("retained {}", cx[tried]))
            }))
            .into()
    });
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "First")
    );
    app.click("@Try");
    assert!(app.exists("retained true"));
}

#[test]
fn roving_focus_uses_the_selected_option_and_can_skip_the_entire_list() {
    use craft_ui::rx::components::Listbox;
    let mut app = Harness::rx(480., 360., |cx| {
        let focus = cx.focus_handle();
        let picked = cx.input(Some("Banana"));
        column()
            .child(Button::new(t("Enter list")).on_press(move |cx| {
                assert!(focus.request(cx));
                assert!(focus.is_focused(cx));
            }))
            .child(
                Listbox::new()
                    .items(["Apple", "Banana", "Cherry"])
                    .selection(picked)
                    .accessibility_label(t("Fruit"))
                    .focus_handle(focus)
                    .tab_stop(false),
            )
            .child(Button::new(t("After")))
            .into()
    });
    app.press(Key::Tab).press(Key::Tab);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "After")
    );
    app.click("@Enter list");
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Banana")
    );
    app.press(Key::Down);
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.focused && n.name == "Cherry")
    );
}

#[test]
fn a_virtual_list_handle_moves_its_window() {
    use craft_ui::rx::components::Listbox;
    let mut app = Harness::rx(480., 360., |cx| {
        let view = cx.scroll_handle();
        column()
            .child(Button::new(t("End")).on_press(move |cx| {
                assert!(view.max_offset(cx).1 > 10000.);
                assert!(view.scroll_to_bottom(cx));
            }))
            .child(
                Listbox::new()
                    .items(1..=1000u32)
                    .virtualized(24.)
                    .h(px(200.))
                    .accessibility_label(t("Numbers"))
                    .scroll_handle(view),
            )
            .into()
    });
    assert!(!app.exists("1000"));
    app.click("@End");
    assert!(app.exists("1000"));
}

#[test]
fn accessible_names_do_not_change_the_caption_and_survive_reopening() {
    use craft_ui::rx::components::{Card, Dialog, Link};
    fn describe<'b, C: Accessible<'b>>(control: C) -> C {
        control
            .accessibility_label(t("Account details"))
            .accessibility_description(t("Read only"))
    }
    let mut app = Harness::rx(600., 440., |cx| {
        let open = cx.input(false);
        let count = cx.input(0);
        column()
            .child(describe(Card::new().title(t("Overview"))))
            .child(observe(Link::new(t("Show")), count).on_click(move |cx| cx[open] = true))
            .child(describe(Dialog::new(open).title(t("Statement"))))
            .child(text(move |cx| Text::data(format!("opened {}", cx[count]))))
            .into()
    });
    assert!(app.exists("Overview"));
    for times in 1..=2 {
        assert!(
            app.accessibility()
                .iter()
                .any(|n| n.name == "Account details" && n.description == "Read only")
        );
        app.click("@Show").advance(300.);
        assert!(app.exists("Statement"));
        assert!(
            app.accessibility()
                .iter()
                .any(|n| n.name == "Account details"
                    && n.description == "Read only"
                    && n.role == Role::Dialog)
        );
        app.press(Key::Escape).advance(300.);
        assert!(app.exists(&format!("opened {times}")));
    }
}

#[test]
fn pending_transition_delivers_one_press_and_blocks_reactivation() {
    let mut app = Harness::rx(420., 280., |cx| {
        let busy = cx.input(false);
        let count = cx.input(0);
        column()
            .child(
                Button::new(t("Save"))
                    .loading(move |cx| cx[busy])
                    .on_click(move |cx| cx[busy] = true)
                    .on_press(move |cx| cx[count] += 1),
            )
            .child(text(move |cx| {
                Text::data(format!("saved {} {}", cx[busy], cx[count]))
            }))
            .into()
    });
    app.click("@Save").press(Key::Enter);
    assert!(app.exists("saved true 1"));
}

#[test]
fn leaving_or_becoming_disabled_cancels_a_hold() {
    for disable in [false, true] {
        let mut app = Harness::rx(420., 280., move |cx| {
            let off = cx.input(false);
            if disable {
                cx.task(craft_ui::tasks::sleep(250.), move |cx, _| cx[off] = true);
            }
            let flag = cx.input(false);
            column()
                .items_start()
                .child(
                    Checkbox::new(flag)
                        .label(t("Hold"))
                        .disabled(move |cx| cx[off])
                        .on_long_press(move |cx| cx[flag] = true),
                )
                .child(text(move |cx| Text::data(format!("changed {}", cx[flag]))))
                .into()
        });
        let b = app.bounds("@Hold");
        let mut at = (b.x + b.width / 2., b.y + b.height / 2.);
        app.pointer_move(at, false).pointer_down(at).advance(100.);
        if !disable {
            at = (400., 250.);
            app.pointer_move(at, true);
        }
        app.advance(500.).pointer_up(at);
        assert!(app.exists("changed false"));
    }
}

#[test]
fn grouped_and_virtual_tables_keep_focus_and_scroll_targets_separate() {
    use craft_ui::rx::components::{Table, TableRows};
    for grouped in [false, true] {
        let mut app = Harness::rx(420., 360., move |cx| {
            let focus = cx.focus_handle();
            let scroll = cx.scroll_handle();
            let rows = cx.keyed::<u32, String>();
            for i in 0..80 {
                cx.insert(rows, i, format!("Row {i}"));
            }
            let table = Table::new(rows)
                .accessibility_label(t("Invoices"))
                .column(|c| c.text(t("Item"), |_, row| Text::data(row.clone())).flex(1.))
                .focus_handle(focus)
                .scroll_handle(scroll);
            let table = if grouped {
                table.body(TableRows::new(|_| (0..80).collect()))
            } else {
                table
            };
            column()
                .child(Button::new(t("Last")).on_press(move |cx| {
                    assert!(focus.request(cx));
                    assert!(scroll.scroll_to_bottom(cx));
                    assert!(focus.is_focused(cx));
                    assert!(scroll.is_at_bottom(cx));
                }))
                .child(div().h(px(150.)).child(table))
                .into()
        });
        app.click("@Last");
        assert!(
            app.accessibility()
                .iter()
                .any(|n| n.name == "Invoices" && n.focused)
        );
    }
}

#[test]
fn custom_controls_use_the_same_defaults() {
    #[derive(Default)]
    struct Custom<'b>(Capabilities<'b>);
    impl<'b> CapabilityTarget<'b> for Custom<'b> {
        fn capabilities_mut(&mut self) -> &mut Capabilities<'b> {
            &mut self.0
        }
    }
    impl<'b> Focusable<'b> for Custom<'b> {}
    impl<'b> Pressable<'b> for Custom<'b> {}
    impl<'b> Component<'b> for Custom<'b> {
        fn view(self, _: &mut Ui<'b>) -> impl IntoView<'b> {
            self.0.apply(craft_ui::rx::button().child(t("Caption")))
        }
    }
    let mut app = Harness::rx(360., 220., |cx| {
        let count = cx.input(0);
        column()
            .child(
                observe(Custom::default(), count)
                    .autofocus()
                    .accessibility_label(t("Custom action")),
            )
            .child(text(move |cx| Text::data(format!("presses {}", cx[count]))))
            .into()
    });
    assert!(
        app.accessibility()
            .iter()
            .any(|n| n.name == "Custom action" && n.focused)
    );
    app.press(Key::Enter);
    assert!(app.exists("presses 1"));
}

#[test]
fn every_kit_builder_accepts_shared_accessibility_metadata() {
    use craft_ui::{
        intl::Date,
        rx::{self, components::*},
    };

    fn named<'b, C: Component<'b> + Accessible<'b>>() {}
    macro_rules! components {
        ($($control:ty),+ $(,)?) => {
            $(let _ = named::<$control>;)+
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
        rx::KeyedVirtualList<'_, u8>,
    }
}

#[test]
fn naming_a_layout_only_component_exposes_it_without_changing_tab_order() {
    use craft_ui::rx::components::{Kbd, Tag};
    let mut app = Harness::rx(400., 280., |_| {
        column()
            .child(Kbd::new(t("R")).accessibility_label(t("Reload key")))
            .child(Tag::new(t("Live")).accessibility_description(t("Production status")))
            .child(Button::new(t("Continue")))
            .into()
    });
    app.press(Key::Tab);
    let nodes = app.accessibility();
    assert!(nodes.iter().any(|n| n.name == "Reload key"));
    assert!(nodes.iter().any(|n| n.description == "Production status"));
    assert!(nodes.iter().any(|n| n.focused && n.name == "Continue"));
    assert!(app.exists("R") && app.exists("Live"));
}

#[test]
fn underlying_bounds_imply_each_composite_trait_in_generic_code() {
    // No impl for the concrete types or the combined traits in this test.
    fn activate<'b, C: Focusable<'b> + Pressable<'b>>(child: C, count: Input<'b, usize>) -> C {
        observe(child, count)
    }

    fn mount_action<'b>(child: impl InteractiveControl<'b>) -> View<'b> {
        child.disabled(|_| true).w(px(120.)).into_view()
    }

    fn mount_from_parts<'b, C>(child: C) -> View<'b>
    where
        C: Focusable<'b> + Pressable<'b> + Disable<'b> + Styled + Component<'b> + 'b,
    {
        mount_action(child)
    }

    fn viewport<'b>(child: impl ScrollableView<'b>, handle: ScrollHandle<'b>) -> View<'b> {
        child
            .scroll_handle(handle)
            .accessibility_label(t("History"))
            .into_view()
    }

    fn from_parts<'b, C: Scrollable<'b> + Accessible<'b> + IntoView<'b>>(
        child: C,
        handle: ScrollHandle<'b>,
    ) -> View<'b> {
        viewport(child, handle)
    }

    let mut app = Harness::rx(500., 420., |cx| {
        let count = cx.input(0);
        column()
            .child(mount_from_parts(activate(Button::new(t("Blocked")), count)))
            .child(mount_from_parts(activate(
                Checkbox::new(cx.input(false)).label(t("Blocked too")),
                count,
            )))
            .child(from_parts(div().scroll_y().h(px(80.)), cx.scroll_handle()))
            .child(from_parts(
                ScrollArea::new(div()).h(px(80.)),
                cx.scroll_handle(),
            ))
            .child(text(move |cx| Text::data(format!("hits {}", cx[count]))))
            .into()
    });
    app.click("@Blocked").click("@Blocked too");
    assert!(app.exists("hits 0"));
    let nodes = app.accessibility();
    assert_eq!(nodes.iter().filter(|n| n.name == "History").count(), 2);
}
