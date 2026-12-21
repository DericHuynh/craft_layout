//! Public constructor and change-observer contract for value-taking components.
use craft_ui::prelude::*;
use craft_ui::rx::{
    collection::{Mode, Picked},
    components::*,
};
use craft_ui::style::Hsla;
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

#[name(Id)]
enum Ids {
    Local,
    Shared,
    Reset,
    Log,
    Toggle,
    Trigger,
    Panel,
    Entry,
    First,
}

fn title() -> Text {
    Text::untranslated("Value")
}

#[test]
fn a_plain_value_is_local_to_each_mount_and_an_input_survives_it() {
    let mut app = Harness::rx(300., 280., |cx| {
        let visible = cx.input(true);
        let shared = cx.input(false);
        let events = cx.input(String::new());
        column()
            .child(
                Button::new(title())
                    .id(Ids::Toggle)
                    .on_press(move |cx| cx[visible] = !cx[visible]),
            )
            .child(
                Button::new(title())
                    .id(Ids::Reset)
                    .on_press(move |cx| cx[shared] = false),
            )
            .child(show(move |cx| cx[visible]).then(move |_| {
                column()
                    .child(
                        Checkbox::new(false)
                            .id(Ids::Local)
                            .label(title())
                            .on_change(move |cx, &v| cx[events].push(if v { 'L' } else { 'l' })),
                    )
                    .child(
                        Checkbox::new(shared)
                            .id(Ids::Shared)
                            .label(title())
                            .on_change(move |cx, &v| {
                                assert_eq!(cx[shared], v);
                                cx[events].push(if v { 'S' } else { 's' });
                            }),
                    )
                    .into()
            }))
            .child(text_of(move |cx| &cx[events]).id(Ids::Log))
            .into()
    });
    app.click(Ids::Local).click(Ids::Shared);
    assert_eq!(app.text(Ids::Log), "LS");
    app.click(Ids::Toggle).click(Ids::Toggle);
    app.click(Ids::Local).click(Ids::Shared);
    assert_eq!(app.text(Ids::Log), "LSLs");
    app.click(Ids::Shared).click(Ids::Reset).click(Ids::Shared);
    assert_eq!(app.text(Ids::Log), "LSLsSS");
}

#[test]
fn an_observer_survives_a_later_open_binding() {
    let events = Rc::new(RefCell::new(vec![]));
    let report = events.clone();
    let mut app = Harness::rx(400., 300., move |cx| {
        let open = cx.input(false);
        Popover::new()
            .on_change(move |_, &v| report.borrow_mut().push(v))
            .open(open)
            .trigger(Button::new(title()).id(Ids::Trigger))
            .content(|_| div().id(Ids::Panel).child(label(title())).into())
            .into()
    });
    app.click(Ids::Trigger);
    assert!(app.exists(Ids::Panel));
    app.press(Key::Escape);
    assert_eq!(&*events.borrow(), &[true, false]);
}

#[test]
fn observed_text_and_numbers_report_the_stored_value() {
    let mut app = Harness::rx(350., 220., |cx| {
        let log = cx.input(String::new());
        column()
            .child(
                TextInput::new("x")
                    .id(Ids::Entry)
                    .on_change(move |cx, value| cx[log] = value.clone()),
            )
            .child(
                NumberInput::new(2i32)
                    .stepper(0., 3., 1.)
                    .on_change(move |cx, &value| cx[log].push_str(&format!(" {value:?}"))),
            )
            .child(text_of(move |cx| &cx[log]).id(Ids::Log))
            .into()
    });
    app.click(Ids::Entry).press(Key::End).type_text("y");
    assert_eq!(app.text(Ids::Log), "xy");
    app.press(Key::Tab).press(Key::Up).press(Key::Up);
    assert_eq!(app.text(Ids::Log), "xy Some(3.0)");
}

#[test]
fn a_collection_only_reports_selection_edits() {
    let events = Rc::new(RefCell::new(vec![]));
    let report = events.clone();
    let mut app = Harness::rx(400., 300., move |cx| {
        let selected = cx.input(None::<u32>);
        let focus = cx.input(None::<u32>);
        column()
            .child(
                Button::new(title())
                    .id(Ids::First)
                    .on_press(move |cx| cx[focus] = Some(1)),
            )
            .child(
                Button::new(title())
                    .id(Ids::Reset)
                    .on_press(move |cx| cx[selected] = None),
            )
            .child(
                Listbox::new()
                    .items([1, 2, 3])
                    .focused(focus)
                    .on_change(move |cx, value| {
                        assert_eq!(&cx[selected].into_iter().collect::<Picked<_>>(), value);
                        report.borrow_mut().push(value.clone());
                    })
                    .selection(selected),
            )
            .into()
    });
    app.click(Ids::First);
    assert!(events.borrow().is_empty());
    app.click("2").click(Ids::Reset).click("2");
    assert_eq!(
        *events.borrow(),
        vec![[2].into_iter().collect::<Picked<_>>(); 2]
    );
}

#[test]
fn every_value_builder_accepts_a_seed_a_cell_and_an_observer() {
    Harness::rx(120., 120., |cx| {
        // Keep type inference at the call site. All three forms expose the
        // same callback signature, including for aggregate and optional state.
        macro_rules! check {
            ($ty:ty, $seed:expr, |$v:ident| $builder:expr) => {{
                let $v = $seed;
                let _ = ($builder).on_change(|_, _| {});
                let $v = cx.input($seed);
                let _ = ($builder).on_change(|_, _| {});
                #[derive(Model)]
                struct State {
                    value: $ty,
                }
                let $v = cx.model(State { value: $seed }).value;
                let _ = ($builder).on_change(|_, _| {});
            }};
        }
        check!(bool, false, |v| Checkbox::new(v));
        check!(bool, false, |v| Switch::new(v));
        check!(bool, false, |v| Toggle::new(v));
        check!(bool, false, |v| Radio::bound(v));
        check!(Option<i32>, Some(1), |v| RadioGroup::new(v));
        check!(i32, 1, |v| NumberInput::new(v));
        check!(f32, 0.5f32, |v| Slider::new(v));
        check!([f32; 2], [0.2, 0.8], |v| RangeSlider::new(
            v,
            [title(), title()]
        ));
        check!(String, String::new(), |v| TextInput::new(v));
        check!(String, String::new(), |v| CodeEditor::new(v));
        check!(String, String::new(), |v| Editable::new(
            v,
            title(),
            title(),
            title()
        ));
        check!(String, String::new(), |v| OtpInput::new(v));
        check!(Vec<Segment>, Vec::<Segment>::new(), |v| TokenField::new(v));
        check!(Option<i32>, Some(1), |v| Select::new(v));
        check!(Vec<i32>, vec![1], |v| Combobox::new(v));
        check!(Option<i32>, Some(1), |v| List::new(v));
        check!(Option<i32>, Some(1), |v| Tree::new(v, |_| vec![]));
        check!(Option<i32>, Some(1), |v| TreeSelect::new(
            title(),
            v,
            |_| vec![]
        ));
        check!(BTreeSet<i32>, BTreeSet::<i32>::new(), |v| {
            TreeSelect::multiple(title(), v, |_| vec![])
        });
        check!(
            BTreeSet<i32>,
            BTreeSet::<i32>::new(),
            |v| TransferList::new(
                v,
                |_| vec![],
                |_, _| title(),
                [
                    TransferSide::new(title(), title()),
                    TransferSide::new(title(), title())
                ],
                |_, _| title()
            )
        );
        check!(Vec<i32>, vec![1], |v| TagGroup::new(|_| vec![1])
            .selection(Mode::Multiple, v));
        check!(Vec<i32>, vec![1], |v| Listbox::new()
            .items([1])
            .selection(v));
        check!(Option<i32>, Some(1), |v| GridList::new()
            .items(vec![1])
            .selection(v));
        let rows = cx.keyed::<i32, String>();
        check!(Option<i32>, Some(1), |v| Table::new(rows).selected(v));
        check!(Vec<i32>, vec![1], |v| Table::new(rows).checked(v));
        check!(Picked<i32>, Picked::<i32>::none(), |v| Table::new(rows)
            .selection(v));
        check!(i32, 1, |v| ButtonGroup::new().selected(v));
        check!(Vec<i32>, vec![1], |v| ButtonGroup::new().selected_all(v));
        check!(i32, 1, |v| TabBar::new(v));
        check!(Vec<i32>, vec![1], |v| Accordion::new(v));
        check!(bool, false, |v| Collapsible::new(v));
        check!(usize, 1usize, |v| Rating::new(v));
        check!(usize, 0usize, |v| Pagination::new(v, 3));
        check!(usize, 0usize, |v| Stepper::new(v));
        check!(usize, 0usize, |v| Carousel::new(v));
        check!(bool, false, |v| CommandPalette::new(v));
        check!(bool, false, |v| Dialog::new(v));
        check!(bool, false, |v| AlertDialog::new(v));
        check!(bool, false, |v| Sheet::new(v));
        check!(bool, false, |v| Popover::new().open(v));
        check!(bool, false, |v| HoverCard::new(div(), |_| div().into())
            .open(v));
        check!(bool, false, |v| DropdownMenu::new().open(v));
        check!(bool, false, |v| ContextMenu::new().open(v));
        check!(Option<usize>, Some(0usize), |v| MenuBar::new().open(v));
        check!(bool, false, |v| ImagePreview::new(
            v,
            title(),
            title(),
            title(),
            title()
        )
        .index(0));
        check!(bool, false, |v| SidebarTrigger::new(v));
        check!(bool, false, |v| SidebarItem::new(title()).open(v));
        check!(usize, 0usize, |v| Settings::new().selected(v));
        check!(Vec<f32>, vec![100f32], |v| Resizable::horizontal().sizes(v));
        check!((f32, f32), (0f32, 1f32), |v| ScrollArea::new(div())
            .offset(v));
        check!(DockLayout, DockLayout::new(1), |v| Dock::new(
            v,
            title(),
            title(),
            title()
        ));
        check!(ChartWindow, ChartWindow::all(), |v| Chart::bars(|_| vec![
            ("a", 1.)
        ])
        .window(v));
        check!(
            craft_ui::markdown::Selection,
            craft_ui::markdown::Selection::new(),
            |v| Markdown::new("Read").selection(v)
        );
        check!(
            Option<craft_ui::intl::Date>,
            None::<craft_ui::intl::Date>,
            |v| Calendar::new(v)
        );
        check!(PeriodSelection, Period::Month.empty(), |v| Calendar::new(v));
        check!(
            Option<craft_ui::intl::Date>,
            None::<craft_ui::intl::Date>,
            |v| DatePicker::new(v)
        );
        check!(
            Option<craft_ui::intl::Date>,
            None::<craft_ui::intl::Date>,
            |v| DateField::new(v)
        );
        check!(Option<Time>, None::<Time>, |v| TimeField::new(v));
        check!(Option<Rgba>, None::<Rgba>, |v| ColorPicker::new(v));
        check!(Option<Rgba>, None::<Rgba>, |v| ColorSwatchPicker::new(
            v,
            []
        ));
        check!(Option<Hsla>, None::<Hsla>, |v| ColorField::new(v));
        check!(Hsla, Hsla::default(), |v| ColorWheel::new(v));
        check!(Hsla, Hsla::default(), |v| ColorSlider::new(
            v,
            ColorChannel::Hue
        ));
        check!(Hsla, Hsla::default(), |v| ColorArea::new(
            v,
            ColorChannel::Hue,
            ColorChannel::Saturation
        ));
        #[cfg(feature = "diff")]
        check!(DiffMode, DiffMode::Unified, |v| DiffView::new("a", "b")
            .mode(v));
        div().into()
    });
}

#[test]
fn value_controls_and_normalized_events_compose_in_registration_order() {
    fn toggle<'b, C: Changes<'b, Value = bool>>(
        control: C,
        flag: Input<'b, bool>,
        log: Input<'b, String>,
    ) -> C {
        control
            .on_change(move |cx, &v| {
                assert_eq!(cx[flag], v);
                cx[log].push('a');
            })
            .with_value(flag)
            .on_change(move |cx, _| cx[log].push('b'))
    }
    fn report<'b, C: ReportsChanges<'b, Change = bool>>(control: C, log: Input<'b, String>) -> C {
        control
            .on_change(move |cx, _| cx[log].push('c'))
            .on_change(move |cx, _| cx[log].push('d'))
    }
    let mut app = Harness::rx(320., 240., |cx| {
        let log = cx.input(String::new());
        let flag = cx.input(false);
        column()
            .child(
                toggle(Switch::new(true), flag, log)
                    .id(Ids::First)
                    .label(title()),
            )
            .child(
                report(Radio::bound(false), log)
                    .id(Ids::Entry)
                    .label(title()),
            )
            .child(text_of(move |cx| &cx[log]).id(Ids::Log))
            .into()
    });
    app.click(Ids::First).click(Ids::Entry).click(Ids::Entry);
    assert_eq!(app.text(Ids::Log), "abcd");
}

#[test]
fn every_selection_control_inherits_the_same_change_handler() {
    fn choose<'b, C: SelectionControl<'b, Key = i32>>(control: C, log: Input<'b, String>) -> C {
        control
            .selection(vec![1])
            .disallow_empty()
            .on_change(move |cx, v| cx[log].push_str(&format!("{v:?}")))
    }
    let mut app = Harness::rx(350., 400., |cx| {
        let log = cx.input(String::new());
        let rows = cx.keyed::<i32, String>();
        let _ = choose(Table::new(rows), log);
        let _ = choose(GridList::new(), log);
        let _ = choose(Listbox::new(), log);
        column()
            .child(choose(
                Tree::new(None, |_| {
                    vec![
                        TreeItem::new(1, Text::untranslated("Oak")),
                        TreeItem::new(2, Text::untranslated("Birch")),
                    ]
                }),
                log,
            ))
            .child(text_of(move |cx| &cx[log]).id(Ids::Log))
            .into()
    });
    app.click("Birch");
    assert_eq!(
        app.text(Ids::Log),
        format!("{:?}", [1, 2].into_iter().collect::<Picked<_>>())
    );
}

#[test]
fn an_observer_on_a_secondary_property_only_receives_that_property() {
    let mut app = Harness::rx(320., 260., |cx| {
        let at = cx.input(0usize);
        let log = cx.input(String::new());
        column()
            .child(
                TextInput::new("abcd")
                    .id(Ids::Entry)
                    .caret(at.observed(move |cx, v| cx[log] = v.to_string())),
            )
            .child(
                Button::new(title())
                    .id(Ids::Reset)
                    .on_press(move |cx| cx[at] = 0),
            )
            .child(text_of(move |cx| &cx[log]).id(Ids::Log))
            .into()
    });
    app.click(Ids::Entry).press(Key::End);
    assert_eq!(app.text(Ids::Log), "4");
    app.click(Ids::Reset);
    assert_eq!(app.text(Ids::Log), "4");
}

#[test]
fn selecting_once_reports_once_at_the_configured_press_phase() {
    use craft_ui::events::{Modifiers, MouseButton};
    use craft_ui::input::{Host, Input as Event};
    for release in [false, true] {
        let events = Rc::new(RefCell::new(Vec::new()));
        let report = events.clone();
        let mut app = Harness::rx(400., 300., move |_| {
            Select::new(None::<&'static str>)
                .items(["Rust", "Go"])
                .id(Ids::Trigger)
                .select_on_press_up(release)
                .on_change(move |_, &v| report.borrow_mut().push(v))
                .into()
        });
        app.click(Ids::Trigger);
        let (x, y) = app.bounds(Role::Option.labeled("Rust")).center();
        app.send(Event::PointerDown {
            x,
            y,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
        })
        .unwrap();
        assert_eq!(events.borrow().len(), usize::from(!release));
        app.send(Event::PointerUp {
            x,
            y,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
        })
        .unwrap();
        assert_eq!(&*events.borrow(), &[Some("Rust")]);
        assert!(!app.exists(Role::Option.labeled("Rust")));
    }
}

#[test]
fn a_tour_footer_closes_through_the_dialog_binding() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let report = events.clone();
    let mut app = Harness::rx(520., 500., move |cx| {
        let target = cx.node_ref();
        let dialog = tour(
            cx,
            true,
            vec![TourStep::new(target, title())],
            TourLabels {
                title: title(),
                previous: title(),
                next: title(),
                finish: Text::untranslated("Finish"),
            },
        )
        .on_change(move |_, &v| report.borrow_mut().push(v));
        column()
            .child(div().node_ref(target).child(label(title())))
            .child(dialog)
            .into()
    });
    app.advance(400.);
    assert!(events.borrow().is_empty());
    app.click(Role::Button.labeled("Finish")).advance(400.);
    assert_eq!(&*events.borrow(), &[false]);
}

#[test]
fn a_virtual_viewport_accepts_a_local_offset_with_a_listener() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let report = events.clone();
    let mut app = Harness::rx(250., 120., move |cx| {
        virtual_tiles(
            cx,
            title(),
            TileGrid::new(100, 1, 100., 40.),
            (0f32, 0f32).observed(move |_, &v| report.borrow_mut().push(v)),
            |_, i| label(Text::data(i.to_string())).into(),
        )
        .size_full()
        .into()
    });
    app.focus(Role::List.labeled("Value")).press(Key::Down);
    assert_eq!(&*events.borrow(), &[(0., 48.)]);
}

#[test]
fn checkbox_tables_observe_keys_after_updating_the_underlying_vector() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let report = events.clone();
    let mut app = Harness::rx(420., 300., move |cx| {
        let fruit = cx.keyed::<u32, &'static str>();
        cx.insert(fruit, 1, "Apple");
        cx.insert(fruit, 2, "Pear");
        let checked = cx.input(Vec::<u32>::new());
        let table = Table::new(fruit)
            .label(title())
            .checked(checked)
            .on_change(move |cx, keys| {
                assert_eq!(keys, &cx[checked].iter().copied().collect::<Picked<_>>());
                report.borrow_mut().push(cx[checked].clone());
            })
            .row_label(|_, item| Text::data(*item))
            .column(|c| c.text(title(), |_, item| Text::data(*item)));
        div().h(px(240.)).child(table).into()
    });
    app.click(Role::Checkbox.labeled("Pear"))
        .click(Role::Checkbox.labeled("Apple"));
    assert_eq!(*events.borrow(), vec![vec![2], vec![1, 2]]);
}

#[test]
fn choosing_an_already_selected_button_is_silent() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let report = events.clone();
    let mut app = Harness::rx(400., 160., move |_| {
        ButtonGroup::new()
            .selected(1)
            .option(1, Button::new(Text::untranslated("One")))
            .option(2, Button::new(Text::untranslated("Two")))
            .on_change(move |_, options| report.borrow_mut().push(options.to_vec()))
            .into()
    });
    app.click("One").click("Two").click("Two");
    assert_eq!(*events.borrow(), vec![vec![2]]);
}

#[test]
fn a_locally_owned_dock_observes_keyboard_navigation() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let report = events.clone();
    let mut app = Harness::rx(600., 380., move |_| {
        let mut start = DockLayout::new(1);
        start.open(2, 1);
        start.select(1);
        Dock::new(
            start,
            title(),
            Text::untranslated("Split"),
            Text::untranslated("Move"),
        )
        .panel(1, Text::untranslated("One"), |_| label(title()).into())
        .panel(2, Text::untranslated("Two"), |_| label(title()).into())
        .on_change(move |_, layout| report.borrow_mut().push(layout.active_tabs()))
        .into()
    });
    app.focus(Role::Tab.labeled("One")).press(Key::Right);
    assert_eq!(*events.borrow(), vec![vec![2]]);
}

#[test]
fn cancelling_a_choice_restores_validation_without_committing_or_notifying() {
    use craft_ui::input::{Host, Input as Event};
    let mut app = Harness::rx(480., 320., |_| {
        Form::new()
            .child(
                Select::new(None::<&'static str>)
                    .items(["Rust", "Go"])
                    .accessibility_label(title())
                    .id(Ids::Trigger)
                    .required()
                    .on_change(|_, _| panic!("a cancelled press committed a choice")),
            )
            .child(
                Button::new(Text::untranslated("Save"))
                    .submit()
                    .id(Ids::First),
            )
            .into()
    });
    let invalid = |app: &Harness| {
        app.accessibility()
            .iter()
            .any(|n| n.role == Role::Combobox && n.invalid)
    };
    app.click(Ids::First).click(Ids::Trigger);
    assert!(invalid(&app));
    let option = app.bounds(Role::Option.labeled("Rust")).center();
    app.pointer_down(option);
    assert!(!invalid(&app));
    app.send(Event::Cancel).unwrap();
    assert!(invalid(&app));
}
